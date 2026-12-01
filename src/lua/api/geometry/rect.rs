use smithay::utils::{Logical, Point, Rectangle};

pub struct LuaRect(pub Rectangle<f64, Logical>);

impl LuaRect {
    pub(super) fn contains(&self, point: Point<f64, Logical>) -> bool {
        self.0.contains(point)
    }

    pub(super) fn intersects(&self, other: &LuaRect) -> bool {
        self.0.overlaps(other.0)
    }

    pub(super) fn intersection(&self, other: &LuaRect) -> Option<LuaRect> {
        self.0.intersection(other.0).map(LuaRect)
    }

    pub(super) fn merge(&self, other: &LuaRect) -> LuaRect {
        LuaRect(self.0.merge(other.0))
    }

    pub(super) fn inset(&self, top: f64, right: f64, bottom: f64, left: f64) -> mlua::Result<LuaRect> {
        let rect = &self.0;
        Self::from_extents(rect.loc.x + left, rect.loc.y + top, (rect.size.w - left - right).max(0.0), (rect.size.h - top - bottom).max(0.0))
    }

    pub(super) fn center(&self) -> Point<f64, Logical> {
        let rect = &self.0;
        Point::new(rect.loc.x + rect.size.w / 2.0, rect.loc.y + rect.size.h / 2.0)
    }

    pub(super) fn constrain_point(&self, point: Point<f64, Logical>) -> Point<f64, Logical> {
        let rect = &self.0;
        let along = |value: f64, start: f64, length: f64| value.clamp(start, start + (length - 1.0).max(0.0));
        Point::new(along(point.x, rect.loc.x, rect.size.w), along(point.y, rect.loc.y, rect.size.h))
    }

    pub(super) fn constrain_rect(&self, other: &LuaRect) -> LuaRect {
        let (outer, inner) = (&self.0, &other.0);
        let along = |position: f64, length: f64, start: f64, room: f64| {
            let length = length.min(room);
            (position.clamp(start, start + room - length), length)
        };
        let (x, width) = along(inner.loc.x, inner.size.w, outer.loc.x, outer.size.w);
        let (y, height) = along(inner.loc.y, inner.size.h, outer.loc.y, outer.size.h);
        LuaRect(Rectangle::new((x, y).into(), (width, height).into()))
    }

    pub(super) fn split(&self, axis: SplitAxis, ratio: f64, gap: f64) -> mlua::Result<(LuaRect, LuaRect)> {
        if !(0.0..=1.0).contains(&ratio) {
            return Err(mlua::Error::external(format!("rect:split takes a ratio from 0 to 1, got {ratio}")));
        }
        if !(gap >= 0.0 && gap.is_finite()) {
            return Err(mlua::Error::external(format!("rect:split takes a gap of 0 or more, got {gap}")));
        }
        let rect = &self.0;
        let length = match axis {
            SplitAxis::Horizontal => rect.size.w,
            SplitAxis::Vertical => rect.size.h,
        };
        let free = (length - gap).max(0.0);
        let first = free * ratio;
        let second = free - first;
        let second_start = (first + gap).min(length);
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

    pub(super) fn moved_by(&self, offset: Point<f64, Logical>) -> mlua::Result<LuaRect> {
        let rect = &self.0;
        Self::from_extents(rect.loc.x + offset.x, rect.loc.y + offset.y, rect.size.w, rect.size.h)
    }

    pub(super) fn scaled_by(&self, factor: f64) -> mlua::Result<LuaRect> {
        let rect = &self.0;
        let (left, right) = (rect.loc.x * factor, (rect.loc.x + rect.size.w) * factor);
        let (top, bottom) = (rect.loc.y * factor, (rect.loc.y + rect.size.h) * factor);
        Self::from_extents(left.min(right), top.min(bottom), (right - left).abs(), (bottom - top).abs())
    }

    pub(super) fn from_extents(x: f64, y: f64, width: f64, height: f64) -> mlua::Result<LuaRect> {
        for value in [x, y, width, height] {
            if !value.is_finite() {
                return Err(mlua::Error::external(format!("a rect cannot have a coordinate of {value}")));
            }
        }
        if width < 0.0 || height < 0.0 {
            return Err(mlua::Error::external("a rect cannot have a negative size"));
        }
        Ok(LuaRect(Rectangle::new((x, y).into(), (width, height).into())))
    }

    pub(super) fn from_table(table: &mlua::Table) -> mlua::Result<LuaRect> {
        let x: f64 = table.get("x").or(table.get(1))?;
        let y: f64 = table.get("y").or(table.get(2))?;
        let width: f64 = table.get("width").or(table.get(3))?;
        let height: f64 = table.get("height").or(table.get(4))?;
        Self::from_extents(x, y, width, height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SplitAxis {
    Horizontal,
    Vertical,
}

impl SplitAxis {
    pub(super) fn from_name(name: &str) -> mlua::Result<Self> {
        match name {
            "horizontal" => Ok(Self::Horizontal),
            "vertical" => Ok(Self::Vertical),
            other => Err(mlua::Error::external(format!("rect:split takes \"horizontal\" or \"vertical\", got \"{other}\""))),
        }
    }
}

pub(super) fn is_rect(value: &mlua::Value) -> mlua::Result<bool> {
    Ok(match value {
        mlua::Value::UserData(data) => data.is::<LuaRect>(),
        mlua::Value::Table(table) => table.contains_key("width")? || table.contains_key(3)?,
        _ => false,
    })
}
