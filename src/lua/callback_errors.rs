use std::{path::PathBuf, time::Instant};

use mlua::Lua;
use tracing::error;

use crate::core::lua_errors::{SharedLuaErrors, first_line_of_lua_error};

pub struct LuaErrorReporter {
    errors: SharedLuaErrors,
    compositor_dir: PathBuf,
}

impl LuaErrorReporter {
    pub fn install(lua: &Lua, errors: SharedLuaErrors, compositor_dir: PathBuf) {
        lua.set_app_data(Self { errors, compositor_dir });
    }
}

pub fn report_callback_error(lua: &Lua, context: &str, error: &mlua::Error) {
    error!("{context}: {error}");
    if let Some(reporter) = lua.app_data_ref::<LuaErrorReporter>() {
        let line = first_line_of_lua_error(error, &reporter.compositor_dir);
        reporter.errors.borrow_mut().add_callback_error(line, format!("{context}: {error}"), Instant::now());
    }
}
