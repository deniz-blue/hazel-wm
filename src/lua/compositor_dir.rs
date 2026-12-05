use std::{
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use calloop_notify::notify::{RecursiveMode, Watcher};
use smithay::reexports::calloop::{
    LoopHandle, RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use tracing::error;

use crate::{
    compositor::Hazel,
    stall_log::{self, Wakeup},
};

const QUIET_BEFORE_RELOAD: Duration = Duration::from_millis(150);

#[derive(Debug, PartialEq, Eq)]
pub enum ConfigNotFound {
    NoHome,
    NoMainLua { config_main: PathBuf, shipped: Vec<PathBuf> },
}

impl fmt::Display for ConfigNotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHome => write!(f, "Hazel has no config: neither HAZEL_COMPOSITOR_DIR nor HOME is set"),
            Self::NoMainLua { config_main, shipped } => {
                let searched = shipped.iter().map(|dir| dir.display().to_string()).collect::<Vec<_>>().join(", ");
                write!(
                    f,
                    "Hazel has no config: {} does not exist, and no main.lua was installed in any of {searched}; create it, or set HAZEL_COMPOSITOR_DIR",
                    config_main.display()
                )
            }
        }
    }
}

impl std::error::Error for ConfigNotFound {}

pub fn compositor_dir() -> Result<PathBuf, ConfigNotFound> {
    search_compositor_dir().found
}

pub fn config_dir() -> Result<PathBuf, ConfigNotFound> {
    config_dir_from(|name| std::env::var_os(name))
}

fn absolute_dir(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

fn config_dir_from(variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, ConfigNotFound> {
    if let Some(dir) = variable("HAZEL_COMPOSITOR_DIR") {
        return Ok(PathBuf::from(dir));
    }
    absolute_dir(variable("XDG_CONFIG_HOME"))
        .or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|config| config.join("hazel"))
        .ok_or(ConfigNotFound::NoHome)
}

pub fn user_data_dir() -> Option<PathBuf> {
    user_data_dir_from(|name| std::env::var_os(name))
}

fn user_data_dir_from(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    absolute_dir(variable("XDG_DATA_HOME")).or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".local/share"))).map(|data| data.join("hazel"))
}

fn shipped_compositor_dirs_from(variable: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let data_dirs = variable("XDG_DATA_DIRS").filter(|dirs| !dirs.is_empty()).unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    let system_dirs = std::env::split_paths(&data_dirs).filter(|path| path.is_absolute()).map(|dir| dir.join("hazel")).collect::<Vec<_>>();
    user_data_dir_from(&variable).into_iter().chain(system_dirs).collect()
}

pub struct CompositorDirSearch {
    pub looked_in: Vec<PathBuf>,
    pub found: Result<PathBuf, ConfigNotFound>,
}

pub fn search_compositor_dir() -> CompositorDirSearch {
    search_compositor_dir_from(|name| std::env::var_os(name))
}

