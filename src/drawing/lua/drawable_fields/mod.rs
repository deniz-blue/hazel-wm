mod field_values;
mod pictures;
mod placement;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use field_values::colour_or_animated;
use field_values::{absent, boolean, insets_or_animated, is_animated, named_field_value, number_or_animated, point_or_animated};
use mlua::{IntoLua, Lua, Table, Value};
pub use pictures::{IMAGE_FITS, image_path, load_image, pictured_window};
pub use placement::DRAWABLE_LAYERS;
use placement::{anchor, anchor_slot, anchor_value, set_placement_field};
use text::font_into_lua;
pub use text::{FONT, font_spec};

use crate::{
    animation::lua::{LuaAnimated, spring_from_options},
    drawing::{
        container::Flow,
        drawable::{Drawable, MAXIMUM_BORDER_WIDTH},
        image_cache::ImageCache,
        placement::MAXIMUM_SIZE,
        plain_or_animated::{Animatable, PlainOrAnimated},
    },
    geometry::{LuaPoint, LuaRect, LuaSize, insets::LuaInsets},
    lua::named_values::name_of,
    window::lua::Window as LuaWindow,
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
pub const TEXT_FIELDS: [DrawableField; 5] =
    [field("text", "string"), field("font", "Font"), field("color", "AnimatedOr<Color|string>"), field("wrap", "boolean"), field("align", "AnimatedOr<Point>")];
pub const IMAGE_FIELDS: [DrawableField; 4] =
    [field("path", "string"), field("fit", "ImageFit"), field("align", "AnimatedOr<Point>"), field("current_color", "AnimatedOr<Color|string>")];
pub const WINDOW_FIELDS: [DrawableField; 4] =
    [field("window", "Window?"), field("popups", "boolean"), field("fit", "ImageFit"), field("align", "AnimatedOr<Point>")];
pub const CONTAINER_FIELDS: [DrawableField; 6] = [
    field("drawables", "DrawableList"),
    field("flow", "DrawableFlow?"),
    field("gap", "AnimatedOr<number>"),
    field("padding", "AnimatedOr<Insets>"),
    field("clip", "boolean"),
    field("child_spring", "SpringOptions?"),
];
pub const FLOWS: [(&str, Flow); 2] = [("row", Flow::Row), ("column", Flow::Column)];

const fn own_fields(drawable: &Drawable) -> &'static [DrawableField] {
    match drawable {
        Drawable::Rect(_) => &RECT_FIELDS,
        Drawable::Text(_) => &TEXT_FIELDS,
        Drawable::Image(_) => &IMAGE_FIELDS,
        Drawable::Window(_) => &WINDOW_FIELDS,
        Drawable::Container(_) => &CONTAINER_FIELDS,
    }
}

fn field_names(drawable: &Drawable) -> Vec<&'static str> {
    PLACEMENT_FIELDS.iter().chain(own_fields(drawable)).map(|field| field.name).collect()
}

fn no_such_field(drawable: &Drawable, name: &str) -> mlua::Error {
    mlua::Error::external(format!("{} has no field {name:?}; it has kind, {}", drawable.type_name(), field_names(drawable).join(", ")))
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
        ("align", Drawable::Text(text)) => text.align = point_or_animated(Some(&text.align), value, name, now_ms)?,
        ("align", Drawable::Image(image)) => image.align = point_or_animated(Some(&image.align), value, name, now_ms)?,
        ("current_color", Drawable::Image(image)) => image.current_color = colour_or_animated(Some(&image.current_color), value, name, now_ms)?,
        ("align", Drawable::Window(picture)) => picture.align = point_or_animated(Some(&picture.align), value, name, now_ms)?,
        ("drawables", Drawable::Container(_)) => {}
        ("flow", Drawable::Container(container)) => {
            container.flow = if matches!(value, Value::Nil) { None } else { Some(named_field_value(&FLOWS, "flow", value)?) };
        }
        ("gap", Drawable::Container(container)) => container.gap = number_or_animated(Some(&container.gap), value, name, 0, MAXIMUM_SIZE, now_ms)?,
        ("padding", Drawable::Container(container)) => container.padding = insets_or_animated(Some(&container.padding), value, name, now_ms)?,
        ("clip", Drawable::Container(container)) => container.clip = boolean(value, name)?,
        ("child_spring", Drawable::Container(container)) => {
            container.child_spring = match value {
                Value::Nil => None,
                Value::Table(options) => Some(spring_from_options(Some(options.clone()))?),
                other => return Err(mlua::Error::external(format!("child_spring takes spring options or nil, got a {}", other.type_name()))),
            };
        }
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
    fn animated<T: Animatable>(lua: &Lua, property: &PlainOrAnimated<T>) -> mlua::Result<Value> {
        LuaAnimated(property.animation()).into_lua(lua)
    }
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
        ("radius", Drawable::Rect(rect)) => animated(lua, &rect.radius),
        ("border_width", Drawable::Rect(rect)) => animated(lua, &rect.border_width),
        ("border_color", Drawable::Rect(rect)) => LuaAnimated(rect.border_color.animation()).into_lua(lua),
        ("text", Drawable::Text(text)) => text.text.as_str().into_lua(lua),
        ("font", Drawable::Text(text)) => font_into_lua(lua, &text.font),
        ("color", Drawable::Text(text)) => LuaAnimated(text.color.animation()).into_lua(lua),
        ("wrap", Drawable::Text(text)) => text.wrap.into_lua(lua),
        ("align", Drawable::Text(text)) => animated(lua, &text.align),
        ("align", Drawable::Image(image)) => animated(lua, &image.align),
        ("current_color", Drawable::Image(image)) => LuaAnimated(image.current_color.animation()).into_lua(lua),
        ("align", Drawable::Window(picture)) => animated(lua, &picture.align),
        ("flow", Drawable::Container(container)) => container.flow.and_then(|flow| name_of(&FLOWS, flow)).into_lua(lua),
        ("gap", Drawable::Container(container)) => animated(lua, &container.gap),
        ("padding", Drawable::Container(container)) => animated(lua, &container.padding),
        ("clip", Drawable::Container(container)) => container.clip.into_lua(lua),
        ("child_spring", Drawable::Container(container)) => match container.child_spring {
            None => Ok(Value::Nil),
            Some(spring) => {
                let options = lua.create_table()?;
                options.set("stiffness", spring.stiffness)?;
                options.set("damping_ratio", spring.damping_ratio)?;
                Ok(Value::Table(options))
            }
        },
        ("path", Drawable::Image(image)) => image.path.as_str().into_lua(lua),
        ("fit", Drawable::Image(image)) => name_of(&IMAGE_FITS, image.fit).into_lua(lua),
        ("window", Drawable::Window(picture)) => picture.live_window().map(|window| LuaWindow::new(&window)).into_lua(lua),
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
    let mut spread: Vec<(&'static str, &'static str, f64)> = vec![];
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
            return Err(mlua::Error::external(
                "kind comes from DrawableRect, DrawableText, DrawableImage, DrawableWindow or DrawableContainer, not from the table",
            ));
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
