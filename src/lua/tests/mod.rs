use mlua::Lua;

use crate::lua::api::geometry::{LuaPoint, LuaRect, LuaSize};

mod anim;
mod buttons_and_keys;
mod captures;
mod drawables;
mod event_pressed;
mod example_compositor;
mod geometry;
mod ids;
mod image_reloads;
mod layer_input;
mod layouts;
mod lock_keys;
mod object_data;
mod odd_arguments;
mod output_properties;
mod output_slides;
mod output_zoom;
mod pointer_constraints;
mod points;
mod size_configures;
mod synthetic_input;
mod virtual_input;
mod window_drags;
mod xdg_foreign;

pub fn lua_with_points_and_rects() -> Lua {
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set("Point", LuaPoint::create_ctor(&lua).unwrap()).unwrap();
    globals.set("Size", LuaSize::create_ctor(&lua).unwrap()).unwrap();
    globals.set("Rect", LuaRect::create_ctor(&lua).unwrap()).unwrap();
    drop(globals);
    crate::lua::api::insets::register(&lua).unwrap();
    lua
}
