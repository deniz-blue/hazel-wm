use mlua::{Lua, Table};
use smithay::output::{Output, Subpixel};

use crate::{
    core::output::edid::{HdrSupport, MonitorEdid, RefreshRange, UNSTATED_ON_THE_WIRE},
    lua::api::geometry::LuaSize,
};

pub fn properties_table(lua: &Lua, output: &Output) -> mlua::Result<Table> {
    let physical = output.physical_properties();
    let edid = MonitorEdid::remembered_on(output);
    let table = lua.create_table()?;
    table.set("make", stated(physical.make))?;
    table.set("model", stated(physical.model))?;
    table.set("serial_number", stated(physical.serial_number))?;
    table.set("manufacture_year", edid.manufacture_year)?;
    table.set("size", (physical.size.w > 0 && physical.size.h > 0).then(|| LuaSize::of(physical.size)))?;
    table.set("subpixel", (physical.subpixel != Subpixel::Unknown).then(|| format!("{:?}", physical.subpixel)))?;
    table.set("refresh_range", edid.refresh_range.map(|range| refresh_range_table(lua, range)).transpose()?)?;
    table.set("hdr", edid.hdr.map(|hdr| hdr_table(lua, hdr)).transpose()?)?;
    Ok(table)
}

fn stated(text: String) -> Option<String> {
    (!text.is_empty() && text != UNSTATED_ON_THE_WIRE).then_some(text)
}

fn refresh_range_table(lua: &Lua, range: RefreshRange) -> mlua::Result<Table> {
    lua.create_table_from([("min", range.lowest_millihertz), ("max", range.highest_millihertz)])
}

fn hdr_table(lua: &Lua, hdr: HdrSupport) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.set("pq", hdr.pq)?;
    table.set("hlg", hdr.hlg)?;
    table.set("max_luminance", hdr.max_luminance)?;
    table.set("max_frame_average_luminance", hdr.max_frame_average_luminance)?;
    table.set("min_luminance", hdr.min_luminance)?;
    Ok(table)
}
