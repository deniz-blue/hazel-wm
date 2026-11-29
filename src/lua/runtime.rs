use std::{path::PathBuf, rc::Rc};

use calloop_notify::notify::{RecursiveMode, Watcher};
use mlua::{IntoLua, Lua, LuaOptions, Result as LuaResult, StdLib, Table};
use tracing::{error, info};

use crate::{
    core::{GlobalHazel, HazelEventLoop},
    lua::api::{
        anim, process, text, wm_drawables, wm_timers,
        wm_layers::LayerListeners,
        wm_input_cursor::CursorListeners,
        wm_window_events::WindowListeners,
        geometry::{LuaPoint, LuaRect, POINT_CONSTRUCTORS, RECT_CONSTRUCTORS},
        wm::{STORE_REGISTRY_KEY, Wm},
        wm_input_sym::{LuaKeys, LuaMouseButtons},
    },
    lua::{
        instruction_budget::{InstructionBudget, run_lua_entry},
        store::{StoreValue, snapshot},
        typedefs::typed_registration::{set_constructor, set_typed_global},
    },
};

pub fn compositor_dir() -> Result<PathBuf, String> {
    compositor_dir_from(|name| std::env::var_os(name))
}

fn compositor_dir_from(variable: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    if let Some(dir) = variable("HAZEL_COMPOSITOR_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let user_dir = variable("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|config| config.join("hazel"));
    match user_dir {
        Some(dir) if dir.join("main.lua").is_file() => Ok(dir),
        Some(dir) => Err(format!("Hazel has no config: {} does not exist; create it, or set HAZEL_COMPOSITOR_DIR", dir.join("main.lua").display())),
        None => Err("Hazel has no config: neither HAZEL_COMPOSITOR_DIR nor HOME is set".to_owned()),
    }
}

pub struct HazelLua {
    pub lua: Lua,
    pub wm: Rc<Wm>,
    pub loaded: bool,
}

impl HazelLua {
    pub fn new_uninit() -> Self {
        Self {
            lua: Lua::new(),
            wm: Rc::default(),
            loaded: false,
        }
    }

    pub fn load(store: Option<Vec<(StoreValue, StoreValue)>>, is_reload: bool) -> LuaResult<Self> {
        let this = Self {
            lua: Lua::new_with(StdLib::ALL_SAFE, LuaOptions::new().catch_rust_panics(false))?,
            wm: Rc::new(Wm::new(is_reload)),
            loaded: true,
        };
        InstructionBudget::install(&this.lua, this.wm.events.clone())?;
        this.init_globals()?;

        let store = StoreValue::table_from(store.unwrap_or_default(), &this.lua)?;
        this.lua.set_named_registry_value(STORE_REGISTRY_KEY, store)?;

        let dir = compositor_dir().map_err(mlua::Error::external)?;
        let package: Table = this.lua.globals().get("package")?;
        let search_path: String = package.get("path")?;
        package.set("path", format!("{}/?.lua;{search_path}", dir.display()))?;
        run_lua_entry(&this.lua, "config", || this.lua.load(r#"require("main")"#).exec())?;
        Ok(this)
    }

    pub fn snapshot_store(&self) -> LuaResult<Option<Vec<(StoreValue, StoreValue)>>> {
        match self.lua.named_registry_value::<Table>(STORE_REGISTRY_KEY) {
            Ok(table) => snapshot(&table).map(Some),
            Err(_) => Ok(None),
        }
    }

    pub fn init_globals(&self) -> LuaResult<()> {
        let globals = self.lua.globals();

        let wm = self.wm.clone().into_lua(&self.lua)?;
        self.wm.events.set_source(&self.lua, wm.clone())?;
        set_typed_global(&self.lua, "wm: Wm", wm)?;

        set_typed_global(&self.lua, "Key: table<string, Keysym>", LuaKeys)?;
        set_typed_global(&self.lua, "Button: table<string, MouseButton>", LuaMouseButtons)?;

        set_constructor(&self.lua, "Point", POINT_CONSTRUCTORS, LuaPoint::<f64, _>::create_ctor(&self.lua)?)?;
        set_constructor(&self.lua, "Rect", RECT_CONSTRUCTORS, LuaRect::create_ctor(&self.lua)?)?;

        process::register(&self.lua, self.wm.processes.clone())?;
        anim::register(&self.lua)?;
        wm_timers::register(&self.lua, self.wm.timers.clone())?;
        text::register(&self.lua)?;
        wm_drawables::register(&self.lua)?;
        WindowListeners::register(&self.lua);
        CursorListeners::register(&self.lua);
        LayerListeners::register(&self.lua);

        let tostring: mlua::Function = globals.get("tostring")?;
        globals.set(
            "print",
            self.lua
                .create_function(move |_, args: mlua::Variadic<mlua::Value>| {
                    let output = args
                        .into_iter()
                        .map(|v| tostring.call::<String>(v))
                        .collect::<Result<Vec<_>, _>>()?
                        .join("\t");
                    info!("print(): {output}");
                    Ok(())
                })?,
        )?;

        Ok(())
    }

    pub fn listen(
        &self,
        event_loop: &mut HazelEventLoop,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = compositor_dir().inspect_err(|message| error!("{message}"))?;
        let mut notify_source = calloop_notify::NotifySource::new()
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
        notify_source
            .watch(&dir, RecursiveMode::Recursive)
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
        event_loop
            .handle()
            .insert_source(notify_source, move |event, (), state| {
                if !event.kind.is_modify() {
                    return;
                }

                GlobalHazel::execute(state, super::super::core::Hazel::load_lua);
            })
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

        Ok(())
    }
}

#[cfg(test)]
mod compositor_dir_tests {
    use std::{ffi::OsString, fs, path::Path};

    use super::*;

    fn dir_with(home: &Path, config_home: Option<&Path>, override_dir: Option<&str>) -> Result<PathBuf, String> {
        compositor_dir_from(|name| match name {
            "HOME" => Some(home.as_os_str().to_owned()),
            "XDG_CONFIG_HOME" => config_home.map(|path| path.as_os_str().to_owned()),
            "HAZEL_COMPOSITOR_DIR" => override_dir.map(OsString::from),
            _ => None,
        })
    }

    #[test]
    fn the_config_dir_is_used_only_when_it_has_a_main_lua() {
        let home = std::env::temp_dir().join(format!("hazel-compositor-dir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".config/hazel")).unwrap();
        let missing = dir_with(&home, None, None).unwrap_err();
        assert!(missing.contains(".config/hazel/main.lua does not exist") && missing.contains("HAZEL_COMPOSITOR_DIR"), "{missing}");
        fs::write(home.join(".config/hazel/main.lua"), "").unwrap();
        assert_eq!(dir_with(&home, None, None), Ok(home.join(".config/hazel")));
        assert!(dir_with(&home, Some(&home.join("elsewhere")), None).unwrap_err().contains("elsewhere/hazel/main.lua"));
        fs::create_dir_all(home.join("elsewhere/hazel")).unwrap();
        fs::write(home.join("elsewhere/hazel/main.lua"), "").unwrap();
        assert_eq!(dir_with(&home, Some(&home.join("elsewhere")), None), Ok(home.join("elsewhere/hazel")));
        assert_eq!(dir_with(&home, None, Some("/somewhere")), Ok(PathBuf::from("/somewhere")));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn without_a_home_or_an_override_there_is_no_config() {
        let missing = compositor_dir_from(|_| None).unwrap_err();
        assert!(missing.contains("neither HAZEL_COMPOSITOR_DIR nor HOME"), "{missing}");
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
