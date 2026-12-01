use std::{ffi::OsString, path::PathBuf, rc::Rc};

use calloop_notify::notify::{RecursiveMode, Watcher};
use mlua::{IntoLua, Lua, LuaOptions, Result as LuaResult, StdLib, Table};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use tracing::info;

use crate::{
    core::{GlobalHazel, Hazel, lua_errors::SharedLuaErrors},
    lua::api::{
        anim, color, insets, process, wm_drawables, wm_timers,
        wm_layers::LayerListeners,
        wm_input_cursor::CursorListeners,
        wm_window_events::WindowListeners,
        geometry::{LuaPoint, LuaRect, POINT_CONSTRUCTORS, RECT_CONSTRUCTORS},
        name_set::{NameSet, SET_CONSTRUCTORS},
        wm_input_keyboard::{MODIFIERS_CONSTRUCTORS, Modifiers},
        wm::{STORE_REGISTRY_KEY, Wm},
        wm_input_sym::{LuaKeys, LuaMouseButtons},
    },
    lua::{
        callback_errors::LuaErrorReporter,
        instruction_budget::{InstructionBudget, run_lua_entry},
        store::{StoreValue, snapshot},
        typedefs::typed_registration::{set_constructor, set_typed_global},
    },
};

pub fn compositor_dir() -> Result<PathBuf, String> {
    search_compositor_dir().found
}

pub fn config_dir() -> Result<PathBuf, String> {
    config_dir_from(|name| std::env::var_os(name))
}

fn absolute_dir(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

fn config_dir_from(variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    if let Some(dir) = variable("HAZEL_COMPOSITOR_DIR") {
        return Ok(PathBuf::from(dir));
    }
    absolute_dir(variable("XDG_CONFIG_HOME"))
        .or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|config| config.join("hazel"))
        .ok_or_else(|| "Hazel has no config: neither HAZEL_COMPOSITOR_DIR nor HOME is set".to_owned())
}

