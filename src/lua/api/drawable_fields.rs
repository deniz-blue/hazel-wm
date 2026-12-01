use std::{path::PathBuf, rc::Rc};

use mlua::{IntoLua, Lua, Table, Value};

use crate::lua::api::named_values::{name_of, quoted_name_list, value_named};
use smithay::wayland::shell::wlr_layer::Layer;

use crate::{
    core::{
        GlobalHazel,
        animation::value::ValueKind,
        backdrop::Backdrop,
        compositor::HazelCompositor,
        drawing::{
            drawable::{
                Animatable, AxisAnchors, Drawable, DrawablePlacement, MAXIMUM_BORDER_WIDTH, MAXIMUM_FONT_SIZE, MAXIMUM_OFFSET, MAXIMUM_SIZE, PlainOrAnimated,
                TextAlignX, TextAlignY,
            },
            image::{DecodedImage, ImageCache, ImageFit},
            pixels::Color,
            text::{FontSource, FontSpec},
        },
    },
    lua::{
        api::{
            anim::LuaAnimated,
            anim_values::animated_from_lua,
            color::LuaColor,
            field_setter::add_field_setter,
            geometry::{LuaPoint, LuaRect, LuaSize},
            insets::LuaInsets,
            wm_windows::Window as LuaWindow,
        },
        runtime::compositor_dir,
        typedefs::{TableShape, signature::signature_name, typed_registration::TypedFields},
    },
};

pub struct DrawableField {
    pub name: &'static str,
    pub lua_type: &'static str,
}

const fn field(name: &'static str, lua_type: &'static str) -> DrawableField {
    DrawableField { name, lua_type }
}

pub const PLACEMENT_FIELDS: [DrawableField; 9] = [
    field("left", "AnimatedOr<number>?"),
    field("top", "AnimatedOr<number>?"),
    field("right", "AnimatedOr<number>?"),
    field("bottom", "AnimatedOr<number>?"),
    field("width", "AnimatedOr<number>?"),
    field("height", "AnimatedOr<number>?"),
    field("z", "integer"),
    field("visible", "boolean"),
    field("layer", "DrawableLayer?"),
];
pub const SHORTHAND_FIELDS: [(DrawableField, &[&str]); 4] = [
    (field("size", "Size?"), &["width", "height"]),
    (field("position", "Point?"), &["left", "top"]),
    (field("rect", "Rect?"), &["left", "top", "width", "height"]),
    (field("inset", "Insets?"), &["top", "right", "bottom", "left"]),
];
pub const RECT_FIELDS: [DrawableField; 4] = [
    field("color", "AnimatedOr<Color|string>?"),
    field("radius", "AnimatedOr<number>"),
    field("border_width", "AnimatedOr<number>"),
    field("border_color", "AnimatedOr<Color|string>"),
];
pub const TEXT_FIELDS: [DrawableField; 6] = [
    field("text", "string"),
    field("font", "Font"),
    field("color", "AnimatedOr<Color|string>"),
    field("wrap", "boolean"),
    field("align_x", "TextAlignX"),
    field("align_y", "TextAlignY"),
];
pub const IMAGE_FIELDS: [DrawableField; 2] = [field("path", "string"), field("fit", "ImageFit")];
pub const WINDOW_FIELDS: [DrawableField; 3] = [field("window", "Window?"), field("popups", "boolean"), field("fit", "ImageFit")];
pub const FONT: TableShape = TableShape {
    name: "Font",
    description: None,
    fields: &[
        "family: string? # a family name, or \"sans-serif\", \"serif\", \"monospace\"; the default is \"sans-serif\"",
        "file: string? # path of a font file, instead of a family",
        "size: number? # logical pixels, above 0 and at most 1024; the default is 14",
        "weight: integer? # 1 to 1000; the default is 400",
    ],
};

pub fn own_fields(drawable: &Drawable) -> &'static [DrawableField] {
    match drawable {
        Drawable::Rect(_) => &RECT_FIELDS,
        Drawable::Text(_) => &TEXT_FIELDS,
        Drawable::Image(_) => &IMAGE_FIELDS,
        Drawable::Window(_) => &WINDOW_FIELDS,
    }
}

