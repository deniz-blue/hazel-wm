use mlua::Lua;

use crate::geometry::{LuaPoint, LuaRect, LuaSize};

mod example_compositor;
mod garbage;
mod ids;
mod layouts;
mod object_data;
mod reload;
pub mod session;
mod starter;

pub fn lua_with_points_and_rects() -> Lua {
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set("Point", LuaPoint::create_ctor(&lua).unwrap()).unwrap();
    globals.set("Size", LuaSize::create_ctor(&lua).unwrap()).unwrap();
    globals.set("Rect", LuaRect::create_ctor(&lua).unwrap()).unwrap();
    drop(globals);
    crate::geometry::insets::register(&lua).unwrap();
    lua
}
