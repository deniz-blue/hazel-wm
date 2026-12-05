use mlua::Lua;

use crate::{
    keyboard::lua::keysym::LuaKeys,
    pointer::lua::mouse_button::{LuaMouseButton, LuaMouseButtons},
};

const BTN_SIDE: u32 = 0x113;
const BTN_EXTRA: u32 = 0x114;

fn lua_with_buttons_and_keys() -> Lua {
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set("Button", LuaMouseButtons).unwrap();
    globals.set("Key", LuaKeys).unwrap();
    globals.set("side_button", LuaMouseButton(BTN_SIDE)).unwrap();
    globals.set("extra_button", LuaMouseButton(BTN_EXTRA)).unwrap();
    drop(globals);
    lua
}

fn evaluate(code: &str) -> bool {
    lua_with_buttons_and_keys().load(code).eval().unwrap()
}

#[test]
fn a_mouse_side_button_equals_the_button_it_is_named_after() {
    assert!(evaluate("return side_button == Button.Back and tostring(side_button) == 'Back'"));
    assert!(evaluate("return extra_button == Button.Forward and tostring(extra_button) == 'Forward'"));
    assert!(evaluate("return side_button ~= Button.Forward and side_button ~= Button.Left"));
    assert!(evaluate("return Button.Left == Button.Left and Button.Left ~= Button.Right"));
}

#[test]
fn keysyms_equal_only_keysyms() {
    assert!(evaluate("return Key.a == Key.A and Key.a ~= Key.b"));
    assert!(evaluate("return Key.a ~= 'a' and Button.Left ~= 'Left'"));
}
