use mlua::Lua;

use crate::lua::api::geometry::{LuaPoint, LuaRect};

mod anim;
mod geometry;
mod layouts;
mod odd_arguments;
mod points;
mod buttons_and_keys;
mod drawables;

pub fn lua_with_points_and_rects() -> Lua {
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set("Point", LuaPoint::<f64, _>::create_ctor(&lua).unwrap()).unwrap();
    globals.set("Rect", LuaRect::create_ctor(&lua).unwrap()).unwrap();
    drop(globals);
    lua
}
