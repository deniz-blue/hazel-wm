use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::{
    cmp::{max, min},
    fmt::Display,
    ops::{Div, Mul},
};

use mlua::{FromLua, IntoLua, MetaMethod, UserData};
use smithay::utils::{Coordinate, Logical, Point, Rectangle, Size};

use crate::lua_typedef;

pub struct LuaSize<N, Kind>(pub Size<N, Kind>);

impl<N: IntoLua + Copy + Display, Kind> UserData for LuaSize<N, Kind> {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("width", |_, this| Ok(this.0.w));
        fields.add_field_method_get("height", |_, this| Ok(this.0.h));
    }
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Size");
        crate::lua_display_metamethods!(methods);
    }
}

impl<N: Display, Kind> Display for LuaSize<N, Kind> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Size {{ width: {}, height: {} }}", self.0.w, self.0.h)
    }
}

impl<N: FromLua + Coordinate + 'static, Kind: 'static> FromLua for LuaSize<N, Kind> {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let mlua::Value::UserData(ud) = &value {
            if let Ok(size) = ud.borrow::<LuaSize<N, Kind>>() {
                return Ok(LuaSize(size.0));
            }
            if let Ok(size) = ud.borrow::<LuaSize<f64, Kind>>() {
                return Ok(LuaSize(Size::new(N::from_f64(size.0.w), N::from_f64(size.0.h))));
            }
            if let Ok(size) = ud.borrow::<LuaSize<i32, Kind>>() {
                return Ok(LuaSize(Size::new(
                    N::from_f64(size.0.w.to_f64()),
                    N::from_f64(size.0.h.to_f64()),
                )));
            }
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Size".to_owned(),
                message: Some("expected a table for Size".to_string()),
            });
        };

        let width: N = table.get("width").or(table.get(1))?;
        let height: N = table.get("height").or(table.get(2))?;
        if !(width.non_negative() && height.non_negative()) {
            return Err(mlua::Error::external("a size cannot be negative or NaN"));
        }
        Ok(LuaSize(Size::new(width, height)))
    }
}

impl<N, Kind> From<Size<N, Kind>> for LuaSize<N, Kind> {
    fn from(size: Size<N, Kind>) -> Self {
        LuaSize(size)
    }
}

pub struct LuaPoint<N, Kind>(pub Point<N, Kind>);

impl LuaPoint<f64, Logical> {
    pub fn create_ctor(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(|lua, args: mlua::MultiValue| {
            let mut args = args.into_iter();
            let first = args.next();
            let second = args.next();
            match (first, second) {
                (Some(mlua::Value::Number(x)), Some(mlua::Value::Number(y))) => {
                    Ok(LuaPoint(Point::new(x, y)))
                }
                (Some(mlua::Value::Integer(x)), Some(mlua::Value::Integer(y))) => {
                    Ok(LuaPoint(Point::new(x as f64, y as f64)))
                }
                (Some(mlua::Value::Number(x)), Some(mlua::Value::Integer(y))) => {
                    Ok(LuaPoint(Point::new(x, y as f64)))
                }
                (Some(mlua::Value::Integer(x)), Some(mlua::Value::Number(y))) => {
                    Ok(LuaPoint(Point::new(x as f64, y)))
                }
                (value, _) => Self::from_lua(value.unwrap_or(mlua::Nil), lua),
            }
        })
    }
}

trait Unit:
    'static + IntoLua + FromLua + Display + Coordinate + Mul<Output = Self> + Div<Output = Self>
{
}
impl<T> Unit for T where
    T: 'static + IntoLua + FromLua + Display + Coordinate + Mul<Output = Self> + Div<Output = Self>
{
}

