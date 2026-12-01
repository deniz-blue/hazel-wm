use std::path::PathBuf;

use mlua::{Lua, Table, Value};

use crate::{
    core::drawing::{
        drawable_text::{MAXIMUM_FONT_SIZE, TextAlignX, TextAlignY},
        fonts::{FontSource, FontSpec},
    },
    lua::typedefs::{TableShape, signature::signature_name},
};

pub const TEXT_ALIGNS_X: [(&str, TextAlignX); 3] = [("left", TextAlignX::Left), ("center", TextAlignX::Center), ("right", TextAlignX::Right)];
pub const TEXT_ALIGNS_Y: [(&str, TextAlignY); 3] = [("top", TextAlignY::Top), ("center", TextAlignY::Center), ("bottom", TextAlignY::Bottom)];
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

pub(super) fn only_known_keys(table: &Table, known: &[&str], what: &str) -> mlua::Result<()> {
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

pub(super) fn font_into_lua(lua: &Lua, font: &FontSpec) -> mlua::Result<Value> {
    let table = lua.create_table()?;
    match &font.source {
        FontSource::Family(family) => table.set("family", family.as_str())?,
        FontSource::File(file) => table.set("file", file.to_string_lossy().into_owned())?,
    }
    table.set("size", font.size)?;
    table.set("weight", font.weight)?;
    Ok(Value::Table(table))
}
