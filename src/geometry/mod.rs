pub mod insets;
#[cfg(test)]
mod lua_tests;
mod point;
mod rect;
mod rect_userdata;
mod size;

pub use point::LuaPoint;
pub use rect::LuaRect;
pub use size::LuaSize;

pub const POINT_CONSTRUCTORS: &[&str] = &["(x: number, y: number): Point", "(point: Point|table): Point"];
pub const SIZE_CONSTRUCTORS: &[&str] = &["(width: number, height: number): Size", "(size: Size|table): Size"];
pub const RECT_CONSTRUCTORS: &[&str] =
    &["(x: number, y: number, width: number, height: number): Rect", "(position: Point, size: Size): Rect", "(rect: Rect|table): Rect"];

pub fn lua_number(number: f64) -> mlua::Value {
    if number.fract() == 0.0 && number.abs() < 9.0e15 { mlua::Value::Integer(number as i64) } else { mlua::Value::Number(number) }
}

const fn number_of(value: &mlua::Value) -> Option<f64> {
    match value {
        mlua::Value::Integer(value) => Some(*value as f64),
        mlua::Value::Number(value) => Some(*value),
        _ => None,
    }
}

fn scalar_operands(a: mlua::Value, b: mlua::Value) -> Result<(mlua::Value, f64), (mlua::Value, mlua::Value)> {
    match (number_of(&a), number_of(&b)) {
        (_, Some(factor)) => Ok((a, factor)),
        (Some(factor), _) => Ok((b, factor)),
        _ => Err((a, b)),
    }
}