impl<N: Unit, Kind: 'static> UserData for LuaPoint<N, Kind> {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("x", |_, this| Ok(this.0.x));
        fields.add_field_method_get("y", |_, this| Ok(this.0.y));
    }
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Point");
        crate::lua_display_metamethods!(methods);

        methods.add_method_mut("add", |_, this, other: Self| {
            this.0 += other.0;
            Ok(())
        });

        methods.add_meta_function(MetaMethod::Add, |lua, (a, b): (mlua::Value, mlua::Value)| {
            if is_rect(&b)? {
                let offset = LuaPoint::<f64, Logical>::from_lua(a, lua)?.0;
                return LuaRect::from_lua(b, lua)?.moved_by(offset)?.into_lua(lua);
            }
            Self(Self::from_lua(a, lua)?.0 + Self::from_lua(b, lua)?.0).into_lua(lua)
        });
        methods.add_meta_function(MetaMethod::Sub, |_, (a, b): (Self, Self)| Ok(Self(a.0 - b.0)));

        methods.add_meta_function(MetaMethod::Mul, |lua, (a, b): (mlua::Value, mlua::Value)| {
            let scaled = |point: mlua::Value, factor: f64| -> mlua::Result<mlua::Value> {
                let point = Self::from_lua(point, lua)?.0;
                LuaPoint::<f64, Kind>(Point::new(point.x.to_f64() * factor, point.y.to_f64() * factor)).into_lua(lua)
            };
            match (number_of(&a), number_of(&b)) {
                (Some(factor), _) => scaled(b, factor),
                (_, Some(factor)) => scaled(a, factor),
                _ => {
                    let (a, b) = (Self::from_lua(a, lua)?.0, Self::from_lua(b, lua)?.0);
                    Self(Point::new(a.x * b.x, a.y * b.y)).into_lua(lua)
                }
            }
        });
    }
}

impl<N: Display, Kind> Display for LuaPoint<N, Kind> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Point {{ x: {}, y: {} }}", self.0.x, self.0.y)
    }
}

impl<N: FromLua + Coordinate + 'static, Kind: 'static> FromLua for LuaPoint<N, Kind> {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let mlua::Value::UserData(ud) = &value {
            if let Ok(point) = ud.borrow::<LuaPoint<N, Kind>>() {
                return Ok(LuaPoint(point.0));
            }
            if let Ok(point) = ud.borrow::<LuaPoint<f64, Kind>>() {
                return Ok(LuaPoint(Point::new(N::from_f64(point.0.x), N::from_f64(point.0.y))));
            }
            if let Ok(point) = ud.borrow::<LuaPoint<i32, Kind>>() {
                return Ok(LuaPoint(Point::new(
                    N::from_f64(point.0.x.to_f64()),
                    N::from_f64(point.0.y.to_f64()),
                )));
            }
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Point".to_owned(),
                message: Some("expected a table for Point".to_string()),
            });
        };

        Ok(LuaPoint(Point::new(
            table.get("x").or(table.get(1))?,
            table.get("y").or(table.get(2))?,
        )))
    }
}

impl<N, Kind> From<Point<N, Kind>> for LuaPoint<N, Kind> {
    fn from(point: Point<N, Kind>) -> Self {
        LuaPoint(point)
    }
}

pub struct LuaRect(pub Rectangle<i32, Logical>);

impl LuaRect {
    pub fn contains(&self, point: Point<f64, Logical>) -> bool {
        self.0.to_f64().contains(point)
    }

    pub fn intersects(&self, other: &LuaRect) -> bool {
        self.0.overlaps(other.0)
    }

    pub fn intersection(&self, other: &LuaRect) -> Option<LuaRect> {
        self.0.intersection(other.0).map(LuaRect)
    }

