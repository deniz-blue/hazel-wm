use mlua::{Function, Lua, MultiValue, Result as LuaResult, Table};

pub fn register(lua: &Lua) -> LuaResult<()> {
    let full = full_debug_library(lua)?;
    let getupvalue: Function = full.get("getupvalue")?;
    let subset = lua.create_table()?;
    subset.set("traceback", full.get::<Function>("traceback")?)?;
    subset.set("getinfo", full.get::<Function>("getinfo")?)?;
    subset.set(
        "getupvalue",
        lua.create_function(move |_, (function, index): (Function, i64)| {
            if function.info().what == "C" {
                return Ok(MultiValue::new());
            }
            getupvalue.call::<MultiValue>((function, index))
        })?,
    )?;
    lua.globals().set("debug", subset)
}

fn full_debug_library(lua: &Lua) -> LuaResult<Table> {
    // Safety: luaopen_debug only builds the library table and returns it; it sets no global and installs no hook.
    let open = unsafe { lua.create_c_function(mlua::ffi::luaopen_debug)? };
    open.call(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lua_with_debug() -> Lua {
        let lua = Lua::new();
        register(&lua).unwrap();
        lua.globals().set("rust_callback", lua.create_function(|_, ()| Ok(())).unwrap()).unwrap();
        lua
    }

    #[test]
    fn debug_reads_upvalues_of_lua_functions_only() {
        let (name, value, from_rust): (String, i64, usize) = lua_with_debug()
            .load(
                r"
                local hidden = 7
                local function reader() return hidden end
                local name, value = debug.getupvalue(reader, 1)
                return name, value, select('#', debug.getupvalue(rust_callback, 1))
                ",
            )
            .eval()
            .unwrap();
        assert_eq!((name.as_str(), value, from_rust), ("hidden", 7, 0));
    }

    #[test]
    fn debug_has_nothing_that_writes() {
        let names: Vec<String> =
            lua_with_debug().load("local names = {} for name in pairs(debug) do names[#names + 1] = name end table.sort(names) return names").eval().unwrap();
        assert_eq!(names, ["getinfo", "getupvalue", "traceback"]);
    }

    #[test]
    fn debug_traceback_and_getinfo_work() {
        let (what, traceback): (String, String) =
            lua_with_debug().load("local function f() end return debug.getinfo(f, 'S').what, debug.traceback('here')").eval().unwrap();
        assert_eq!(what, "Lua");
        assert!(traceback.starts_with("here\nstack traceback:"), "{traceback}");
    }
}
