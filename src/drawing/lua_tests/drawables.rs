use mlua::Lua;

use crate::drawing::lua::drawables::register;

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
    assert_eq!(text_of("return tostring(DrawableRect())"), "DrawableRect");
    assert_eq!(text_of("return tostring(DrawableText())"), "DrawableText");
    assert_eq!(text_of("return DrawableText().kind"), "text");
}

#[test]
fn a_field_of_another_kind_is_unknown() {
    let error = error_text("return DrawableText().fill");
    assert!(error.contains("DrawableText has no field \"fill\""), "{error}");
    let error = error_text("return DrawableText().radius");
    assert!(error.contains("DrawableText has no field \"radius\""), "{error}");
    let error = error_text("return DrawableRect().text");
    assert!(error.contains("DrawableRect has no field \"text\""), "{error}");
}

#[test]
fn every_kind_has_a_height_and_text_has_no_max_width() {
    assert_eq!(text_of("return tostring(DrawableText().height)"), "nil");
    assert_eq!(text_of("return tostring(DrawableRect().height)"), "nil");
    let error = error_text("return DrawableText().max_width");
    assert!(error.contains("DrawableText has no field \"max_width\""), "{error}");
}

#[test]
fn a_drawable_equals_only_itself() {
    assert_eq!(text_of("local a = DrawableRect() return a == a"), "true");
    assert_eq!(text_of("return DrawableRect() == DrawableRect()"), "false");
    assert_eq!(text_of("return DrawableRect() == DrawableText()"), "false");
}
