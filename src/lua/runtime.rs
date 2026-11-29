use std::{path::PathBuf, rc::Rc};

use calloop_notify::notify::{RecursiveMode, Watcher};
use mlua::{Lua, LuaOptions, Result as LuaResult, StdLib, Table};
use tracing::info;

use crate::{
    core::{GlobalHazel, HazelEventLoop},
    lua::api::{
        anim, process, text, wm_drawables, wm_timers,
        wm_layers::LayerListeners,
        wm_input_cursor::CursorListeners,
        wm_window_events::WindowListeners,
        utils::{LuaPoint, LuaRect},
        wm::{STORE_REGISTRY_KEY, Wm},
        wm_input_sym::{LuaKeys, LuaMouseButtons},
    },
    lua::{
        instruction_budget::{InstructionBudget, run_lua_entry},
        store::{StoreValue, snapshot},
    },
};

pub fn compositor_dir() -> PathBuf {
    compositor_dir_from(|name| std::env::var_os(name))
}

fn compositor_dir_from(variable: impl Fn(&str) -> Option<std::ffi::OsString>) -> PathBuf {
    if let Some(dir) = variable("HAZEL_COMPOSITOR_DIR") {
        return PathBuf::from(dir);
    }
    let user_dir = variable("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|config| config.join("hazel"));
    match user_dir {
        Some(dir) if dir.join("main.lua").is_file() => dir,
        _ => PathBuf::from("./test"),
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
            wm: Default::default(),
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

        let dir = compositor_dir();
        this.lua
            .load(format!(
                r#"package.path = package.path .. ";{}/?.lua""#,
                dir.display()
            ))
            .exec()?;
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

        globals.set("wm", self.wm.clone())?;

        globals.set("Key", LuaKeys)?;
        globals.set("Button", LuaMouseButtons)?;

        globals.set("Point", LuaPoint::<f64, _>::create_ctor(&self.lua)?)?;
        globals.set("Rect", LuaRect::create_ctor(&self.lua)?)?;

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
        let mut notify_source = calloop_notify::NotifySource::new()
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
        notify_source
            .watch(&compositor_dir(), RecursiveMode::Recursive)
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
        event_loop
            .handle()
            .insert_source(notify_source, move |event, _, state| {
                if !event.kind.is_modify() {
                    return;
                }

                GlobalHazel::execute(state, |hazel| hazel.load_lua());
            })
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

        Ok(())
    }
}

#[cfg(test)]
mod compositor_dir_tests {
    use std::{ffi::OsString, fs, path::Path};

    use super::*;

    fn dir_with(home: &Path, config_home: Option<&Path>, override_dir: Option<&str>) -> PathBuf {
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
        assert_eq!(dir_with(&home, None, None), PathBuf::from("./test"));
        fs::write(home.join(".config/hazel/main.lua"), "").unwrap();
        assert_eq!(dir_with(&home, None, None), home.join(".config/hazel"));
        assert_eq!(dir_with(&home, Some(&home.join("elsewhere")), None), PathBuf::from("./test"));
        fs::create_dir_all(home.join("elsewhere/hazel")).unwrap();
        fs::write(home.join("elsewhere/hazel/main.lua"), "").unwrap();
        assert_eq!(dir_with(&home, Some(&home.join("elsewhere")), None), home.join("elsewhere/hazel"));
        assert_eq!(dir_with(&home, None, Some("/somewhere")), PathBuf::from("/somewhere"));
        fs::remove_dir_all(&home).unwrap();
    }
}
