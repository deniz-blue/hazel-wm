mod point;
mod rect;
mod rect_userdata;
mod size;

pub use point::LuaPoint;
pub use rect::LuaRect;
pub use size::LuaSize;

pub const POINT_CONSTRUCTORS: &[&str] = &["(x: number, y: number): Point", "(point: Point|table): Point"];
pub const RECT_CONSTRUCTORS: &[&str] =
    &["(x: number, y: number, width: number, height: number): Rect", "(position: Point, size: Size): Rect", "(rect: Rect|table): Rect"];

pub fn lua_number(number: f64) -> mlua::Value {
    if number.fract() == 0.0 && number.abs() < 9.0e15 { mlua::Value::Integer(number as i64) } else { mlua::Value::Number(number) }
}

fn number_of(value: &mlua::Value) -> Option<f64> {
    match value {
        mlua::Value::Integer(value) => Some(*value as f64),
        mlua::Value::Number(value) => Some(*value),
        _ => None,
    }
}
