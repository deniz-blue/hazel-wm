use std::{path::PathBuf, rc::Rc};

use mlua::{IntoLua, Lua, Table, Value};
use smithay::wayland::shell::wlr_layer::Layer;

use crate::{
    core::{
        animation::value::ValueKind,
        drawing::{
            drawable::{
                Animatable, AxisAnchors, Drawable, DrawableContent, MAXIMUM_BORDER_WIDTH, MAXIMUM_FONT_SIZE, MAXIMUM_OFFSET, MAXIMUM_SIZE,
                PlainOrAnimated, TextAlign,
            },
            image::{DecodedImage, ImageCache, ImageFit},
            pixels::{Color, parse_hex_color},
            text::{FontSource, FontSpec},
        },
    },
    lua::{
        api::{anim::LuaAnimated, anim_values::animated_from_lua, wm_windows::Window as LuaWindow},
        runtime::compositor_dir,
    },
};

const COMMON_FIELDS: [&str; 9] = ["left", "top", "right", "bottom", "width", "height", "z", "visible", "layer"];
const RECTANGLE_FIELDS: [&str; 4] = ["fill", "radius", "border_width", "border_color"];
const TEXT_FIELDS: [&str; 6] = ["text", "font", "color", "max_width", "wrap", "align"];
const IMAGE_FIELDS: [&str; 2] = ["path", "fit"];
const WINDOW_FIELDS: [&str; 3] = ["window", "popups", "fit"];
const FONT_KEYS: [&str; 4] = ["family", "file", "size", "weight"];

pub fn field_names(content: &DrawableContent) -> Vec<&'static str> {
    let own: &[&str] = match content {
        DrawableContent::Rectangle(_) => &RECTANGLE_FIELDS,
        DrawableContent::Text(_) => &TEXT_FIELDS,
        DrawableContent::Image(_) => &IMAGE_FIELDS,
        DrawableContent::Window(_) => &WINDOW_FIELDS,
    };
    let mut names: Vec<&'static str> = COMMON_FIELDS.iter().chain(own).copied().collect();
    if matches!(content, DrawableContent::Text(_)) {
        names.retain(|name| *name != "height");
    }
    names
}


fn no_such_field(drawable: &Drawable, name: &str) -> mlua::Error {
    mlua::Error::external(format!(
        "{} Drawable has no field {name:?}; it has kind, {}",
        drawable.content.kind_with_article(),
        field_names(&drawable.content).join(", ")
    ))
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

fn integer_within(value: &Value, name: &str, minimum: i32, maximum: i32) -> mlua::Result<i32> {
    let rounded = plain_number(value, name)?.round();
    if rounded < f64::from(minimum) || rounded > f64::from(maximum) {
        return Err(mlua::Error::external(format!("{name} must be between {minimum} and {maximum}, got {rounded}")));
    }
    Ok(rounded as i32)
}

fn plain_colour(value: &Value, name: &str) -> mlua::Result<Color> {
    let Value::String(text) = value else {
        return Err(mlua::Error::external(format!("{name} takes a colour string or an Animated colour, got a {}", value.type_name())));
    };
    let text = text.to_str()?;
    parse_hex_color(&text).ok_or_else(|| mlua::Error::external(format!("{name} must look like \"#rrggbb\" or \"#rrggbbaa\", got {text:?}")))
}

fn number_or_animated(previous: Option<&PlainOrAnimated<f64>>, value: &Value, name: &str, minimum: i32, maximum: i32, now_ms: f64) -> mlua::Result<PlainOrAnimated<f64>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(ValueKind::Number))?;
        let resting = previous.map_or_else(|| animation.target().as_number(), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(f64::from(integer_within(value, name, minimum, maximum)?)))
}

fn colour_or_animated(previous: Option<&PlainOrAnimated<Color>>, value: &Value, name: &str, now_ms: f64) -> mlua::Result<PlainOrAnimated<Color>> {
    if is_animated(value) {
        let animation = animated_from_lua(value, Some(ValueKind::Color))?;
        let resting = previous.map_or_else(|| Color::from_value(animation.target()), |previous| previous.value_at(now_ms));
        return Ok(PlainOrAnimated::animated_from(previous, animation, resting, now_ms));
    }
    Ok(PlainOrAnimated::Plain(plain_colour(value, name)?))
}