    pub fn merge(&self, other: &LuaRect) -> mlua::Result<LuaRect> {
        let (a, b) = (&self.0, &other.0);
        let min_x = i64::from(min(a.loc.x, b.loc.x));
        let min_y = i64::from(min(a.loc.y, b.loc.y));
        let max_x = max(i64::from(a.loc.x) + i64::from(a.size.w), i64::from(b.loc.x) + i64::from(b.size.w));
        let max_y = max(i64::from(a.loc.y) + i64::from(a.size.h), i64::from(b.loc.y) + i64::from(b.size.h));
        Self::from_extents(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    pub fn inset(&self, top: i32, right: i32, bottom: i32, left: i32) -> mlua::Result<LuaRect> {
        let rect = &self.0;
        Self::from_extents(
            i64::from(rect.loc.x) + i64::from(left),
            i64::from(rect.loc.y) + i64::from(top),
            max(i64::from(rect.size.w) - i64::from(left) - i64::from(right), 0),
            max(i64::from(rect.size.h) - i64::from(top) - i64::from(bottom), 0),
        )
    }

    pub fn center(&self) -> Point<f64, Logical> {
        let rect = self.0.to_f64();
        Point::new(rect.loc.x + rect.size.w / 2.0, rect.loc.y + rect.size.h / 2.0)
    }

    pub fn constrain_point(&self, point: Point<f64, Logical>) -> Point<f64, Logical> {
        let rect = &self.0;
        let along = |value: f64, start: i32, length: i32| {
            let last = f64::from(start) + f64::from(max(length, 1) - 1);
            if value < f64::from(start) {
                f64::from(start)
            } else if value > last {
                last
            } else {
                value
            }
        };
        Point::new(along(point.x, rect.loc.x, rect.size.w), along(point.y, rect.loc.y, rect.size.h))
    }

    pub fn constrain_rect(&self, other: &LuaRect) -> LuaRect {
        let (outer, inner) = (&self.0, &other.0);
        let along = |position: i32, length: i32, start: i32, room: i32| {
            let length = min(length, room);
            (position.clamp(start, start + room - length), length)
        };
        let (x, width) = along(inner.loc.x, inner.size.w, outer.loc.x, outer.size.w);
        let (y, height) = along(inner.loc.y, inner.size.h, outer.loc.y, outer.size.h);
        LuaRect(Rectangle::new((x, y).into(), (width, height).into()))
    }

    pub fn split(&self, axis: SplitAxis, ratio: f64, gap: i32) -> mlua::Result<(LuaRect, LuaRect)> {
        if !(0.0..=1.0).contains(&ratio) {
            return Err(mlua::Error::external(format!("rect:split takes a ratio from 0 to 1, got {ratio}")));
        }
        if gap < 0 {
            return Err(mlua::Error::external(format!("rect:split takes a gap of 0 or more, got {gap}")));
        }
        let rect = &self.0;
        let length = match axis {
            SplitAxis::Horizontal => rect.size.w,
            SplitAxis::Vertical => rect.size.h,
        };
        let free = max(length - gap, 0);
        let first = (f64::from(free) * ratio).round() as i32;
        let second = free - first;
        let second_start = min(first + gap, length);
        Ok(match axis {
            SplitAxis::Horizontal => (
                LuaRect(Rectangle::new(rect.loc, (first, rect.size.h).into())),
                LuaRect(Rectangle::new((rect.loc.x + second_start, rect.loc.y).into(), (second, rect.size.h).into())),
            ),
            SplitAxis::Vertical => (
                LuaRect(Rectangle::new(rect.loc, (rect.size.w, first).into())),
                LuaRect(Rectangle::new((rect.loc.x, rect.loc.y + second_start).into(), (rect.size.w, second).into())),
            ),
        })
    }

    pub fn moved_by(&self, offset: Point<f64, Logical>) -> mlua::Result<LuaRect> {
        let rect = &self.0;
        Self::from_extents(
            rounded(f64::from(rect.loc.x) + offset.x)?,
            rounded(f64::from(rect.loc.y) + offset.y)?,
            rect.size.w.into(),
            rect.size.h.into(),
        )
    }

    pub fn scaled_by(&self, factor: f64) -> mlua::Result<LuaRect> {
        let rect = self.0.to_f64();
        let (left, right) = (rounded(rect.loc.x * factor)?, rounded((rect.loc.x + rect.size.w) * factor)?);
        let (top, bottom) = (rounded(rect.loc.y * factor)?, rounded((rect.loc.y + rect.size.h) * factor)?);
        Self::from_extents(min(left, right), min(top, bottom), (right - left).abs(), (bottom - top).abs())
    }

    pub fn from_extents(x: i64, y: i64, width: i64, height: i64) -> mlua::Result<LuaRect> {
        let fits = |value: i64| i32::try_from(value).is_ok();
        if width < 0 || height < 0 {
            return Err(mlua::Error::external("a rect cannot have a negative size"));
        }
        if !(fits(x) && fits(y) && fits(width) && fits(height) && fits(x + width) && fits(y + height)) {
            return Err(mlua::Error::external("a rect must stay within the 32-bit coordinate range"));
        }
        Ok(LuaRect(Rectangle::new((x as i32, y as i32).into(), (width as i32, height as i32).into())))
    }

    pub fn from_table(table: &mlua::Table) -> mlua::Result<LuaRect> {
        let x: f64 = table.get("x").or(table.get(1))?;
        let y: f64 = table.get("y").or(table.get(2))?;
        let width: f64 = table.get("width").or(table.get(3))?;
        let height: f64 = table.get("height").or(table.get(4))?;
        Self::from_extents(rounded(x)?, rounded(y)?, rounded(width)?, rounded(height)?)
    }
}

impl LuaRect {
    pub fn create_ctor(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(move |lua, args: mlua::MultiValue| match args.len() {
            4 => LuaRect::from_table(&lua.create_sequence_from(args)?),
            2 => {
                let mut args = args.into_iter();
                let position = LuaPoint::<f64, Logical>::from_lua(args.next().unwrap_or(mlua::Nil), lua)?.0;
                let size = LuaSize::<f64, Logical>::from_lua(args.next().unwrap_or(mlua::Nil), lua)?.0;
                LuaRect::from_extents(rounded(position.x)?, rounded(position.y)?, rounded(size.w)?, rounded(size.h)?)
            }
            1 => LuaRect::from_lua(args.into_iter().next().unwrap_or(mlua::Nil), lua),
            _ => Err(mlua::Error::FromLuaConversionError {
                from: "arguments",
                to: "Rect".to_owned(),
                message: Some("expected a Rect, a table, a Point and a Size, or 4 numbers".to_string()),
            }),
        })
    }
}

impl FromLua for LuaRect {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        if let mlua::Value::UserData(ud) = &value {
            if let Ok(rect) = ud.borrow::<LuaRect>() {
                return Ok(LuaRect(rect.0));
            }
        }
        let mlua::Value::Table(table) = value else {
            return Err(mlua::Error::FromLuaConversionError {
                from: value.type_name(),
                to: "Rect".to_owned(),
                message: Some("expected a table for Rect".to_string()),
            });
        };

        LuaRect::from_table(&table)
    }
}

impl Display for LuaRect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Rect {{ x: {}, y: {}, width: {}, height: {} }}",
            self.0.loc.x, self.0.loc.y, self.0.size.w, self.0.size.h
        )
    }
}

