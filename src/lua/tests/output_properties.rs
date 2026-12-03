use std::fs;

use smithay::output::{Mode, Output, Subpixel};

use crate::core::{headless_session::HeadlessHazel, output::edid::MonitorEdid};

const LAPTOP_PANEL: &[u8] = include_bytes!("../../core/output/edid_samples/cmn-n160jca.edid");
const HDR_MONITOR: &[u8] = include_bytes!("../../core/output/edid_samples/samsung-odyssey-g60sd.edid");

fn plug_in(server: &mut HeadlessHazel, name: &str, blob: &[u8]) {
    let edid = MonitorEdid::parse(blob).unwrap();
    let output = Output::new(name.to_owned(), edid.physical_properties((600, 340).into(), Subpixel::Unknown));
    edid.remember_on(&output);
    let mode = Mode { size: (1280, 720).into(), refresh: 60_000 };
    output.change_current_state(Some(mode), None, None, None);
    server.execute(|hazel| hazel.add_output(&output));
}

#[test]
fn output_properties_give_what_a_monitor_states_and_nil_for_the_rest() {
    let mut server = HeadlessHazel::start();
    let dir = std::env::temp_dir().join(format!("hazel-output-properties-test-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("config dir");
    fs::write(dir.join("main.lua"), "").expect("main.lua");
    server.execute(|hazel| hazel.load_lua_from(Ok(dir.clone())));
    server.turn();
    fs::remove_dir_all(dir).expect("remove config dir");
    plug_in(&mut server, "eDP-1", LAPTOP_PANEL);
    plug_in(&mut server, "DP-1", HDR_MONITOR);
    server.add_output("preview", 640, 480);

    let lua = server.hazel.lua.lua.clone();
    let checks = r#"
        local panel = wm.outputs:name("eDP-1").properties
        assert(panel.make == "Chimei Innolux Corporation" and panel.model == "0x1614", panel.make)
        assert(panel.serial_number == nil and panel.hdr == nil and panel.subpixel == nil)
        assert(panel.manufacture_year == 2021)
        assert(panel.refresh_range.min == 40000 and panel.refresh_range.max == 60000)
        assert(panel.size.width == 600 and panel.size.height == 340)

        local monitor = wm.outputs:name("DP-1").properties
        assert(monitor.serial_number == "HNAX300071", monitor.serial_number)
        assert(monitor.hdr.pq and not monitor.hdr.hlg)
        assert(math.floor(monitor.hdr.max_luminance + 0.5) == 400 and monitor.hdr.min_luminance == nil)

        local virtual = wm.outputs:name("preview").properties
        assert(virtual.make == "Hazel" and virtual.model == "Virtual")
        for _, field in ipairs({ "serial_number", "manufacture_year", "size", "subpixel", "refresh_range", "hdr" }) do
            assert(virtual[field] == nil, field)
        end
    "#;
    server.execute(|_| lua.load(checks).exec()).unwrap_or_else(|error| panic!("{error}"));
}
