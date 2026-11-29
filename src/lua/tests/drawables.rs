use mlua::Lua;

use crate::lua::api::wm_drawables::register;

fn lua_with_drawables() -> Lua {
    let lua = Lua::new();
    register(&lua).unwrap();
    lua
}

fn text_of(code: &str) -> String {
    match lua_with_drawables().load(code).eval::<mlua::Value>() {
        Ok(value) => value.to_string().unwrap(),
        Err(error) => panic!("{error}"),
    }
}

fn error_text(code: &str) -> String {
    lua_with_drawables().load(code).eval::<mlua::Value>().err().map(|error| error.to_string()).unwrap_or_default()
}

#[test]
fn each_constructor_makes_its_own_type() {
    assert_eq!(text_of("return tostring(Drawable.rect())"), "DrawableRect");
    assert_eq!(text_of("return tostring(Drawable.text())"), "DrawableText");
    assert_eq!(text_of("return Drawable.text().kind"), "text");
}

#[test]
fn a_field_of_another_kind_is_unknown() {
    let error = error_text("return Drawable.text().fill");
    assert!(error.contains("DrawableText has no field \"fill\""), "{error}");
    let error = error_text("return Drawable.text().height");
    assert!(error.contains("DrawableText has no field \"height\""), "{error}");
    let error = error_text("return Drawable.rect().text");
    assert!(error.contains("DrawableRect has no field \"text\""), "{error}");
}

#[test]
fn a_drawable_not_yet_drawn_has_no_drawn_rect() {
    assert_eq!(text_of("return tostring(Drawable.rect():drawn_rect())"), "nil");
    assert_eq!(text_of("return tostring(Drawable.text():drawn_rect())"), "nil");
}

#[test]
fn a_drawable_equals_only_itself() {
    assert_eq!(text_of("local a = Drawable.rect() return a == a"), "true");
    assert_eq!(text_of("return Drawable.rect() == Drawable.rect()"), "false");
    assert_eq!(text_of("return Drawable.rect() == Drawable.text()"), "false");
}
