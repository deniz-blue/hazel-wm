use std::sync::atomic::{AtomicU64, Ordering};

use smithay::{
    backend::{
        input::{Device, DeviceCapability},
        winit::WinitVirtualDevice,
    },
    input::keyboard::xkb,
    reexports::input as libinput,
};

pub const DEFAULT_SEAT_NAME: &str = "seat0";

pub const CAPABILITY_NAMES: [&str; 8] = ["keyboard", "pointer", "touchpad", "touch", "tablet_tool", "tablet_pad", "gesture", "switch"];

pub trait LibinputHandle {
    fn libinput_device(&self) -> Option<libinput::Device>;
}

impl LibinputHandle for libinput::Device {
    fn libinput_device(&self) -> Option<libinput::Device> {
        Some(self.clone())
    }
}

impl LibinputHandle for WinitVirtualDevice {
    fn libinput_device(&self) -> Option<libinput::Device> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRepeat {
    pub rate: i32,
    pub delay: i32,
}

impl Default for KeyRepeat {
    fn default() -> Self {
        Self { rate: 25, delay: 200 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputCapabilities(Vec<&'static str>);

impl InputCapabilities {
    fn of(device: &impl Device, libinput: Option<&libinput::Device>) -> Self {
        let smithay_capabilities = [
            ("keyboard", DeviceCapability::Keyboard),
            ("pointer", DeviceCapability::Pointer),
            ("touch", DeviceCapability::Touch),
            ("tablet_tool", DeviceCapability::TabletTool),
            ("tablet_pad", DeviceCapability::TabletPad),
            ("gesture", DeviceCapability::Gesture),
            ("switch", DeviceCapability::Switch),
        ];
        let mut names: Vec<&'static str> =
            smithay_capabilities.into_iter().filter(|(_, capability)| device.has_capability(*capability)).map(|(name, _)| name).collect();
        if names.contains(&"pointer") && libinput.is_some_and(|device| device.config_tap_finger_count() > 0) {
            names.push("touchpad");
        }
        Self::from_names(&names)
    }

    pub fn from_names(names: &[&'static str]) -> Self {
        Self(CAPABILITY_NAMES.into_iter().filter(|name| names.contains(name)).collect())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains(&name)
    }

    pub fn list(&self) -> Vec<&'static str> {
        self.0.clone()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardSettings {
    pub layout: String,
    pub repeat: KeyRepeat,
}

impl Default for KeyboardSettings {
    fn default() -> Self {
        Self {
            layout: std::env::var("XKB_DEFAULT_LAYOUT").ok().filter(|layout| !layout.is_empty()).unwrap_or_else(|| "us".to_owned()),
            repeat: KeyRepeat::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSettings {
    pub seat: String,
    pub keyboard: Option<KeyboardSettings>,
    pub tap_to_click: Option<bool>,
    pub natural_scroll: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct SettingsChanges {
    pub seat: bool,
    pub keyboard: bool,
    pub tap_to_click: bool,
    pub natural_scroll: bool,
}

impl SettingsChanges {
    pub fn between(applied: Option<&DeviceSettings>, wanted: &DeviceSettings) -> Self {
        let Some(applied) = applied else {
            return Self { seat: true, keyboard: true, tap_to_click: true, natural_scroll: true };
        };
        Self {
            seat: applied.seat != wanted.seat,
            keyboard: applied.keyboard != wanted.keyboard,
            tap_to_click: applied.tap_to_click != wanted.tap_to_click,
            natural_scroll: applied.natural_scroll != wanted.natural_scroll,
        }
    }

    pub const fn any(self) -> bool {
        self.seat || self.keyboard || self.tap_to_click || self.natural_scroll
    }
}

pub struct InputDevice {
    pub id: u64,
    pub backend_id: String,
    pub name: String,
    pub capabilities: InputCapabilities,
    pub libinput: Option<libinput::Device>,
    pub created_by: Option<String>,
    pub starting_seat: String,
    pub applied: Option<DeviceSettings>,
    pub staged: Option<DeviceSettings>,
}

impl InputDevice {
    pub fn new(device: &(impl Device + LibinputHandle)) -> Self {
        let libinput = device.libinput_device();
        let capabilities = InputCapabilities::of(device, libinput.as_ref());
        Self { libinput, ..Self::without_libinput(device.id(), device.name(), capabilities) }
    }

    pub fn of_program(backend_id: String, created_by: &str, capability: &'static str, seat: &str) -> Self {
        let name = format!("{created_by} virtual {capability}");
        Self {
            created_by: Some(created_by.to_owned()),
            starting_seat: seat.to_owned(),
            ..Self::without_libinput(backend_id, name, InputCapabilities::from_names(&[capability]))
        }
    }

    fn without_libinput(backend_id: String, name: String, capabilities: InputCapabilities) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            backend_id,
            name,
            capabilities,
            libinput: None,
            created_by: None,
            starting_seat: DEFAULT_SEAT_NAME.to_owned(),
            applied: None,
            staged: None,
        }
    }

    pub fn brings_own_keymap(&self) -> bool {
        self.created_by.is_some() && self.capabilities.has("keyboard")
    }

    pub fn default_settings(&self) -> DeviceSettings {
        let libinput = self.libinput.as_ref();
        DeviceSettings {
            seat: self.starting_seat.clone(),
            keyboard: self.capabilities.has("keyboard").then(KeyboardSettings::default),
            tap_to_click: libinput.filter(|device| device.config_tap_finger_count() > 0).map(libinput::Device::config_tap_default_enabled),
            natural_scroll: libinput
                .filter(|device| device.config_scroll_has_natural_scroll())
                .map(libinput::Device::config_scroll_default_natural_scroll_enabled),
        }
    }

    pub fn settings(&self) -> DeviceSettings {
        self.staged.clone().or_else(|| self.applied.clone()).unwrap_or_else(|| self.default_settings())
    }

    pub fn applied_seat(&self) -> Option<&str> {
        self.applied.as_ref().map(|settings| settings.seat.as_str())
    }
}

pub fn check_keyboard_layout(layout: &str) -> Result<(), String> {
    if layout.contains('\0') {
        return Err("a keyboard layout name cannot contain a NUL byte".to_owned());
    }
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    xkb::Keymap::new_from_names(&context, "", "", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .map(|_| ())
        .ok_or_else(|| format!("xkb can't load the keyboard layout {layout:?}"))
}

pub fn check_key_repeat(name: &str, value: i32) -> Result<i32, String> {
    if value < 0 {
        return Err(format!("{name} must not be negative, got {value}"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard_on(seat: &str) -> DeviceSettings {
        DeviceSettings {
            seat: seat.to_owned(),
            keyboard: Some(KeyboardSettings { layout: "us".to_owned(), repeat: KeyRepeat::default() }),
            tap_to_click: None,
            natural_scroll: None,
        }
    }

    #[test]
    fn a_reload_that_wants_the_same_result_changes_nothing() {
        let applied = keyboard_on("seat0");
        assert!(!SettingsChanges::between(Some(&applied), &keyboard_on("seat0")).any());
    }

    #[test]
    fn a_device_never_applied_gets_everything() {
        let changes = SettingsChanges::between(None, &keyboard_on("seat0"));
        assert_eq!(changes, SettingsChanges { seat: true, keyboard: true, tap_to_click: true, natural_scroll: true });
    }

    #[test]
    fn a_deleted_line_goes_back_to_the_default() {
        let mut applied = keyboard_on("seat0");
        applied.keyboard.as_mut().unwrap().layout = "tr".to_owned();
        applied.natural_scroll = Some(true);
        let mut defaults = keyboard_on("seat0");
        defaults.natural_scroll = Some(false);
        let changes = SettingsChanges::between(Some(&applied), &defaults);
        assert_eq!(changes, SettingsChanges { seat: false, keyboard: true, tap_to_click: false, natural_scroll: true });
    }

    #[test]
    fn a_seat_move_and_back_are_each_one_seat_change() {
        let on_default = keyboard_on("seat0");
        let moved = keyboard_on("gaming");
        assert_eq!(SettingsChanges::between(Some(&on_default), &moved), SettingsChanges { seat: true, ..SettingsChanges::default() });
        assert_eq!(SettingsChanges::between(Some(&moved), &on_default), SettingsChanges { seat: true, ..SettingsChanges::default() });
    }

    #[test]
    fn capabilities_keep_one_order_and_refuse_unknown_names() {
        let capabilities = InputCapabilities::from_names(&["touchpad", "pointer", "keyboard"]);
        assert_eq!(capabilities.list(), ["keyboard", "pointer", "touchpad"]);
        assert!(capabilities.has("touchpad"));
        assert!(!capabilities.has("mouse"));
    }

    #[test]
    fn a_layout_xkb_knows_passes_and_others_do_not() {
        assert!(check_keyboard_layout("us").is_ok());
        assert!(check_keyboard_layout("us,tr").is_ok());
        assert!(check_keyboard_layout("no-such-layout").is_err());
        assert!(check_keyboard_layout("u\0s").is_err());
    }
}
