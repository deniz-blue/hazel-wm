use mlua::{Lua, Table, Value};

use crate::{
    core::{GlobalHazel, drawing::text::TextWidthLimit},
    lua::api::{drawable_fields::font_spec, utils::boolean_option},
};

fn measure(lua: &Lua, (text, font, max_width, options): (mlua::String, Value, Option<f32>, Option<Table>)) -> mlua::Result<Table> {
    if font.is_nil() {
        return Err(mlua::Error::external("Text.measure needs a Font table as its second argument; {} takes the defaults"));
    }
    let font = font_spec(font)?;
    let text = text.to_string_lossy();
    let limit = match (max_width, boolean_option(options, "Text.measure", "wrap")?) {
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
    let text = lua.create_table()?;
    text.set("measure", lua.create_function(measure)?)?;
    lua.globals().set("Text", text)
}

pub const TEXT_TYPEDEFS: &[&str] = &[
    "Text = {}",
    "",
    "--- Lays `text` out the way a text drawable would, at scale 1, without drawing it.",
    "---@param text string",
    "---@param font Font",
    "---@param max_width number?",
    "---@param options { wrap: boolean? }?",
    "---@return TextMetrics",
    "function Text.measure(text, font, max_width, options) end",
    "",
];