fn absent(value: &Value) -> bool {
    matches!(value, Value::Nil | Value::Boolean(false))
}

fn anchor(previous: &Option<PlainOrAnimated<f64>>, value: &Value, name: &str, is_length: bool, now_ms: f64) -> mlua::Result<Option<PlainOrAnimated<f64>>> {
    if absent(value) {
        return Ok(None);
    }
    let (minimum, maximum) = if is_length { (0, MAXIMUM_SIZE) } else { (-MAXIMUM_OFFSET, MAXIMUM_OFFSET) };
    number_or_animated(previous.as_ref(), value, name, minimum, maximum, now_ms).map(Some)
}

fn anchor_slot<'a>(drawable: &'a mut Drawable, name: &str) -> Option<(&'a mut Option<PlainOrAnimated<f64>>, bool)> {
    let text = matches!(drawable.content, DrawableContent::Text(_));
    let (axis, slot): (&mut AxisAnchors, &str) = match name {
        "left" | "right" | "width" => (&mut drawable.horizontal, name),
        "top" | "bottom" => (&mut drawable.vertical, name),
        "height" if !text => (&mut drawable.vertical, name),
        _ => return None,
    };
    Some(match slot {
        "left" | "top" => (&mut axis.start, false),
        "right" | "bottom" => (&mut axis.end, false),
        _ => (&mut axis.length, true),
    })
}

fn layer_from_name(value: &Value) -> mlua::Result<Option<Layer>> {
    let name = match value {
        Value::Nil => return Ok(None),
        Value::String(name) => name.to_str()?.to_owned(),
        other => return Err(mlua::Error::external(format!("layer takes a string or nil, got a {}", other.type_name()))),
    };
    match name.as_str() {
        "background" => Ok(Some(Layer::Background)),
        "bottom" => Ok(Some(Layer::Bottom)),
        "top" => Ok(Some(Layer::Top)),
        "overlay" => Ok(Some(Layer::Overlay)),
        other => Err(mlua::Error::external(format!("layer must be \"background\", \"bottom\", \"top\" or \"overlay\", got {other:?}"))),
    }
}

fn layer_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Background => "background",
        Layer::Bottom => "bottom",
        Layer::Top => "top",
        Layer::Overlay => "overlay",
    }
}

fn align_from_name(value: &Value) -> mlua::Result<TextAlign> {
    let Value::String(name) = value else {
        return Err(mlua::Error::external(format!("align takes \"left\", \"center\" or \"right\", got a {}", value.type_name())));
    };
    match &*name.to_str()? {
        "left" => Ok(TextAlign::Left),
        "center" => Ok(TextAlign::Center),
        "right" => Ok(TextAlign::Right),
        other => Err(mlua::Error::external(format!("align must be \"left\", \"center\" or \"right\", got {other:?}"))),
    }
}

fn align_name(align: TextAlign) -> &'static str {
    match align {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
    }
}

fn fit_from_name(value: &Value) -> mlua::Result<ImageFit> {
    let Value::String(name) = value else {
        return Err(mlua::Error::external(format!("fit takes \"stretch\", \"contain\" or \"cover\", got a {}", value.type_name())));
    };
    match &*name.to_str()? {
        "stretch" => Ok(ImageFit::Stretch),
        "contain" => Ok(ImageFit::Contain),
        "cover" => Ok(ImageFit::Cover),
        other => Err(mlua::Error::external(format!("fit must be \"stretch\", \"contain\" or \"cover\", got {other:?}"))),
    }
}