impl UserData for LuaRect {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("x", |_, this| Ok(this.0.loc.x));
        fields.add_field_method_get("y", |_, this| Ok(this.0.loc.y));
        fields.add_field_method_get("width", |_, this| Ok(this.0.size.w));
        fields.add_field_method_get("height", |_, this| Ok(this.0.size.h));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Rect");
        crate::lua_display_metamethods!(methods);

        methods.add_method("contains", |_, this, point: LuaPoint<f64, Logical>| Ok(this.contains(point.0)));
        methods.add_method("intersects", |_, this, other: LuaRect| {
            Ok(this.intersects(&other))
        });
        methods.add_method("intersection", |_, this, other: LuaRect| {
            Ok(this.intersection(&other))
        });
        methods.add_method("merge", |_, this, other: LuaRect| this.merge(&other));
        methods.add_method("inset", |_, this, sides: mlua::Variadic<i32>| match sides[..] {
            [all] => this.inset(all, all, all, all),
            [top, right, bottom, left] => this.inset(top, right, bottom, left),
            _ => Err(mlua::Error::external(format!(
                "rect:inset takes 1 amount for every side or 4 (top, right, bottom, left), got {}",
                sides.len()
            ))),
        });
        methods.add_method("center", |_, this, ()| Ok(LuaPoint(this.center())));
        methods.add_method("constrain", |lua, this, other: mlua::Value| {
            if is_rect(&other)? {
                this.constrain_rect(&LuaRect::from_lua(other, lua)?).into_lua(lua)
            } else {
                LuaPoint(this.constrain_point(LuaPoint::<f64, Logical>::from_lua(other, lua)?.0)).into_lua(lua)
            }
        });
        methods.add_method("split", |_, this, (axis, ratio, gap): (String, f64, Option<i32>)| {
            this.split(SplitAxis::from_name(&axis)?, ratio, gap.unwrap_or(0))
        });