fn shipped_compositor_dirs_from(variable: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let data_home = absolute_dir(variable("XDG_DATA_HOME"))
        .or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let data_dirs = variable("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    let data_dirs = std::env::split_paths(&data_dirs).filter(|path| path.is_absolute()).collect::<Vec<_>>();
    data_home.into_iter().chain(data_dirs).map(|dir| dir.join("hazel")).collect()
}

pub struct CompositorDirSearch {
    pub looked_in: Vec<PathBuf>,
    pub found: Result<PathBuf, String>,
}

pub fn search_compositor_dir() -> CompositorDirSearch {
    search_compositor_dir_from(|name| std::env::var_os(name))
}

fn search_compositor_dir_from(variable: impl Fn(&str) -> Option<OsString>) -> CompositorDirSearch {
    let config_dir = match config_dir_from(&variable) {
        Ok(dir) => dir,
        Err(error) => return CompositorDirSearch { looked_in: Vec::new(), found: Err(error) },
    };
    let mut looked_in = vec![config_dir.clone()];
    if variable("HAZEL_COMPOSITOR_DIR").is_some() || config_dir.join("main.lua").is_file() {
        return CompositorDirSearch { looked_in, found: Ok(config_dir) };
    }
    let shipped = shipped_compositor_dirs_from(&variable);
    for dir in &shipped {
        looked_in.push(dir.clone());
        if dir.join("main.lua").is_file() {
            return CompositorDirSearch { looked_in, found: Ok(dir.clone()) };
        }
    }
    let searched = shipped.iter().map(|dir| dir.display().to_string()).collect::<Vec<_>>().join(", ");
    let found = Err(format!(
        "Hazel has no config: {} does not exist, and no main.lua was installed in any of {searched}; create it, or set HAZEL_COMPOSITOR_DIR",
        config_dir.join("main.lua").display()
    ));
    CompositorDirSearch { looked_in, found }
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

    pub fn load(store: Option<Vec<(StoreValue, StoreValue)>>, is_reload: bool, errors: SharedLuaErrors) -> LuaResult<Self> {
        let dir = compositor_dir().map_err(mlua::Error::external)?;
        let this = Self {
            lua: Lua::new_with(StdLib::ALL_SAFE, LuaOptions::new().catch_rust_panics(false))?,
            wm: Rc::new(Wm::new(is_reload, dir.clone())),
            loaded: true,
        };
        InstructionBudget::install(&this.lua, this.wm.events.clone())?;
        LuaErrorReporter::install(&this.lua, errors, dir.clone());
        this.init_globals()?;

        let store = StoreValue::table_from(store.unwrap_or_default(), &this.lua)?;
        this.lua.set_named_registry_value(STORE_REGISTRY_KEY, store)?;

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

        set_constructor(&self.lua, "Point", POINT_CONSTRUCTORS, LuaPoint::create_ctor(&self.lua)?)?;
        set_constructor(&self.lua, "Rect", RECT_CONSTRUCTORS, LuaRect::create_ctor(&self.lua)?)?;
        set_constructor(&self.lua, "Set", SET_CONSTRUCTORS, NameSet::create_constructor(&self.lua)?)?;
        set_constructor(&self.lua, "Modifiers", MODIFIERS_CONSTRUCTORS, Modifiers::create_constructor(&self.lua)?)?;

        process::register(&self.lua, self.wm.processes.clone())?;
        anim::register(&self.lua)?;
        color::register(&self.lua)?;
        insets::register(&self.lua)?;
        wm_timers::register(&self.lua, self.wm.timers.clone())?;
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
}

pub struct CompositorDirWatch {
    pub dir: PathBuf,
    pub token: RegistrationToken,
}

impl CompositorDirWatch {
    pub fn start(handle: &LoopHandle<'static, Hazel>, dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let mut notify_source = calloop_notify::NotifySource::new()?;
        notify_source.watch(&dir, RecursiveMode::Recursive)?;
        let token = handle
            .insert_source(notify_source, move |event, (), state| {
                if event.kind.is_modify() {
                    GlobalHazel::execute(state, Hazel::load_lua);
                }
            })
            .map_err(|e| e.error)?;
        Ok(Self { dir, token })
    }
}

#[cfg(test)]
mod compositor_dir_tests {
    use std::{fs, path::Path};

    use super::*;

    struct Variables<'a> {
        home: &'a Path,
        config_home: Option<&'a Path>,
        data_home: Option<&'a Path>,
        data_dirs: Option<String>,
        override_dir: Option<&'a str>,
    }

    impl<'a> Variables<'a> {
        fn home(home: &'a Path) -> Self {
            let data_dirs = Some(home.join("nothing-installed").display().to_string());
            Self { home, config_home: None, data_home: None, data_dirs, override_dir: None }
        }

        fn get(&self, name: &str) -> Option<OsString> {
            match name {
                "HOME" => Some(self.home.as_os_str().to_owned()),
                "XDG_CONFIG_HOME" => self.config_home.map(|path| path.as_os_str().to_owned()),
                "XDG_DATA_HOME" => self.data_home.map(|path| path.as_os_str().to_owned()),
                "XDG_DATA_DIRS" => self.data_dirs.clone().map(OsString::from),
                "HAZEL_COMPOSITOR_DIR" => self.override_dir.map(OsString::from),
                _ => None,
            }
        }

        fn compositor_dir(&self) -> Result<PathBuf, String> {
            search_compositor_dir_from(|name| self.get(name)).found
        }
    }

    fn scratch_home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("hazel-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        home
    }

    fn write_main(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("main.lua"), "").unwrap();
    }

    #[test]
    fn the_config_dir_is_used_only_when_it_has_a_main_lua() {
        let home = scratch_home("config-dir");
        let missing = Variables::home(&home).compositor_dir().unwrap_err();
        assert!(missing.contains(".config/hazel/main.lua does not exist") && missing.contains("HAZEL_COMPOSITOR_DIR"), "{missing}");
        write_main(&home.join(".config/hazel"));
        assert_eq!(Variables::home(&home).compositor_dir(), Ok(home.join(".config/hazel")));
        let elsewhere = home.join("elsewhere");
        let variables = Variables { config_home: Some(&elsewhere), ..Variables::home(&home) };
        assert!(variables.compositor_dir().unwrap_err().contains("elsewhere/hazel/main.lua"));
        write_main(&elsewhere.join("hazel"));
        assert_eq!(variables.compositor_dir(), Ok(elsewhere.join("hazel")));
        let overridden = Variables { override_dir: Some("/somewhere"), ..Variables::home(&home) };
        assert_eq!(overridden.compositor_dir(), Ok(PathBuf::from("/somewhere")));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn without_a_config_the_first_installed_compositor_in_the_data_dirs_runs() {
        let home = scratch_home("data-dirs");
        let (local, system) = (home.join("usr/local/share"), home.join("usr/share"));
        let data_dirs = Some(format!("relative/share:{}:{}", local.display(), system.display()));
        let variables = Variables { data_dirs, ..Variables::home(&home) };
        let missing = variables.compositor_dir().unwrap_err();
        assert!(missing.contains(&format!("{}, {}, {}", home.join(".local/share/hazel").display(), local.join("hazel").display(), system.join("hazel").display())), "{missing}");
        write_main(&system.join("hazel"));
        assert_eq!(variables.compositor_dir(), Ok(system.join("hazel")));
        write_main(&local.join("hazel"));
        assert_eq!(variables.compositor_dir(), Ok(local.join("hazel")));
        write_main(&home.join(".local/share/hazel"));
        assert_eq!(variables.compositor_dir(), Ok(home.join(".local/share/hazel")));
        let data_home = home.join("data");
        write_main(&data_home.join("hazel"));
        assert_eq!(Variables { data_home: Some(&data_home), ..variables }.compositor_dir(), Ok(data_home.join("hazel")));
        write_main(&home.join(".config/hazel"));
        assert_eq!(Variables::home(&home).compositor_dir(), Ok(home.join(".config/hazel")));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_search_lists_each_folder_up_to_the_one_that_loads() {
        let home = scratch_home("search");
        let system = home.join("usr/share");
        let variables = Variables { data_dirs: Some(system.display().to_string()), ..Variables::home(&home) };
        write_main(&system.join("hazel"));
        let search = search_compositor_dir_from(|name| variables.get(name));
        assert_eq!(search.looked_in, [home.join(".config/hazel"), home.join(".local/share/hazel"), system.join("hazel")]);
        assert_eq!(search.found, Ok(system.join("hazel")));
        write_main(&home.join(".config/hazel"));
        assert_eq!(search_compositor_dir_from(|name| variables.get(name)).looked_in, [home.join(".config/hazel")]);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn unset_data_dirs_mean_usr_local_share_then_usr_share() {
        let dirs = shipped_compositor_dirs_from(|name| (name == "HOME").then(|| OsString::from("/home/someone")));
        assert_eq!(dirs, ["/home/someone/.local/share/hazel", "/usr/local/share/hazel", "/usr/share/hazel"].map(PathBuf::from));
    }

    #[test]
    fn without_a_home_or_an_override_there_is_no_config() {
        let missing = search_compositor_dir_from(|_| None).found.unwrap_err();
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
