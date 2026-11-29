use crate::lua::api::field_setter::add_field_setter;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::{IntoLua, Lua, UserData, Value as LuaValue};
use smithay::desktop::Window;

use crate::{
    core::{
        animation::{animated::Animated, value::{Value, ValueKind}},
        window_properties::{InputMode, window_properties},
        window_setters::InputSetting,
    },
    lua::api::{anim::LuaAnimated, anim_values::animated_from_lua},
    lua_typedef, with_hazel,
};

pub struct WindowBox(pub Window);

fn settled_or(animation: Option<Animated>, resting: Value) -> LuaAnimated {
    LuaAnimated(animation.unwrap_or_else(|| Animated::fixed(resting)))
}

fn corner(value: LuaValue) -> mlua::Result<Animated> {
    let radius = match value {
        LuaValue::Integer(radius) => radius as f64,
        LuaValue::Number(radius) => radius,
        LuaValue::UserData(_) => return animated_from_lua(&value, Some(ValueKind::Number)),
        other => {
            return Err(mlua::Error::external(format!(
                "a corner radius is a number, an animated number, four of those or nil, got {}",
                other.type_name()
            )));
        }
    };
    if !(radius.is_finite() && radius >= 0.0) {
        return Err(mlua::Error::external(format!("a corner radius is zero or more, got {radius}")));
    }
    Ok(Animated::fixed(Value::number(radius)))
}

pub fn corner_radius(value: LuaValue) -> mlua::Result<Option<[Animated; 4]>> {
    match value {
        LuaValue::Nil => Ok(None),
        LuaValue::Table(corners) => {
            let corners: Vec<LuaValue> = corners.sequence_values().collect::<mlua::Result<_>>()?;
            let count = corners.len();
            let corners: [LuaValue; 4] = corners.try_into().map_err(|_| {
                mlua::Error::external(format!(
                    "a corner radius table lists four values (top-left, top-right, bottom-right, bottom-left), got {count}"
                ))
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

pub fn input_setting(value: LuaValue) -> mlua::Result<InputSetting> {
    match &value {
        LuaValue::Nil => Ok(InputSetting::Mode(InputMode::Disabled)),
        LuaValue::String(name) => match &*name.to_str()? {
            "drawn" => Ok(InputSetting::Mode(InputMode::Drawn)),
            "target" => Ok(InputSetting::Mode(InputMode::Target)),
            other => Err(mlua::Error::external(format!(
                "input must be \"drawn\", \"target\", a Rect or nil, got {other:?}"
            ))),
        },
        _ => Ok(InputSetting::Region(animated_from_lua(&value, Some(ValueKind::Rect))?)),
    }
}

pub fn input_setting_into_lua(lua: &Lua, window: &Window) -> mlua::Result<LuaValue> {
    let properties = window_properties(window).borrow();
    match properties.input_mode {
        InputMode::Drawn => "drawn".into_lua(lua),
        InputMode::Target => "target".into_lua(lua),
        InputMode::Disabled => Ok(LuaValue::Nil),
        InputMode::Region => properties.input_region.animation().map(LuaAnimated).into_lua(lua),
    }
}

impl UserData for WindowBox {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("position", |_, this| {
            with_hazel!(hazel => {
                let resting = Value::point(hazel.compositor.window_location(&this.0).to_f64());
                settled_or(window_properties(&this.0).borrow().position.animation(), resting)
            })
        });
        add_field_setter(fields, "position", |_, this, value: LuaValue| {
            let position = animated_from_lua(&value, Some(ValueKind::Point))?;
            with_hazel!(hazel => hazel.compositor.set_window_position(&this.0, position))
        });

        fields.add_field_method_get("size", |_, this| {
            let resting = Value::size(this.0.geometry().size.to_f64());
            Ok(settled_or(window_properties(&this.0).borrow().draw_size.animation(), resting))
        });
        add_field_setter(fields, "size", |_, this, value: LuaValue| {
            let size = match value {
                LuaValue::Nil => None,
                value => Some(animated_from_lua(&value, Some(ValueKind::Size))?),
            };
            with_hazel!(hazel => hazel.compositor.set_window_draw_size(&this.0, size))
        });

        fields.add_field_method_get("opacity", |_, this| {
            Ok(settled_or(window_properties(&this.0).borrow().opacity.animation(), Value::number(1.0)))
        });
        add_field_setter(fields, "opacity", |_, this, value: LuaValue| {
            let opacity = animated_from_lua(&value, Some(ValueKind::Number))?;
            with_hazel!(hazel => hazel.compositor.set_window_opacity(&this.0, opacity))
        });

        fields.add_field_method_get("corner_radius", |lua, this| {
            let corners = window_properties(&this.0).borrow().corner_radius.each_ref().map(|corner| corner.animation());
            corner_radius_into_lua(lua, corners)
        });
        add_field_setter(fields, "corner_radius", |_, this, value: LuaValue| {
            let radius = corner_radius(value)?;
            with_hazel!(hazel => hazel.compositor.set_window_corner_radius(&this.0, radius))
        });

        fields.add_field_method_get("visible", |_, this| {
            with_hazel!(hazel => hazel.compositor.is_window_visible(&this.0))
        });
        add_field_setter(fields, "visible", |_, this, visible: bool| {
            with_hazel!(hazel => hazel.set_window_visible(&this.0, visible))
        });
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowBox");
    }
}

lua_typedef!(WindowBox => WindowBox {
    let position: AnimatedOr<Point>;
    let size: Option<AnimatedOr<Size>>;
    let opacity: AnimatedOr<number>;
    let corner_radius: Option<CornerRadius>;
    let visible: boolean;
});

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
    fn a_corner_radius_with_the_wrong_count_or_a_negative_value_is_refused() {
        let lua = Lua::new();
        assert!(parsed(&lua, "{ 1, 2, 3 }").unwrap_err().to_string().contains("got 3"));
        assert!(parsed(&lua, "-1").is_err());
        assert!(parsed(&lua, "{ 0, 0, -4, 0 }").is_err());
        assert!(parsed(&lua, "'round'").unwrap_err().to_string().contains("got string"));
    }
}