fn field_names(drawable: &Drawable) -> Vec<&'static str> {
    PLACEMENT_FIELDS.iter().chain(own_fields(drawable)).map(|field| field.name).collect()
}

fn no_such_field(drawable: &Drawable, name: &str) -> mlua::Error {
    mlua::Error::external(format!("{} has no field {name:?}; it has kind, {}", drawable.type_name(), field_names(drawable).join(", ")))
}

fn is_animated(value: &Value) -> bool {
    matches!(value, Value::UserData(data) if data.is::<LuaAnimated>())
}

fn plain_number(value: &Value, name: &str) -> mlua::Result<f64> {
    match value {
        Value::Integer(number) => Ok(*number as f64),
        Value::Number(number) if number.is_finite() => Ok(*number),
        Value::Number(number) => Err(mlua::Error::external(format!("{name} must be a finite number, got {number}"))),
        other => Err(mlua::Error::external(format!("{name} takes a number or an Animated number, got a {}", other.type_name()))),
    }
}

fn number_within(value: &Value, name: &str, minimum: i32, maximum: i32) -> mlua::Result<f64> {
    let number = plain_number(value, name)?;
    if number < f64::from(minimum) || number > f64::from(maximum) {
        return Err(mlua::Error::external(format!("{name} must be between {minimum} and {maximum}, got {number}")));
    }
    Ok(number)
}

fn integer_within(value: &Value, name: &str, minimum: i32, maximum: i32) -> mlua::Result<i32> {
    Ok(number_within(value, name, minimum, maximum)?.round() as i32)
}

fn plain_colour(value: &Value, name: &str) -> mlua::Result<Color> {
    let color = LuaColor::of_value(value)
        .unwrap_or_else(|| Err(mlua::Error::external(format!("{name} takes a Color, a \"#rrggbb\" string or an Animated Color, got a {}", value.type_name()))));
    color.map(LuaColor::pixel).map_err(|error| mlua::Error::external(format!("{name}: {error}")))
}

fn number_or_animated(
    previous: Option<&PlainOrAnimated<f64>>,
    value: &Value,
    name: &str,
    minimum: i32,
    maximum: i32,
    now_ms: f64,
) -> mlua::Result<PlainOrAnimated<f64>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(ValueKind::Number))?;
        let resting = previous.map_or_else(|| animation.target().as_number(), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(number_within(value, name, minimum, maximum)?))
}

pub fn colour_or_animated(previous: Option<&PlainOrAnimated<Color>>, value: &Value, name: &str, now_ms: f64) -> mlua::Result<PlainOrAnimated<Color>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(ValueKind::Color))?;
        let resting = previous.map_or_else(|| Color::from_value(animation.target()), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(plain_colour(value, name)?))
}

pub fn add_backdrop_color_field<T: mlua::UserData + 'static, F: mlua::UserDataFields<T>>(
    fields: &mut F,
    signature: &'static str,
    backdrop: fn(&mut HazelCompositor) -> &mut Backdrop,
) {
    let name = signature_name(signature);
    fields
        .add_typed_field(signature, move |lua, _| GlobalHazel::try_with(|hazel| LuaAnimated(backdrop(&mut hazel.compositor).color.animation()).into_lua(lua)));
    add_field_setter(fields, name, move |_, _, value: Value| {
        GlobalHazel::try_with(|hazel| {
            let now_ms = hazel.compositor.frame_clock.now_ms();
            let backdrop = backdrop(&mut hazel.compositor);
            backdrop.color = colour_or_animated(Some(&backdrop.color), &value, name, now_ms)?;
            Ok(())
        })
    });
}

fn absent(value: &Value) -> bool {
    matches!(value, Value::Nil | Value::Boolean(false))
}

fn anchor(previous: Option<&PlainOrAnimated<f64>>, value: &Value, name: &str, is_length: bool, now_ms: f64) -> mlua::Result<Option<PlainOrAnimated<f64>>> {
    if absent(value) {
        return Ok(None);
    }
    let (minimum, maximum) = if is_length { (0, MAXIMUM_SIZE) } else { (-MAXIMUM_OFFSET, MAXIMUM_OFFSET) };
    number_or_animated(previous, value, name, minimum, maximum, now_ms).map(Some)
}