        methods.add_meta_function(MetaMethod::Add, |lua, (a, b): (mlua::Value, mlua::Value)| {
            let (rect, point) = if is_rect(&a)? { (a, b) } else { (b, a) };
            LuaRect::from_lua(rect, lua)?.moved_by(LuaPoint::<f64, Logical>::from_lua(point, lua)?.0)
        });
        methods.add_meta_function(MetaMethod::Mul, |lua, (a, b): (mlua::Value, mlua::Value)| {
            let (rect, factor) = match (number_of(&a), number_of(&b)) {
                (Some(factor), _) => (b, factor),
                (_, Some(factor)) => (a, factor),
                _ => return Err(mlua::Error::external("a rect is multiplied by a number")),
            };
            LuaRect::from_lua(rect, lua)?.scaled_by(factor)
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

impl SplitAxis {
    fn from_name(name: &str) -> mlua::Result<Self> {
        match name {
            "horizontal" => Ok(Self::Horizontal),
            "vertical" => Ok(Self::Vertical),
            other => Err(mlua::Error::external(format!(
                "rect:split takes \"horizontal\" or \"vertical\", got \"{other}\""
            ))),
        }
    }
}

fn number_of(value: &mlua::Value) -> Option<f64> {
    match value {
        mlua::Value::Integer(value) => Some(*value as f64),
        mlua::Value::Number(value) => Some(*value),
        _ => None,
    }
}

fn is_rect(value: &mlua::Value) -> mlua::Result<bool> {
    Ok(match value {
        mlua::Value::UserData(data) => data.is::<LuaRect>(),
        mlua::Value::Table(table) => table.contains_key("width")? || table.contains_key(3)?,
        _ => false,
    })
}

fn rounded(value: f64) -> mlua::Result<i64> {
    if !value.is_finite() {
        return Err(mlua::Error::external(format!("a rect cannot have a coordinate of {value}")));
    }
    Ok(value.round() as i64)
}

lua_typedef!(Rect => LuaRect {
    fn(x: number, y: number, width: number, height: number) -> Rect;
    fn(position: Point, size: Size) -> Rect;
    fn(rect: Rect) -> Rect;
    fn(table: table) -> Rect;
    let x: number;
    let y: number;
    let width: number;
    let height: number;
    fn contains(point: Point) -> boolean;
    fn intersects(other: Rect) -> boolean;
    fn intersection(other: Rect) -> Option<Rect>;
    fn merge(other: Rect) -> Rect;
    fn inset(top: number, right: Option<number>, bottom: Option<number>, left: Option<number>) -> Rect;
    fn center() -> Point;
    fn constrain(other: PointOrRect) -> PointOrRect;
    fn split(axis: SplitAxis, ratio: number, gap: Option<number>) -> (Rect, Rect);
});

lua_typedef!(Size => LuaSize<f64, Logical> {
    let width: number;
    let height: number;
});

lua_typedef!(Point => LuaPoint<f64, Logical> {
    fn(new: Point) -> Point;
    fn(x: number, y: number) -> Point;
    let x: number;
    let y: number;
    fn add(other: Point) -> nil;
});

pub fn boolean_option(options: Option<mlua::Table>, owner: &str, option: &str) -> mlua::Result<bool> {
    let Some(options) = options else { return Ok(false) };
    for pair in options.pairs::<mlua::Value, mlua::Value>() {
        let (key, _) = pair?;
        if !matches!(&key, mlua::Value::String(name) if name.to_str().is_ok_and(|name| name == option)) {
            return Err(mlua::Error::external(format!("{owner} options take only {option}, got {}", key.to_string()?)));
        }
    }
    match options.get::<mlua::Value>(option)? {
        mlua::Value::Nil => Ok(false),
        mlua::Value::Boolean(value) => Ok(value),
        other => Err(mlua::Error::external(format!("{option} takes a boolean, got a {}", other.type_name()))),
    }
}
