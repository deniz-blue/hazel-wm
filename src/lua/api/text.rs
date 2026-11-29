use mlua::{Lua, Table, Value};

use crate::{
    core::{GlobalHazel, drawing::text::TextWidthLimit},
    lua::{
        api::{drawable_fields::font_spec, option_tables::single_boolean_option},
        typedefs::{TableShape, typed_registration::GlobalTable},
    },
};

pub const TEXT_METRICS: TableShape = TableShape {
    name: "TextMetrics",
    description: None,
    fields: &[
        "width: number",
        "height: number",
        "baseline: number # distance from the top to the baseline",
        "text: string # what would be drawn: line breaks turned into spaces, and cut with an ellipsis to max_width",
    ],
};

fn measure(lua: &Lua, (text, font, max_width, options): (mlua::String, Value, Option<f32>, Option<Table>)) -> mlua::Result<Table> {
    if font.is_nil() {
        return Err(mlua::Error::external("Text.measure needs a Font table as its second argument; {} takes the defaults"));
    }
    let font = font_spec(font)?;
    let text = text.to_string_lossy();
    let limit = match (max_width, single_boolean_option(options, "Text.measure", "wrap")?) {
        (None, _) => TextWidthLimit::None,
        (Some(width), true) => TextWidthLimit::WrapLines(width),
        (Some(width), false) => TextWidthLimit::CutWithEllipsis(width),
    };
    let metrics = GlobalHazel::try_with(|hazel| {
        hazel.compositor.drawing.text.borrow_mut().measure(&text, &font, limit).map_err(mlua::Error::external)
    })?;
    let table = lua.create_table()?;
    table.set("width", metrics.width)?;
    table.set("height", metrics.height)?;
    table.set("baseline", metrics.baseline)?;
    table.set("text", metrics.shown)?;
    Ok(table)
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    let text = GlobalTable::new(lua, "Text")?;
    text.add_function(
        "measure(text: string, font: Font, max_width: number?, options: { wrap: boolean? }?): TextMetrics # Lays `text` out the way a text drawable would, at scale 1, without drawing it.",
        measure,
    )?;
    text.install()
}
