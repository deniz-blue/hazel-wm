use mlua::Lua;
use smithay::utils::Point;

use crate::{
    animation::{self, lua::values::animated_from_lua},
    geometry::LuaPoint,
};

fn lua_with_anim() -> Lua {
    let lua = Lua::new();
    lua.globals().set("Point", LuaPoint::create_ctor(&lua).unwrap()).unwrap();
    animation::lua::register(&lua).unwrap();
    lua
}

fn error_of(code: &str) -> String {
    lua_with_anim().load(code).exec().unwrap_err().to_string()
}

#[test]
fn targets_come_back_as_the_type_they_went_in_as() {
    let result: Vec<String> = lua_with_anim()
        .load(
            r##"
            local point = Animated.spring(Point(1, 2))()
            local size = Animated.tween({ width = 3, height = 4 }, 100)()
            local rect = Animated.spring({ x = 1, y = 2, width = 3, height = 4 })()
            return {
                tostring(point.x) .. "," .. tostring(point.y),
                tostring(size.width) .. "x" .. tostring(size.height),
                tostring(rect.width),
                tostring(Animated.tween("#ff0000", 100)()),
                tostring(Animated.spring({ top = 1 })().left),
                tostring(Animated.delay(5, 10)()),
                tostring(Animated.mix(0, 10, Animated.tween(0.5, 100))()),
            }
        "##,
        )
        .eval()
        .unwrap();
    assert_eq!(result, ["1,2", "3x4", "3", "#ff0000ff", "0", "5.0", "5.0"]);
}

#[test]
fn mixing_different_kinds_is_an_error() {
    assert!(error_of("Animated.mix(Point(0, 0), { width = 1, height = 1 }, 0.5)").contains("expected a Point here, got a Size"));
    assert!(error_of("Animated.mix(0, 1, Point(0, 0))").contains("expected a number here, got a Point"));
}

#[test]
fn a_spring_needs_a_plain_target_and_known_options() {
    assert!(error_of("Animated.spring(Animated.spring(1))").contains("plain value"));
    assert!(error_of("Animated.spring(1, { bounce = 2 })").contains("stiffness and damping_ratio"));
    assert!(error_of("Animated.spring(1, { stiffness = 0 })").contains("above 0"));
}

#[test]
fn durations_and_easings_are_checked() {
    assert!(error_of("Animated.tween(1, -5)").contains("0 or more"));
    assert!(error_of("Animated.tween(1, 100, 'bouncy')").contains("ease_in_out"));
    assert!(error_of("Animated.throttle(1, 0/0)").contains("finite"));
}

#[test]
fn a_table_that_is_neither_a_point_nor_a_size_is_refused() {
    assert!(error_of("Animated.spring({ 1, 2 })").contains("x and y, width and height"));
    assert!(error_of("Animated.tween('#12', 100)").contains("#rrggbb"));
}

#[test]
fn a_table_is_read_as_the_kind_the_property_expects() {
    use crate::animation::{lua::values::animated_from_lua, value::ValueKind};
    let lua = lua_with_anim();
    let area: mlua::Value = lua.load("return { x = 5, y = 6, width = 7, height = 8 }").eval().unwrap();
    let pair: mlua::Value = lua.load("return { 9, 10 }").eval().unwrap();
    let point = animated_from_lua(&area, Some(ValueKind::Point)).unwrap().target();
    let size = animated_from_lua(&pair, Some(ValueKind::Size)).unwrap().target();
    assert_eq!((point.kind, point.components[..2].to_vec()), (ValueKind::Point, vec![5.0, 6.0]));
    assert_eq!((size.kind, size.components[..2].to_vec()), (ValueKind::Size, vec![9.0, 10.0]));
    let wrong: mlua::Value = lua.load("return { width = 1, height = 2 }").eval().unwrap();
    assert!(animated_from_lua(&wrong, Some(ValueKind::Point)).is_err());
}

#[test]
fn a_value_read_before_any_window_has_it_gives_its_target() {
    let lua = lua_with_anim();
    let values: Vec<mlua::Value> =
        lua.load("return { Animated.spring(Point(3, 4)), Animated.tween(10, 500), Animated.delay(Animated.spring(7), 1000) }").eval().unwrap();
    let animated: Vec<_> = values.iter().map(|value| animated_from_lua(value, None).unwrap()).collect();
    for time_ms in [0.0, 250.0, 10_000.0] {
        assert_eq!(animated[0].value_at(time_ms).as_point(), Point::new(3.0, 4.0));
        assert_eq!(animated[1].value_at(time_ms).as_number(), 10.0);
        assert_eq!(animated[2].value_at(time_ms).as_number(), 7.0);
    }
}

#[test]
fn calling_an_animated_gives_where_it_is_heading_and_there_is_no_target_field() {
    let result: (f64, bool) = lua_with_anim().load("local spring = Animated.spring(4) return math.max(spring(), 3), pcall(function() return spring.target end)").eval().unwrap();
    assert_eq!(result, (4.0, false));
}
