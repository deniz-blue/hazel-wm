use std::fs;

use smithay::reexports::wayland_server::{Client, DisplayHandle};

pub fn program_name_of(client: &Client, display: &DisplayHandle) -> String {
    let name = client.get_credentials(display).ok().and_then(|credentials| fs::read_to_string(format!("/proc/{}/comm", credentials.pid)).ok());
    name.map(|name| name.trim_end_matches('\n').to_owned()).filter(|name| !name.is_empty()).unwrap_or_else(|| "unknown".to_owned())
}
