use mlua::{Lua, Value};
use smithay::utils::{Logical, Physical, Point, Size};

use crate::{
    core::animation::value::ValueKind,
    lua::api::{
        anim_values::animated_from_lua,
        geometry::{LuaPoint, LuaSize},
    },
};

#[test]
fn whole_number_coordinates_read_back_as_integers() {
    let lua = Lua::new();
    lua.globals().set("size", LuaSize::of(Size::<i32, Physical>::new(1920, 1080))).unwrap();
    lua.globals().set("point", LuaPoint(Point::<f64, Logical>::new(-445.0, 2.5))).unwrap();
    let shown: String = lua.load("return size.width .. 'x' .. size.height .. ' ' .. point.x .. ',' .. point.y").eval().unwrap();
    assert_eq!(shown, "1920x1080 -445,2.5");
}

#[test]
fn every_size_and_point_the_api_hands_out_can_be_animated() {
    let lua = Lua::new();
    let physical_size = lua.create_userdata(LuaSize::of(Size::<i32, Physical>::new(1920, 1080))).unwrap();
    let animated = animated_from_lua(&Value::UserData(physical_size), Some(ValueKind::Size)).unwrap();
    assert_eq!(animated.target().as_size(), Size::new(1920.0, 1080.0));
    let integer_point = lua.create_userdata(LuaPoint::of(Point::<i32, Logical>::new(3, 4))).unwrap();
    let animated = animated_from_lua(&Value::UserData(integer_point), Some(ValueKind::Point)).unwrap();
    assert_eq!(animated.target().as_point(), Point::new(3.0, 4.0));
}