fn anchor_slot<'a>(placement: &'a mut DrawablePlacement, name: &str) -> Option<(&'a mut Option<PlainOrAnimated<f64>>, bool)> {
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

fn anchor_value<'a>(placement: &'a DrawablePlacement, name: &str) -> Option<&'a Option<PlainOrAnimated<f64>>> {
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

pub const DRAWABLE_LAYERS: [(&str, Layer); 4] =
    [("background", Layer::Background), ("bottom", Layer::Bottom), ("top", Layer::Top), ("overlay", Layer::Overlay)];
pub const TEXT_ALIGNS_X: [(&str, TextAlignX); 3] = [("left", TextAlignX::Left), ("center", TextAlignX::Center), ("right", TextAlignX::Right)];
pub const TEXT_ALIGNS_Y: [(&str, TextAlignY); 3] = [("top", TextAlignY::Top), ("center", TextAlignY::Center), ("bottom", TextAlignY::Bottom)];
pub const IMAGE_FITS: [(&str, ImageFit); 3] = [("stretch", ImageFit::Stretch), ("contain", ImageFit::Contain), ("cover", ImageFit::Cover)];

fn named_field_value<T: Copy>(table: &[(&'static str, T)], field: &str, value: &Value) -> mlua::Result<T> {
    let Value::String(name) = value else {
        return Err(mlua::Error::external(format!("{field} takes {}, got a {}", quoted_name_list(table), value.type_name())));
    };
    let name = name.to_str()?;
    value_named(table, &name).ok_or_else(|| mlua::Error::external(format!("{field} must be {}, got {:?}", quoted_name_list(table), &*name)))
}

fn layer_from_value(value: &Value) -> mlua::Result<Option<Layer>> {
    match value {
        Value::Nil => Ok(None),
        Value::String(_) => named_field_value(&DRAWABLE_LAYERS, "layer", value).map(Some),
        other => Err(mlua::Error::external(format!("layer takes a string or nil, got a {}", other.type_name()))),
    }
}

pub fn image_path(value: &Value) -> mlua::Result<String> {
    match value {
        Value::String(path) => Ok(path.to_str()?.to_owned()),
        Value::Nil => Err(mlua::Error::external("an image drawable needs a path to a PNG file")),
        other => Err(mlua::Error::external(format!("path takes a string, got a {}", other.type_name()))),
    }
}

pub fn pictured_window(value: &Value) -> mlua::Result<Option<smithay::desktop::Window>> {
    match value {
        Value::Nil => Ok(None),
        Value::UserData(data) if data.is::<LuaWindow>() => Ok(Some(data.borrow::<LuaWindow>()?.0.clone())),
        other => Err(mlua::Error::external(format!("window takes a Window or nil, got a {}", other.type_name()))),
    }
}

pub fn load_image(path: &str, images: &mut ImageCache) -> mlua::Result<Rc<DecodedImage>> {
    let path = PathBuf::from(path);
    let full_path = if path.is_absolute() { path } else { compositor_dir().map_err(mlua::Error::external)?.join(path) };
    images.load(&full_path).map_err(mlua::Error::external)
}

fn only_known_keys(table: &Table, known: &[&str], what: &str) -> mlua::Result<()> {
    for pair in table.pairs::<Value, Value>() {
        let (key, _) = pair?;
        match &key {
            Value::String(name) if known.contains(&&*name.to_str()?) => {}
            Value::String(name) => {
                return Err(mlua::Error::external(format!("{what} has no field {:?}, it has {}", name.to_str()?, known.join(", "))));
            }
            other => return Err(mlua::Error::external(format!("{what} fields are named by strings, got a {}", other.type_name()))),
        }
    }
    Ok(())
}

pub fn font_spec(value: Value) -> mlua::Result<FontSpec> {
    let mut font = FontSpec::default();
    let table = match value {
        Value::Nil => return Ok(font),
        Value::Table(table) => table,
        other => return Err(mlua::Error::external(format!("a font is described by a table, got a {}", other.type_name()))),
    };
    let font_keys: Vec<&str> = FONT.fields.iter().map(|field| signature_name(field)).collect();
    only_known_keys(&table, &font_keys, "a font")?;
    match (table.get::<Option<String>>("family")?, table.get::<Option<String>>("file")?) {
        (Some(_), Some(_)) => return Err(mlua::Error::external("a font has a family or a file, not both")),
        (Some(family), None) => font.source = FontSource::Family(family),
        (None, Some(file)) => font.source = FontSource::File(PathBuf::from(file)),
        (None, None) => {}
    }
    if let Some(size) = table.get::<Option<f32>>("size")? {
        if !(size > 0.0 && size <= MAXIMUM_FONT_SIZE) {
            return Err(mlua::Error::external(format!("font size must be above 0 and at most {MAXIMUM_FONT_SIZE}, got {size}")));
        }
        font.size = size;
    }
    if let Some(weight) = table.get::<Option<f64>>("weight")? {
        if !(1.0..=1000.0).contains(&weight.round()) {
            return Err(mlua::Error::external("font weight must be between 1 and 1000"));
        }
        font.weight = weight.round() as u16;
    }
    Ok(font)
}

fn font_into_lua(lua: &Lua, font: &FontSpec) -> mlua::Result<Value> {
    let table = lua.create_table()?;
    match &font.source {
        FontSource::Family(family) => table.set("family", family.as_str())?,
        FontSource::File(file) => table.set("file", file.to_string_lossy().into_owned())?,
    }
    table.set("size", font.size)?;
    table.set("weight", font.weight)?;
    Ok(Value::Table(table))
}

fn set_placement_field(placement: &mut DrawablePlacement, name: &str, value: &Value) -> mlua::Result<bool> {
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

fn boolean(value: &Value, name: &str) -> mlua::Result<bool> {
    match value {
        Value::Boolean(boolean) => Ok(*boolean),
        other => Err(mlua::Error::external(format!("{name} takes a boolean, got a {}", other.type_name()))),
    }
}

pub fn set_field(drawable: &mut Drawable, name: &str, value: &Value, now_ms: f64, images: &mut ImageCache) -> mlua::Result<()> {
    if let Some((slot, is_length)) = anchor_slot(drawable.placement_mut(), name) {
        *slot = anchor(slot.as_ref(), value, name, is_length, now_ms)?;
        return Ok(());
    }
    if set_placement_field(drawable.placement_mut(), name, value)? {
        return Ok(());
    }
    match (name, &mut *drawable) {
        ("color", Drawable::Rect(rect)) => {
            rect.color = if absent(value) { None } else { Some(colour_or_animated(rect.color.as_ref(), value, name, now_ms)?) };
        }
        ("radius", Drawable::Rect(rect)) => rect.radius = number_or_animated(Some(&rect.radius), value, name, 0, MAXIMUM_SIZE, now_ms)?,
        ("border_width", Drawable::Rect(rect)) => {
            rect.border_width = number_or_animated(Some(&rect.border_width), value, name, 0, MAXIMUM_BORDER_WIDTH, now_ms)?;
        }
        ("border_color", Drawable::Rect(rect)) => rect.border_color = colour_or_animated(Some(&rect.border_color), value, name, now_ms)?,
        ("text", Drawable::Text(text)) => match value {
            Value::String(string) => string.to_str()?.clone_into(&mut text.text),
            Value::Integer(_) | Value::Number(_) => text.text = value.to_string()?,
            other => return Err(mlua::Error::external(format!("text takes a string, got a {}", other.type_name()))),
        },
        ("font", Drawable::Text(text)) => text.font = font_spec(value.clone())?,
        ("color", Drawable::Text(text)) => text.color = colour_or_animated(Some(&text.color), value, name, now_ms)?,
        ("wrap", Drawable::Text(text)) => text.wrap = boolean(value, name)?,
        ("align_x", Drawable::Text(text)) => text.align_x = named_field_value(&TEXT_ALIGNS_X, "align_x", value)?,
        ("align_y", Drawable::Text(text)) => text.align_y = named_field_value(&TEXT_ALIGNS_Y, "align_y", value)?,
        ("path", Drawable::Image(image)) => {
            let path = image_path(value)?;
            image.image = load_image(&path, images)?;
            image.path = path;
        }
        ("fit", Drawable::Image(image)) => image.fit = named_field_value(&IMAGE_FITS, "fit", value)?,
        ("window", Drawable::Window(picture)) => picture.show_window(pictured_window(value)?),
        ("popups", Drawable::Window(picture)) => picture.popups = boolean(value, name)?,
        ("fit", Drawable::Window(picture)) => picture.fit = named_field_value(&IMAGE_FITS, "fit", value)?,
        _ => return Err(no_such_field(drawable, name)),
    }
    Ok(())
}

pub fn get_field(lua: &Lua, drawable: &Drawable, name: &str) -> mlua::Result<Value> {
    let animated = |property: &PlainOrAnimated<_>| LuaAnimated(property.animation()).into_lua(lua);
    let placement = drawable.placement();
    if let Some(anchor) = anchor_value(placement, name) {
        return anchor.as_ref().map_or(Ok(Value::Nil), |anchor| LuaAnimated(anchor.animation()).into_lua(lua));
    }
    match (name, drawable) {
        ("kind", drawable) => drawable.kind().into_lua(lua),
        ("z", _) => placement.z.into_lua(lua),
        ("visible", _) => placement.visible.into_lua(lua),
        ("layer", _) => placement.layer.and_then(|layer| name_of(&DRAWABLE_LAYERS, layer)).into_lua(lua),
        ("color", Drawable::Rect(rect)) => rect.color.as_ref().map_or(Ok(Value::Nil), |color| LuaAnimated(color.animation()).into_lua(lua)),
        ("radius", Drawable::Rect(rect)) => animated(&rect.radius),
        ("border_width", Drawable::Rect(rect)) => animated(&rect.border_width),
        ("border_color", Drawable::Rect(rect)) => LuaAnimated(rect.border_color.animation()).into_lua(lua),
        ("text", Drawable::Text(text)) => text.text.as_str().into_lua(lua),
        ("font", Drawable::Text(text)) => font_into_lua(lua, &text.font),
        ("color", Drawable::Text(text)) => LuaAnimated(text.color.animation()).into_lua(lua),
        ("wrap", Drawable::Text(text)) => text.wrap.into_lua(lua),
        ("align_x", Drawable::Text(text)) => name_of(&TEXT_ALIGNS_X, text.align_x).into_lua(lua),
        ("align_y", Drawable::Text(text)) => name_of(&TEXT_ALIGNS_Y, text.align_y).into_lua(lua),
        ("path", Drawable::Image(image)) => image.path.as_str().into_lua(lua),
        ("fit", Drawable::Image(image)) => name_of(&IMAGE_FITS, image.fit).into_lua(lua),
        ("window", Drawable::Window(picture)) => picture.live_window().cloned().map(LuaWindow).into_lua(lua),
        ("popups", Drawable::Window(picture)) => picture.popups.into_lua(lua),
        ("fit", Drawable::Window(picture)) => name_of(&IMAGE_FITS, picture.fit).into_lua(lua),
        _ => Err(no_such_field(drawable, name)),
    }
}

fn shorthand_sides(table: &Table, shorthand: &str) -> mlua::Result<Vec<f64>> {
    if is_animated(&table.get::<Value>(shorthand)?) {
        return Err(mlua::Error::external(format!("{shorthand} takes a plain value; animate the fields it sets one by one")));
    }
    Ok(match shorthand {
        "size" => {
            let size = table.get::<LuaSize>(shorthand)?.0;
            vec![size.w, size.h]
        }
        "position" => {
            let point = table.get::<LuaPoint>(shorthand)?.0;
            vec![point.x, point.y]
        }
        "rect" => {
            let rect = table.get::<LuaRect>(shorthand)?.0;
            vec![rect.loc.x, rect.loc.y, rect.size.w, rect.size.h]
        }
        _ => table.get::<LuaInsets>(shorthand)?.sides().to_vec(),
    })
}

pub fn drawable_from_table(mut drawable: Drawable, table: &Table, now_ms: f64, images: &mut ImageCache) -> mlua::Result<Drawable> {
    let mut spread: Vec<(&'static str, &'static str, f64)> = Vec::new();
    for (shorthand, fields) in &SHORTHAND_FIELDS {
        if table.contains_key(shorthand.name)? {
            let sides = shorthand_sides(table, shorthand.name)?;
            spread.extend(fields.iter().zip(sides).map(|(field, side)| (shorthand.name, *field, side)));
        }
    }
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let Value::String(name) = &key else {
            return Err(mlua::Error::external(format!("{} fields are named by strings, got a {}", drawable.type_name(), key.type_name())));
        };
        let name = name.to_str()?.to_owned();
        if name == "kind" {
            return Err(mlua::Error::external("kind comes from DrawableRect, DrawableText, DrawableImage or DrawableWindow, not from the table"));
        }
        if SHORTHAND_FIELDS.iter().any(|(shorthand, _)| shorthand.name == name) {
            continue;
        }
        if let Some((shorthand, _, _)) = spread.iter().find(|(_, field, _)| *field == name) {
            return Err(mlua::Error::external(format!("{shorthand} sets {name}, so {name} cannot be given too")));
        }
        set_field(&mut drawable, &name, &value, now_ms, images)?;
    }
    for (index, (shorthand, field, side)) in spread.iter().enumerate() {
        if let Some((other, _, _)) = spread[..index].iter().find(|(_, earlier, _)| earlier == field) {
            return Err(mlua::Error::external(format!("{other} and {shorthand} both set {field}")));
        }
        set_field(&mut drawable, field, &Value::Number(*side), now_ms, images)?;
    }
    drawable.check().map_err(mlua::Error::external)?;
    Ok(drawable)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::core::drawing::{
        drawable::{DrawableImage, DrawableRect, DrawableText},
        window_picture::DrawableWindow,
    };

    fn rectangle(lua: &Lua, source: &str) -> mlua::Result<Drawable> {
        let table: Table = lua.load(source).eval()?;
        drawable_from_table(Drawable::Rect(DrawableRect::default()), &table, 0.0, &mut ImageCache::default())
    }

    #[test]
    fn a_named_field_lists_its_names_when_given_another() {
        let lua = Lua::new();
        let text = |text: &str| Value::String(lua.create_string(text).unwrap());
        let error = named_field_value(&TEXT_ALIGNS_X, "align_x", &text("middle")).unwrap_err().to_string();
        assert_eq!(error, "align_x must be \"left\", \"center\" or \"right\", got \"middle\"");
        let error = named_field_value(&TEXT_ALIGNS_X, "align_x", &Value::Integer(3)).unwrap_err().to_string();
        assert_eq!(error, "align_x takes \"left\", \"center\" or \"right\", got a integer");
        let error = layer_from_value(&text("under")).unwrap_err().to_string();
        assert_eq!(error, "layer must be \"background\", \"bottom\", \"top\" or \"overlay\", got \"under\"");
        let error = layer_from_value(&Value::Integer(3)).unwrap_err().to_string();
        assert_eq!(error, "layer takes a string or nil, got a integer");
        assert_eq!(layer_from_value(&Value::Nil).unwrap(), None);
    }

    #[test]
    fn a_table_sets_each_field_it_names() {
        let lua = Lua::new();
        let drawable = rectangle(&lua, "{ left = -2.4, right = -2, top = 0, height = 24, radius = 6, color = '#88c0d0', z = 1 }").unwrap();
        let offsets = drawable.placement().horizontal.offsets_at(0.0);
        assert_eq!((offsets.start, offsets.end, offsets.length), (Some(-2.4), Some(-2.0), None));
        assert_eq!(drawable.placement().z, 1);
        let Drawable::Rect(rect) = &drawable else { unreachable!() };
        assert_eq!(rect.style_at(0.0).radius, 6);
        assert!(rect.color.is_some());
    }

    #[test]
    fn a_rect_refuses_text_fields_and_names_its_own() {
        let lua = Lua::new();
        let error = rectangle(&lua, "{ text = 'hi' }").unwrap_err().to_string();
        assert!(error.contains("DrawableRect has no field \"text\"") && error.contains("border_color"), "{error}");
        let error = rectangle(&lua, "{ kind = 'rect' }").unwrap_err().to_string();
        assert!(error.contains("kind comes from DrawableRect"), "{error}");
    }

    fn anchors(drawable: &Drawable) -> [Option<f64>; 6] {
        let (across, down) = (drawable.placement().horizontal.offsets_at(0.0), drawable.placement().vertical.offsets_at(0.0));
        [across.start, down.start, across.end, down.end, across.length, down.length]
    }

    #[test]
    fn shorthands_spread_into_the_edges_they_name() {
        let lua = Lua::new();
        let spread = |source: &str| anchors(&rectangle(&lua, source).unwrap());
        assert_eq!(spread("{ size = { width = 3, height = 4 }, position = { x = 1, y = 2 } }"), [Some(1.0), Some(2.0), None, None, Some(3.0), Some(4.0)]);
        assert_eq!(spread("{ rect = { x = 1, y = 2, width = 3, height = 4 } }"), [Some(1.0), Some(2.0), None, None, Some(3.0), Some(4.0)]);
        assert_eq!(spread("{ inset = { top = 1, right = 2, bottom = 3, left = 4 } }"), [Some(4.0), Some(1.0), Some(2.0), Some(3.0), None, None]);
        assert_eq!(spread("{ size = { width = 3, height = 4 }, right = 5, bottom = 6 }"), [None, None, Some(5.0), Some(6.0), Some(3.0), Some(4.0)]);
    }

    #[test]
    fn a_shorthand_cannot_share_an_edge_or_add_a_third_to_an_axis() {
        let lua = Lua::new();
        let error = |source: &str| rectangle(&lua, source).unwrap_err().to_string();
        assert!(error("{ size = { width = 3, height = 4 }, width = 5 }").contains("size sets width, so width cannot be given too"));
        assert!(error("{ size = { width = 3, height = 4 }, rect = { x = 0, y = 0, width = 1, height = 1 } }").contains("size and rect both set width"));
        assert!(error("{ rect = { x = 0, y = 0, width = 1, height = 1 }, right = 0 }").contains("cannot all be set"));
    }

    #[test]
    fn a_text_has_a_height_like_every_kind() {
        let lua = Lua::new();
        let table: Table = lua.load("{ top = 0, bottom = 0, height = nil }").eval().unwrap();
        drawable_from_table(Drawable::Text(DrawableText::default()), &table, 0.0, &mut ImageCache::default()).unwrap();
        let table: Table = lua.load("{ height = 3 }").eval().unwrap();
        let text = drawable_from_table(Drawable::Text(DrawableText::default()), &table, 0.0, &mut ImageCache::default()).unwrap();
        assert_eq!(anchors(&text)[5], Some(3.0));
    }

    #[test]
    fn values_outside_the_limits_are_refused() {
        let lua = Lua::new();
        assert!(rectangle(&lua, "{ width = -1 }").is_err());
        assert!(rectangle(&lua, &format!("{{ width = {} }}", MAXIMUM_SIZE + 1)).is_err());
        assert!(rectangle(&lua, &format!("{{ left = {} }}", MAXIMUM_OFFSET + 1)).is_err());
        assert!(rectangle(&lua, "{ left = 0, right = 0, width = 3 }").unwrap_err().to_string().contains("cannot all be set"));
        assert!(rectangle(&lua, "{ color = 'red' }").is_err());
    }

    #[test]
    fn nil_or_false_clears_an_anchor_and_the_color() {
        let lua = Lua::new();
        let mut drawable = rectangle(&lua, "{ left = 3, width = 5, color = '#ffffff' }").unwrap();
        set_field(&mut drawable, "width", &Value::Nil, 0.0, &mut ImageCache::default()).unwrap();
        set_field(&mut drawable, "color", &Value::Boolean(false), 0.0, &mut ImageCache::default()).unwrap();
        assert!(drawable.placement().horizontal.length.is_none());
        let Drawable::Rect(rect) = &drawable else { unreachable!() };
        assert!(rect.color.is_none());
    }

    #[test]
    fn an_image_loads_its_path_and_reads_back_its_fit() {
        use crate::core::drawing::image::{empty_test_dir, write_test_png};
        let lua = Lua::new();
        let path = empty_test_dir("fields").join("dot.png");
        write_test_png(&path, 2, 3, png::ColorType::Rgb, &[0; 18]);
        let mut images = ImageCache::default();
        let path_text = path.to_string_lossy().into_owned();
        let image = load_image(&path_text, &mut images).unwrap();
        let table: Table = lua.load(format!("{{ path = {path_text:?}, fit = 'cover', left = 4 }}")).eval().unwrap();
        let drawable = drawable_from_table(Drawable::Image(DrawableImage::new(path_text.clone(), image)), &table, 0.0, &mut images).unwrap();
        assert_eq!(get_field(&lua, &drawable, "fit").unwrap().to_string().unwrap(), "cover");
        assert_eq!(get_field(&lua, &drawable, "path").unwrap().to_string().unwrap(), path_text);
        let Drawable::Image(image) = &drawable else { unreachable!() };
        assert_eq!((image.image.width, image.image.height), (2, 3));
    }

    #[test]
    fn an_image_refuses_a_missing_file_naming_it_and_an_unknown_fit() {
        let lua = Lua::new();
        let mut images = ImageCache::default();
        let error = load_image("/nonexistent/hazel/picture.png", &mut images).unwrap_err().to_string();
        assert!(error.contains("/nonexistent/hazel/picture.png"), "{error}");
        assert!(image_path(&Value::Nil).unwrap_err().to_string().contains("needs a path"));
        let path = crate::core::drawing::image::empty_test_dir("fit").join("dot.png");
        crate::core::drawing::image::write_test_png(&path, 1, 1, png::ColorType::Rgb, &[0; 3]);
        let image = load_image(&path.to_string_lossy(), &mut images).unwrap();
        let mut drawable = Drawable::Image(DrawableImage::new(path.to_string_lossy().into_owned(), image));
        let fit = Value::String(lua.create_string("fill").unwrap());
        assert!(set_field(&mut drawable, "fit", &fit, 0.0, &mut images).unwrap_err().to_string().contains("\"stretch\", \"contain\" or \"cover\""));
        let error = set_field(&mut drawable, "fill", &fit, 0.0, &mut images).unwrap_err().to_string();
        assert!(error.contains("DrawableImage has no field \"fill\"") && error.contains("path, fit"), "{error}");
    }

    #[test]
    fn a_window_picture_takes_a_window_or_nil_and_names_its_fields() {
        let lua = Lua::new();
        assert!(pictured_window(&Value::Nil).unwrap().is_none());
        let error = pictured_window(&Value::Integer(3)).unwrap_err().to_string();
        assert!(error.contains("window takes a Window or nil, got a integer"), "{error}");
        let mut drawable = Drawable::Window(DrawableWindow::new(None));
        let fit = Value::String(lua.create_string("contain").unwrap());
        set_field(&mut drawable, "fit", &fit, 0.0, &mut ImageCache::default()).unwrap();
        set_field(&mut drawable, "popups", &Value::Boolean(true), 0.0, &mut ImageCache::default()).unwrap();
        assert_eq!(get_field(&lua, &drawable, "fit").unwrap().to_string().unwrap(), "contain");
        assert_eq!(get_field(&lua, &drawable, "popups").unwrap(), Value::Boolean(true));
        assert!(get_field(&lua, &drawable, "window").unwrap().is_nil());
        let error = set_field(&mut drawable, "path", &fit, 0.0, &mut ImageCache::default()).unwrap_err().to_string();
        assert!(error.contains("DrawableWindow has no field \"path\"") && error.contains("window, popups, fit"), "{error}");
    }

    #[test]
    fn the_font_reads_back_as_a_table() {
        let lua = Lua::new();
        let table: Table = lua.load("{ font = { size = 13 }, text = 'x' }").eval().unwrap();
        let drawable = drawable_from_table(Drawable::Text(DrawableText::default()), &table, 0.0, &mut ImageCache::default()).unwrap();
        let Value::Table(font) = get_field(&lua, &drawable, "font").unwrap() else { panic!("font is not a table") };
        assert_eq!(font.get::<f32>("size").unwrap(), 13.0);
        assert_eq!(font.get::<String>("family").unwrap(), "sans-serif");
    }
}
