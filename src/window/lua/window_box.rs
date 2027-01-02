use crate::{
    animation::{
        animated::Animated,
        lua::{LuaAnimated, values::animated_from_lua},
        value::{Value, ValueKind},
    },
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{field_setter::add_field_setter, metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    render::lua::blur_radius_in_range,
    window::{lua::Window, properties::window_properties},
};
use mlua::{IntoLua, Lua, UserData, Value as LuaValue};

pub struct WindowBox(pub Window);

fn corner(value: LuaValue) -> mlua::Result<Animated> {
    let radius = match value {
        LuaValue::Integer(radius) => radius as f64,
        LuaValue::Number(radius) => radius,
        LuaValue::UserData(_) => return animated_from_lua(&value, Some(ValueKind::Number)),
        other => {
            return Err(mlua::Error::external(format!("a corner radius is a number, an animated number, four of those or nil, got {}", other.type_name())));
        }
    };
    if !(radius.is_finite() && radius >= 0.0) {
        return Err(mlua::Error::external(format!("a corner radius is zero or more, got {radius}")));
    }
    Ok(Animated::fixed(Value::number(radius)))
}

fn corner_radius(value: LuaValue) -> mlua::Result<Option<[Animated; 4]>> {
    match value {
        LuaValue::Nil => Ok(None),
        LuaValue::Table(corners) => {
            let corners: Vec<LuaValue> = corners.sequence_values().collect::<mlua::Result<_>>()?;
            let count = corners.len();
            let corners: [LuaValue; 4] = corners.try_into().map_err(|_| {
                mlua::Error::external(format!("a corner radius table lists four values (top-left, top-right, bottom-right, bottom-left), got {count}"))
            })?;
            let [top_left, top_right, bottom_right, bottom_left] = corners;
            Ok(Some([corner(top_left)?, corner(top_right)?, corner(bottom_right)?, corner(bottom_left)?]))
        }
        other => {
            let every = corner(other)?;
            Ok(Some([every.clone(), every.clone(), every.clone(), every]))
        }
    }
}

fn corner_radius_into_lua(lua: &Lua, corners: [Option<Animated>; 4]) -> mlua::Result<LuaValue> {
    let [Some(top_left), Some(top_right), Some(bottom_right), Some(bottom_left)] = corners else {
        return Ok(LuaValue::Nil);
    };
    if [&top_right, &bottom_right, &bottom_left].iter().all(|other| top_left.is_same(other)) {
        return LuaAnimated(top_left).into_lua(lua);
    }
    [top_left, top_right, bottom_right, bottom_left].map(LuaAnimated).into_lua(lua)
}

fn blur_radius(value: &LuaValue) -> mlua::Result<Option<Animated>> {
    if value.is_nil() {
        return Ok(None);
    }
    let radius = animated_from_lua(value, Some(ValueKind::Number))?;
    blur_radius_in_range(radius.target().as_number(), "box.blur_radius")?;
    Ok(Some(radius))
}

impl UserData for WindowBox {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("position: AnimatedOr<Point>", |_, this| {
            this.0.query_unless_gone(|hazel, window| LuaAnimated(hazel.compositor.window_position_animation(window)))
        });
        add_field_setter(fields, "position", |_, this, value: LuaValue| {
            let position = animated_from_lua(&value, Some(ValueKind::Point))?;
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_position(window, position))
        });

        fields.add_typed_field("size: AnimatedOr<Size>?", |_, this| {
            this.0.query_unless_gone(|hazel, window| LuaAnimated(hazel.compositor.window_draw_size_animation(window)))
        });
        add_field_setter(fields, "size", |_, this, value: LuaValue| {
            let size = match value {
                LuaValue::Nil => None,
                value => Some(animated_from_lua(&value, Some(ValueKind::Size))?),
            };
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_draw_size(window, size))
        });

        fields.add_typed_field("area: AnimatedOr<Rect>", |_, this| {
            this.0.query_unless_gone(|hazel, window| LuaAnimated(hazel.compositor.window_area_animation(window)))
        });
        add_field_setter(fields, "area", |_, this, value: LuaValue| {
            let area = animated_from_lua(&value, Some(ValueKind::Rect))?;
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_area(window, &area))
        });

        fields.add_typed_field("opacity: AnimatedOr<number>", |_, this| {
            Ok(this.0.upgrade().map(|window| LuaAnimated::settled_or(window_properties(&window).borrow().opacity.animation(), Value::number(1.0))))
        });
        add_field_setter(fields, "opacity", |_, this, value: LuaValue| {
            let opacity = animated_from_lua(&value, Some(ValueKind::Number))?;
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_opacity(window, opacity))
        });

        fields.add_typed_field("corner_radius: CornerRadius?", |lua, this| {
            let Some(window) = this.0.upgrade() else { return Ok(LuaValue::Nil) };
            let corners = window_properties(&window).borrow().corner_radius.each_ref().map(crate::animation::property::AnimatedProperty::animation);
            corner_radius_into_lua(lua, corners)
        });
        add_field_setter(fields, "corner_radius", |_, this, value: LuaValue| {
            let radius = corner_radius(value)?;
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_corner_radius(window, radius))
        });

        fields.add_typed_field(
            "blur_radius: AnimatedOr<number>? # this window's blur reach in logical pixels; nil follows wm.blur_radius, 0 turns its blur off",
            |_, this| Ok(this.0.upgrade().and_then(|window| window_properties(&window).borrow().blur_radius.animation().map(LuaAnimated))),
        );
        add_field_setter(fields, "blur_radius", |_, this, value: LuaValue| {
            let radius = blur_radius(&value)?;
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_blur_radius(window, radius))
        });

        fields.add_typed_field("blur: boolean # blur behind the whole window, whether or not the app asks for blur", |_, this| {
            Ok(this.0.upgrade().map(|window| window_properties(&window).borrow().blur))
        });
        add_field_setter(fields, "blur", |_, this, blur: bool| {
            if let Some(window) = this.0.upgrade() {
                window_properties(&window).borrow_mut().blur = blur;
            }
            Ok(())
        });

        fields.add_typed_field("visible: boolean", |_, this| this.0.query_unless_gone(|hazel, window| hazel.compositor.is_window_visible(window)));
        add_field_setter(fields, "visible", |_, this, visible: bool| this.0.change_unless_gone(|hazel, window| hazel.set_window_visible(window, visible)));

        fields.add_typed_field("z: integer", |_, this| Ok(this.0.upgrade().map(|window| window_properties(&window).borrow().z)));
        add_field_setter(fields, "z", |_, this, z: i32| this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_z(window, z)));

        fields.add_typed_field("input: boolean", |_, this| Ok(this.0.upgrade().map(|window| !window_properties(&window).borrow().click_through)));
        add_field_setter(fields, "input", |_, this, input: bool| {
            this.0.change_unless_gone(|hazel, window| hazel.compositor.set_window_click_through(window, !input))
        });
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowBox");
        add_text_metamethods(methods, |_, this| Ok(this.0.text_with_kind("WindowBox")));
        methods.add_typed_method("raise()", |_, this, ()| this.0.change_unless_gone(|hazel, window| hazel.compositor.raise_window(window)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(lua: &Lua, source: &str) -> mlua::Result<Option<[Animated; 4]>> {
        corner_radius(lua.load(source).eval().unwrap())
    }

    fn targets(corners: Option<[Animated; 4]>) -> Option<[f64; 4]> {
        corners.map(|corners| corners.map(|corner| corner.target().as_number()))
    }

    #[test]
    fn a_corner_radius_is_one_value_four_values_or_nil() {
        let lua = Lua::new();
        assert_eq!(targets(parsed(&lua, "12").unwrap()), Some([12.0; 4]));
        assert_eq!(targets(parsed(&lua, "2.5").unwrap()), Some([2.5; 4]));
        assert_eq!(targets(parsed(&lua, "nil").unwrap()), None);
        assert_eq!(targets(parsed(&lua, "{ 0, 0, 8, 6 }").unwrap()), Some([0.0, 0.0, 8.0, 6.0]));
    }

    #[test]
    fn one_value_for_every_corner_reads_back_as_that_value_and_four_as_a_table() {
        let lua = Lua::new();
        let one = parsed(&lua, "12").unwrap().unwrap().map(Some);
        assert!(matches!(corner_radius_into_lua(&lua, one).unwrap(), LuaValue::UserData(_)));
        let four = parsed(&lua, "{ 0, 0, 8, 8 }").unwrap().unwrap().map(Some);
        assert!(matches!(corner_radius_into_lua(&lua, four).unwrap(), LuaValue::Table(_)));
        assert!(corner_radius_into_lua(&lua, [None, None, None, None]).unwrap().is_nil());
    }

    #[test]
    fn a_blur_radius_is_a_number_an_animated_number_or_nil_within_range() {
        let lua = Lua::new();
        let parse = |source: &str| blur_radius(&lua.load(source).eval().unwrap());
        assert_eq!(parse("48").unwrap().map(|radius| radius.target().as_number()), Some(48.0));
        assert!(parse("nil").unwrap().is_none());
        assert!(parse("-1").unwrap_err().to_string().contains("box.blur_radius must be between 0 and 192, got -1"));
        assert!(parse("193").is_err());
        assert!(parse("'wide'").is_err());
    }

    #[test]
    fn a_corner_radius_with_the_wrong_count_or_a_negative_value_is_refused() {
        let lua = Lua::new();
        assert!(parsed(&lua, "{ 1, 2, 3 }").unwrap_err().to_string().contains("got 3"));
        assert!(parsed(&lua, "-1").is_err());
        assert!(parsed(&lua, "{ 0, 0, -4, 0 }").is_err());
        assert!(parsed(&lua, "'round'").unwrap_err().to_string().contains("got string"));
    }
}
