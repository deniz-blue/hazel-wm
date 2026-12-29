use std::{path::Path, rc::Rc};

use mlua::{IntoLua, Lua, LuaOptions, Result as LuaResult, StdLib, Table};
use tracing::info;

use crate::{
    animation,
    drawing::lua::{color, drawables},
    geometry::{LuaPoint, LuaRect, LuaSize, POINT_CONSTRUCTORS, RECT_CONSTRUCTORS, SIZE_CONSTRUCTORS, insets},
    input::lua::devices::InputDeviceListeners,
    keyboard::lua::{MODIFIERS_CONSTRUCTORS, Modifiers, keysym::LuaKeys},
    layers::lua::LayerListeners,
    lua::{
        callback_errors::LuaErrorReporter,
        collections::{
            list::{LIST_CONSTRUCTORS, create_list_constructor},
            name_set::{NameSet, SET_CONSTRUCTORS},
        },
        errors::SharedLuaErrors,
        instruction_budget::{InstructionBudget, run_lua_entry},
        object_data::ObjectTables,
        read_only_debug,
        reload_snapshot::ReloadSnapshot,
        timers,
        typedefs::typed_registration::{set_constructor, set_typed_global},
        wm::Wm,
    },
    pointer::{cursor::lua::CursorListeners, lua::mouse_button::LuaMouseButtons},
    processes,
    window::lua::events::WindowListeners,
};

const GC_PAUSE_PERCENT: i32 = 150;

pub struct HazelLua {
    pub lua: Lua,
    pub wm: Rc<Wm>,
    pub loaded: bool,
}

impl HazelLua {
    pub fn new_uninit() -> Self {
        Self { lua: Lua::new(), wm: Rc::default(), loaded: false }
    }

    pub fn load(dir: &Path, carried: ReloadSnapshot, is_reload: bool, errors: SharedLuaErrors) -> LuaResult<Self> {
        let this = Self {
            lua: Lua::new_with(StdLib::ALL_SAFE, LuaOptions::new().catch_rust_panics(false))?,
            wm: Rc::new(Wm::new(is_reload, dir.to_path_buf())),
            loaded: true,
        };
        // Lua frees a userdata one cycle after finalizing it and counts it as in use until then: with a pause of 200 the heap can grow without end.
        this.lua.gc_inc(GC_PAUSE_PERCENT, 0, 0);
        InstructionBudget::install(&this.lua, this.wm.events.clone())?;
        LuaErrorReporter::install(&this.lua, errors, dir.to_path_buf());
        this.init_globals()?;

        carried.restore_into(&this.lua)?;

        let package: Table = this.lua.globals().get("package")?;
        let search_path: String = package.get("path")?;
        package.set("path", format!("{}/?.lua;{search_path}", dir.display()))?;
        run_lua_entry(&this.lua, "config", || this.lua.load(r#"require("main")"#).exec())?;
        Ok(this)
    }

    pub fn init_globals(&self) -> LuaResult<()> {
        let globals = self.lua.globals();

        let wm = self.wm.clone().into_lua(&self.lua)?;
        self.wm.events.set_source(&self.lua, wm.clone())?;
        set_typed_global(&self.lua, "wm: Wm", wm)?;

        set_typed_global(&self.lua, "Key: table<string, Keysym>", LuaKeys)?;
        set_typed_global(&self.lua, "Button: table<string, MouseButton>", LuaMouseButtons)?;

        set_constructor(&self.lua, "Point", POINT_CONSTRUCTORS, LuaPoint::create_ctor(&self.lua)?)?;
        set_constructor(&self.lua, "Size", SIZE_CONSTRUCTORS, LuaSize::create_ctor(&self.lua)?)?;
        set_constructor(&self.lua, "Rect", RECT_CONSTRUCTORS, LuaRect::create_ctor(&self.lua)?)?;
        set_constructor(&self.lua, "List", LIST_CONSTRUCTORS, create_list_constructor(&self.lua)?)?;
        set_constructor(&self.lua, "Set", SET_CONSTRUCTORS, NameSet::create_constructor(&self.lua)?)?;
        set_constructor(&self.lua, "Modifiers", MODIFIERS_CONSTRUCTORS, Modifiers::create_constructor(&self.lua)?)?;

        processes::lua::register(&self.lua, self.wm.processes.clone())?;
        animation::lua::register(&self.lua)?;
        color::register(&self.lua)?;
        insets::register(&self.lua)?;
        timers::register(&self.lua, self.wm.timers.clone())?;
        drawables::register(&self.lua)?;
        WindowListeners::register(&self.lua);
        CursorListeners::register(&self.lua);
        LayerListeners::register(&self.lua);
        InputDeviceListeners::register(&self.lua);
        ObjectTables::register(&self.lua);
        read_only_debug::register(&self.lua)?;

        let tostring: mlua::Function = globals.get("tostring")?;
        globals.set(
            "print",
            self.lua.create_function(move |_, args: mlua::Variadic<mlua::Value>| {
                let output = args.into_iter().map(|v| tostring.call::<String>(v)).collect::<Result<Vec<_>, _>>()?.join("\t");
                info!("print(): {output}");
                Ok(())
            })?,
        )?;

        Ok(())
    }
}

#[cfg(test)]
mod custom_event_tests {
    use super::*;

    fn runtime() -> HazelLua {
        let runtime = HazelLua::new_uninit();
        runtime.init_globals().unwrap();
        runtime
    }

    #[test]
    fn a_custom_wm_event_reaches_its_handlers_with_wm_last() {
        let runtime = runtime();
        let got: (i64, String, bool) = runtime
            .lua
            .load(
                r#"
                local got
                wm:on("layout_changed", function(count, name, source) got = { count, name, source == wm } end)
                wm:emit("layout_changed", 3, "master")
                wm:emit("nobody_listens", 1)
                return got[1], got[2], got[3]
                "#,
            )
            .eval()
            .unwrap();
        assert_eq!(got, (3, "master".to_owned(), true));
    }

    #[test]
    fn the_output_and_input_lists_refuse_unknown_events_by_name() {
        let runtime = runtime();
        for (list, expected) in [("wm.outputs", "wm.outputs has no \"plugged\" event"), ("wm.input", "wm.input has no \"plugged\" event")] {
            let error = runtime.lua.load(format!("{list}:on(\"plugged\", function() end)")).exec().unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
        runtime.lua.load(r#"wm.outputs:on("removed", function() end) wm.input:on("key", function() end)"#).exec().unwrap();
    }
}