fn search_compositor_dir_from(variable: impl Fn(&str) -> Option<OsString>) -> CompositorDirSearch {
    let config_dir = match config_dir_from(&variable) {
        Ok(dir) => dir,
        Err(error) => return CompositorDirSearch { looked_in: vec![], found: Err(error) },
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
    CompositorDirSearch { looked_in, found: Err(ConfigNotFound::NoMainLua { config_main: config_dir.join("main.lua"), shipped }) }
}

fn request_reload_after(handle: &LoopHandle<'static, Hazel>, delay: Duration) -> Option<RegistrationToken> {
    let timer = handle.insert_source(Timer::from_duration(delay), |due, (), state| {
        stall_log::warn_if_late(Wakeup::ReloadTimer, due.elapsed());
        state.reload_requested = true;
        TimeoutAction::Drop
    });
    timer.inspect_err(|e| error!("Could not schedule a reload: {e}")).ok()
}

fn is_hidden_below(dir: &Path, path: &Path) -> bool {
    path.strip_prefix(dir).is_ok_and(|below| below.components().any(|part| part.as_os_str().as_encoded_bytes().starts_with(b".")))
}

pub struct CompositorDirWatch {
    pub dir: PathBuf,
    pub token: RegistrationToken,
}

impl CompositorDirWatch {
    pub fn start(handle: &LoopHandle<'static, Hazel>, dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let mut notify_source = calloop_notify::NotifySource::new()?;
        notify_source.watch(&dir, RecursiveMode::Recursive)?;
        let reported_under = std::path::absolute(&dir)?;
        let loop_handle = handle.clone();
        let mut pending_reload = None;
        let token = handle
            .insert_source(notify_source, move |event, (), _| {
                let only_hidden = !event.paths.is_empty() && event.paths.iter().all(|path| is_hidden_below(&reported_under, path));
                if !event.kind.is_modify() || only_hidden {
                    return;
                }
                if let Some(superseded) = pending_reload.take() {
                    loop_handle.remove(superseded);
                }
                pending_reload = request_reload_after(&loop_handle, QUIET_BEFORE_RELOAD);
            })
            .map_err(|e| e.error)?;
        Ok(Self { dir, token })
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;
    use crate::compositor::headless_session::HeadlessHazel;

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

        fn compositor_dir(&self) -> Result<PathBuf, ConfigNotFound> {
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
        let missing = Variables::home(&home).compositor_dir().unwrap_err().to_string();
        assert!(missing.contains(".config/hazel/main.lua does not exist") && missing.contains("HAZEL_COMPOSITOR_DIR"), "{missing}");
        write_main(&home.join(".config/hazel"));
        assert_eq!(Variables::home(&home).compositor_dir(), Ok(home.join(".config/hazel")));
        let elsewhere = home.join("elsewhere");
        let variables = Variables { config_home: Some(&elsewhere), ..Variables::home(&home) };
        assert!(variables.compositor_dir().unwrap_err().to_string().contains("elsewhere/hazel/main.lua"));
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
        let missing = variables.compositor_dir().unwrap_err().to_string();
        assert!(
            missing.contains(&format!("{}, {}, {}", home.join(".local/share/hazel").display(), local.join("hazel").display(), system.join("hazel").display())),
            "{missing}"
        );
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
        let missing = search_compositor_dir_from(|_| None).found.unwrap_err().to_string();
        assert!(missing.contains("neither HAZEL_COMPOSITOR_DIR nor HOME"), "{missing}");
    }

    #[test]
    fn a_config_is_reloaded_only_once_its_files_stop_changing() {
        let dir = scratch_home("settle");
        write_main(&dir);
        let mut server = HeadlessHazel::start();
        let _watch = CompositorDirWatch::start(&server.hazel.compositor.loop_handle, dir.clone()).unwrap();
        for written in ["local half =", "local half = 1"] {
            fs::write(dir.join("main.lua"), written).unwrap();
            server.dispatch_events_for(Duration::from_millis(20));
            assert!(!server.hazel.reload_requested);
        }
        server.dispatch_events_for(QUIET_BEFORE_RELOAD * 2);
        assert!(server.hazel.reload_requested);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn writes_to_dot_files_and_into_dot_folders_do_not_reload() {
        let home = scratch_home("hidden");
        let dir = home.join(".config/hazel");
        write_main(&dir);
        fs::create_dir_all(dir.join(".git")).unwrap();
        let mut server = HeadlessHazel::start();
        let _watch = CompositorDirWatch::start(&server.hazel.compositor.loop_handle, dir.clone()).unwrap();
        for hidden in [".luarc.json", ".main.lua.swp", ".git/index.lock"] {
            fs::write(dir.join(hidden), "written").unwrap();
        }
        fs::rename(dir.join(".git/index.lock"), dir.join(".git/index")).unwrap();
        server.dispatch_events_for(QUIET_BEFORE_RELOAD * 2);
        assert!(!server.hazel.reload_requested);
        fs::rename(dir.join(".main.lua.swp"), dir.join("main.lua")).unwrap();
        server.dispatch_events_for(QUIET_BEFORE_RELOAD * 2);
        assert!(server.hazel.reload_requested);
        fs::remove_dir_all(&home).unwrap();
    }
}