fn fit_name(fit: ImageFit) -> &'static str {
    match fit {
        ImageFit::Stretch => "stretch",
        ImageFit::Contain => "contain",
        ImageFit::Cover => "cover",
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
    images.load(&compositor_dir().join(path)).map_err(mlua::Error::external)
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
    only_known_keys(&table, &FONT_KEYS, "a font")?;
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

pub fn set_field(drawable: &mut Drawable, name: &str, value: &Value, now_ms: f64, images: &mut ImageCache) -> mlua::Result<()> {
    if let Some((slot, is_length)) = anchor_slot(drawable, name) {
        *slot = anchor(slot, value, name, is_length, now_ms)?;
        return Ok(());
    }
    match (name, &mut drawable.content) {
        ("z", _) => drawable.z = integer_within(value, "z", i32::MIN, i32::MAX)?,
        ("visible", _) => match value {
            Value::Boolean(visible) => drawable.visible = *visible,
            other => return Err(mlua::Error::external(format!("visible takes a boolean, got a {}", other.type_name()))),
        },
        ("layer", _) => drawable.layer = layer_from_name(value)?,
        ("fill", DrawableContent::Rectangle(fields)) => {
            fields.fill = if absent(value) { None } else { Some(colour_or_animated(fields.fill.as_ref(), value, name, now_ms)?) };
        }
        ("radius", DrawableContent::Rectangle(fields)) => {
            fields.radius = number_or_animated(Some(&fields.radius), value, name, 0, MAXIMUM_SIZE, now_ms)?;
        }
        ("border_width", DrawableContent::Rectangle(fields)) => {
            fields.border_width = number_or_animated(Some(&fields.border_width), value, name, 0, MAXIMUM_BORDER_WIDTH, now_ms)?;
        }
        ("border_color", DrawableContent::Rectangle(fields)) => {
            fields.border_color = colour_or_animated(Some(&fields.border_color), value, name, now_ms)?;
        }
        ("text", DrawableContent::Text(fields)) => match value {
            Value::String(text) => fields.text = text.to_str()?.to_owned(),
            Value::Integer(_) | Value::Number(_) => fields.text = value.to_string()?,
            other => return Err(mlua::Error::external(format!("text takes a string, got a {}", other.type_name()))),
        },
        ("font", DrawableContent::Text(fields)) => fields.font = font_spec(value.clone())?,
        ("color", DrawableContent::Text(fields)) => fields.color = colour_or_animated(Some(&fields.color), value, name, now_ms)?,
        ("max_width", DrawableContent::Text(fields)) => {
            fields.max_width = if absent(value) { None } else { Some(integer_within(value, name, 0, MAXIMUM_SIZE)?) };
        }
        ("wrap", DrawableContent::Text(fields)) => match value {
            Value::Boolean(wrap) => fields.wrap = *wrap,
            other => return Err(mlua::Error::external(format!("wrap takes a boolean, got a {}", other.type_name()))),
        },
        ("align", DrawableContent::Text(fields)) => fields.align = align_from_name(value)?,
        ("path", DrawableContent::Image(fields)) => {
            let path = image_path(value)?;
            fields.image = load_image(&path, images)?;
            fields.path = path;
        }
        ("fit", DrawableContent::Image(fields)) => fields.fit = fit_from_name(value)?,
        ("window", DrawableContent::Window(fields)) => fields.show_window(pictured_window(value)?),
        ("popups", DrawableContent::Window(fields)) => match value {
            Value::Boolean(popups) => fields.popups = *popups,
            other => return Err(mlua::Error::external(format!("popups takes a boolean, got a {}", other.type_name()))),
        },
        ("fit", DrawableContent::Window(fields)) => fields.fit = fit_from_name(value)?,
        _ => return Err(no_such_field(drawable, name)),
    }
    Ok(())
}

pub fn get_field(lua: &Lua, drawable: &Drawable, name: &str) -> mlua::Result<Value> {
    let animated = |property: &PlainOrAnimated<_>| LuaAnimated(property.animation()).into_lua(lua);
    let text = matches!(drawable.content, DrawableContent::Text(_));
    let anchor = match name {
        "left" => Some(&drawable.horizontal.start),
        "right" => Some(&drawable.horizontal.end),
        "width" => Some(&drawable.horizontal.length),
        "top" => Some(&drawable.vertical.start),
        "bottom" => Some(&drawable.vertical.end),
        "height" if !text => Some(&drawable.vertical.length),
        _ => None,
    };
    if let Some(anchor) = anchor {
        return anchor.as_ref().map_or(Ok(Value::Nil), |anchor| LuaAnimated(anchor.animation()).into_lua(lua));
    }
    match (name, &drawable.content) {
        ("kind", content) => content.kind().into_lua(lua),
        ("z", _) => drawable.z.into_lua(lua),
        ("visible", _) => drawable.visible.into_lua(lua),
        ("layer", _) => drawable.layer.map(layer_name).into_lua(lua),
        ("fill", DrawableContent::Rectangle(fields)) => fields.fill.as_ref().map_or(Ok(Value::Nil), |fill| LuaAnimated(fill.animation()).into_lua(lua)),
        ("radius", DrawableContent::Rectangle(fields)) => animated(&fields.radius),
        ("border_width", DrawableContent::Rectangle(fields)) => animated(&fields.border_width),
        ("border_color", DrawableContent::Rectangle(fields)) => LuaAnimated(fields.border_color.animation()).into_lua(lua),
        ("text", DrawableContent::Text(fields)) => fields.text.as_str().into_lua(lua),
        ("font", DrawableContent::Text(fields)) => font_into_lua(lua, &fields.font),
        ("color", DrawableContent::Text(fields)) => LuaAnimated(fields.color.animation()).into_lua(lua),
        ("max_width", DrawableContent::Text(fields)) => fields.max_width.into_lua(lua),
        ("wrap", DrawableContent::Text(fields)) => fields.wrap.into_lua(lua),
        ("align", DrawableContent::Text(fields)) => align_name(fields.align).into_lua(lua),
        ("path", DrawableContent::Image(fields)) => fields.path.as_str().into_lua(lua),
        ("fit", DrawableContent::Image(fields)) => fit_name(fields.fit).into_lua(lua),
        ("window", DrawableContent::Window(fields)) => fields.live_window().cloned().map(LuaWindow).into_lua(lua),
        ("popups", DrawableContent::Window(fields)) => fields.popups.into_lua(lua),
        ("fit", DrawableContent::Window(fields)) => fit_name(fields.fit).into_lua(lua),
        _ => Err(no_such_field(drawable, name)),
    }
}

pub fn drawable_from_table(mut drawable: Drawable, table: &Table, now_ms: f64, images: &mut ImageCache) -> mlua::Result<Drawable> {
    let known = field_names(&drawable.content);
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let Value::String(name) = &key else {
            return Err(mlua::Error::external(format!("a drawable's fields are named by strings, got a {}", key.type_name())));
        };
        let name = name.to_str()?.to_owned();
        if name == "kind" {
            return Err(mlua::Error::external("kind comes from Drawable.rect, Drawable.text, Drawable.image or Drawable.window, not from the table"));
        }
        if !known.contains(&name.as_str()) {
            return Err(no_such_field(&drawable, &name));
        }
        set_field(&mut drawable, &name, &value, now_ms, images)?;
    }
    drawable.check().map_err(mlua::Error::external)?;
    Ok(drawable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(lua: &Lua, source: &str) -> mlua::Result<Drawable> {
        let table: Table = lua.load(source).eval()?;
        drawable_from_table(Drawable::rectangle(), &table, 0.0, &mut ImageCache::default())
    }

    #[test]
    fn a_table_sets_each_field_it_names() {
        let lua = Lua::new();
        let drawable = rectangle(&lua, "{ left = -2.4, right = -2, top = 0, height = 24, radius = 6, fill = '#88c0d0', z = 1 }").unwrap();
        let offsets = drawable.horizontal.offsets_at(0.0);
        assert_eq!((offsets.start, offsets.end, offsets.length), (Some(-2), Some(-2), None));
        assert_eq!(drawable.z, 1);
        let DrawableContent::Rectangle(fields) = &drawable.content else { unreachable!() };
        assert_eq!(fields.style_at(0.0).radius, 6);
        assert!(fields.fill.is_some());
    }

    #[test]
    fn a_rect_refuses_text_fields_and_names_its_own() {
        let lua = Lua::new();
        let error = rectangle(&lua, "{ text = 'hi' }").unwrap_err().to_string();
        assert!(error.contains("a rect Drawable has no field \"text\"") && error.contains("border_color"), "{error}");
        let error = rectangle(&lua, "{ kind = 'rect' }").unwrap_err().to_string();
        assert!(error.contains("kind comes from Drawable.rect"), "{error}");
    }

    #[test]
    fn a_text_has_no_height() {
        let lua = Lua::new();
        let table: Table = lua.load("{ height = 3 }").eval().unwrap();
        let error = drawable_from_table(Drawable::text(), &table, 0.0, &mut ImageCache::default()).unwrap_err().to_string();
        assert!(error.contains("a text Drawable has no field \"height\""), "{error}");
    }

    #[test]
    fn values_outside_the_limits_are_refused() {
        let lua = Lua::new();
        assert!(rectangle(&lua, "{ width = -1 }").is_err());
        assert!(rectangle(&lua, &format!("{{ width = {} }}", MAXIMUM_SIZE + 1)).is_err());
        assert!(rectangle(&lua, &format!("{{ left = {} }}", MAXIMUM_OFFSET + 1)).is_err());
        assert!(rectangle(&lua, "{ left = 0, right = 0, width = 3 }").unwrap_err().to_string().contains("cannot all be set"));
        assert!(rectangle(&lua, "{ fill = 'red' }").is_err());
    }

    #[test]
    fn nil_or_false_clears_an_anchor_and_the_fill() {
        let lua = Lua::new();
        let mut drawable = rectangle(&lua, "{ left = 3, width = 5, fill = '#ffffff' }").unwrap();
        set_field(&mut drawable, "width", &Value::Nil, 0.0, &mut ImageCache::default()).unwrap();
        set_field(&mut drawable, "fill", &Value::Boolean(false), 0.0, &mut ImageCache::default()).unwrap();
        assert!(drawable.horizontal.length.is_none());
        let DrawableContent::Rectangle(fields) = &drawable.content else { unreachable!() };
        assert!(fields.fill.is_none());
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
        let drawable = drawable_from_table(Drawable::image(path_text.clone(), image), &table, 0.0, &mut images).unwrap();
        assert_eq!(get_field(&lua, &drawable, "fit").unwrap().to_string().unwrap(), "cover");
        assert_eq!(get_field(&lua, &drawable, "path").unwrap().to_string().unwrap(), path_text);
        let DrawableContent::Image(fields) = &drawable.content else { unreachable!() };
        assert_eq!((fields.image.width, fields.image.height), (2, 3));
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
        let mut drawable = Drawable::image(path.to_string_lossy().into_owned(), image);
        let fit = Value::String(lua.create_string("fill").unwrap());
        assert!(set_field(&mut drawable, "fit", &fit, 0.0, &mut images).unwrap_err().to_string().contains("\"stretch\", \"contain\" or \"cover\""));
        let error = set_field(&mut drawable, "fill", &fit, 0.0, &mut images).unwrap_err().to_string();
        assert!(error.contains("an image Drawable has no field \"fill\"") && error.contains("path, fit"), "{error}");
    }

    #[test]
    fn a_window_picture_takes_a_window_or_nil_and_names_its_fields() {
        let lua = Lua::new();
        assert!(pictured_window(&Value::Nil).unwrap().is_none());
        let error = pictured_window(&Value::Integer(3)).unwrap_err().to_string();
        assert!(error.contains("window takes a Window or nil, got a integer"), "{error}");
        let mut drawable = Drawable::window_picture(None);
        let fit = Value::String(lua.create_string("contain").unwrap());
        set_field(&mut drawable, "fit", &fit, 0.0, &mut ImageCache::default()).unwrap();
        set_field(&mut drawable, "popups", &Value::Boolean(true), 0.0, &mut ImageCache::default()).unwrap();
        assert_eq!(get_field(&lua, &drawable, "fit").unwrap().to_string().unwrap(), "contain");
        assert_eq!(get_field(&lua, &drawable, "popups").unwrap(), Value::Boolean(true));
        assert!(get_field(&lua, &drawable, "window").unwrap().is_nil());
        let error = set_field(&mut drawable, "path", &fit, 0.0, &mut ImageCache::default()).unwrap_err().to_string();
        assert!(error.contains("a window Drawable has no field \"path\"") && error.contains("window, popups, fit"), "{error}");
    }

    #[test]
    fn the_font_reads_back_as_a_table() {
        let lua = Lua::new();
        let table: Table = lua.load("{ font = { size = 13 }, text = 'x' }").eval().unwrap();
        let drawable = drawable_from_table(Drawable::text(), &table, 0.0, &mut ImageCache::default()).unwrap();
        let Value::Table(font) = get_field(&lua, &drawable, "font").unwrap() else { panic!("font is not a table") };
        assert_eq!(font.get::<f32>("size").unwrap(), 13.0);
        assert_eq!(font.get::<String>("family").unwrap(), "sans-serif");
    }
}
