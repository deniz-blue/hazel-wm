use smithay::input::keyboard::xkb;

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

    #[test]
    fn a_layout_xkb_knows_passes_and_others_do_not() {
        assert!(check_keyboard_layout("us").is_ok());
        assert!(check_keyboard_layout("us,tr").is_ok());
        assert!(check_keyboard_layout("no-such-layout").is_err());
        assert!(check_keyboard_layout("u\0s").is_err());
    }
}
