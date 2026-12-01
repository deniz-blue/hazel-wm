use mlua::Value;
use smithay::wayland::shell::wlr_layer::Layer;

use super::field_values::{absent, integer_within, named_field_value, number_or_animated};
use crate::core::drawing::{
    placement::{AxisAnchors, DrawablePlacement, MAXIMUM_OFFSET, MAXIMUM_SIZE},
    plain_or_animated::PlainOrAnimated,
};

pub const DRAWABLE_LAYERS: [(&str, Layer); 4] =
    [("background", Layer::Background), ("bottom", Layer::Bottom), ("top", Layer::Top), ("overlay", Layer::Overlay)];

pub(super) fn anchor(
    previous: Option<&PlainOrAnimated<f64>>,
    value: &Value,
    name: &str,
    is_length: bool,
    now_ms: f64,
) -> mlua::Result<Option<PlainOrAnimated<f64>>> {
    if absent(value) {
        return Ok(None);
    }
    let (minimum, maximum) = if is_length { (0, MAXIMUM_SIZE) } else { (-MAXIMUM_OFFSET, MAXIMUM_OFFSET) };
    number_or_animated(previous, value, name, minimum, maximum, now_ms).map(Some)
}

pub(super) fn anchor_slot<'a>(placement: &'a mut DrawablePlacement, name: &str) -> Option<(&'a mut Option<PlainOrAnimated<f64>>, bool)> {
    let axis: &mut AxisAnchors = match name {
        "left" | "right" | "width" => &mut placement.horizontal,
        "top" | "bottom" | "height" => &mut placement.vertical,
        _ => return None,
    };
    Some(match name {
        "left" | "top" => (&mut axis.start, false),
        "right" | "bottom" => (&mut axis.end, false),
        _ => (&mut axis.length, true),
    })
}

pub(super) fn anchor_value<'a>(placement: &'a DrawablePlacement, name: &str) -> Option<&'a Option<PlainOrAnimated<f64>>> {
    match name {
        "left" => Some(&placement.horizontal.start),
        "right" => Some(&placement.horizontal.end),
        "width" => Some(&placement.horizontal.length),
        "top" => Some(&placement.vertical.start),
        "bottom" => Some(&placement.vertical.end),
        "height" => Some(&placement.vertical.length),
        _ => None,
    }
}

pub(super) fn layer_from_value(value: &Value) -> mlua::Result<Option<Layer>> {
    match value {
        Value::Nil => Ok(None),
        Value::String(_) => named_field_value(&DRAWABLE_LAYERS, "layer", value).map(Some),
        other => Err(mlua::Error::external(format!("layer takes a string or nil, got a {}", other.type_name()))),
    }
}

pub(super) fn set_placement_field(placement: &mut DrawablePlacement, name: &str, value: &Value) -> mlua::Result<bool> {
    match name {
        "z" => placement.z = integer_within(value, "z", i32::MIN, i32::MAX)?,
        "visible" => match value {
            Value::Boolean(visible) => placement.visible = *visible,
            other => return Err(mlua::Error::external(format!("visible takes a boolean, got a {}", other.type_name()))),
        },
        "layer" => placement.layer = layer_from_value(value)?,
        _ => return Ok(false),
    }
    Ok(true)
}
