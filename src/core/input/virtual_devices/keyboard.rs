use std::{
    fs::File,
    io,
    os::{fd::OwnedFd, unix::fs::FileExt},
    sync::atomic::{AtomicU64, Ordering},
};

use smithay::{
    backend::input::{KeyState, Keycode},
    input::keyboard::{KeymapFile, Keysym, ModifiersState, xkb},
    reexports::wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
};

const LARGEST_KEYMAP_BYTES: u32 = 4 * 1024 * 1024;

pub struct VirtualKeyboard {
    pub manager: ZwpVirtualKeyboardManagerV1,
    pub keymap: Option<VirtualKeymap>,
}

#[derive(Clone, Copy, Debug)]
pub struct ModifierMasks {
    pub depressed: u32,
    pub latched: u32,
    pub locked: u32,
    pub group: u32,
}

pub struct DecodedKey {
    pub keysym: Keysym,
    pub keysyms: Vec<Keysym>,
    pub raw_keysym: Keysym,
}

pub struct VirtualKeymap {
    pub file: KeymapFile,
    pub version: u64,
    keymap: xkb::Keymap,
    state: xkb::State,
    held: Vec<Keycode>,
}

pub fn read_keymap_text(fd: OwnedFd, size: u32) -> io::Result<String> {
    if size > LARGEST_KEYMAP_BYTES {
        return Err(io::Error::other(format!("a keymap of {size} bytes is too large")));
    }
    let mut bytes = vec![0; size as usize];
    File::from(fd).read_exact_at(&mut bytes, 0)?;
    if let Some(end) = bytes.iter().position(|&byte| byte == 0) {
        bytes.truncate(end);
    }
    String::from_utf8(bytes).map_err(io::Error::other)
}

impl VirtualKeymap {
    pub fn compile(text: String) -> Option<Self> {
        static LAST_VERSION: AtomicU64 = AtomicU64::new(0);
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_string(&context, text, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
        Some(Self {
            file: KeymapFile::new(&keymap),
            version: LAST_VERSION.fetch_add(1, Ordering::Relaxed) + 1,
            state: xkb::State::new(&keymap),
            keymap,
            held: vec![],
        })
    }

    pub fn keep_holding_keys_of(&mut self, previous: Self) {
        for &keycode in &previous.held {
            self.state.update_key(keycode, xkb::KeyDirection::Down);
        }
        self.held = previous.held;
    }

    pub fn change_key(&mut self, keycode: Keycode, change: KeyState) -> bool {
        let held_at = self.held.iter().position(|&held| held == keycode);
        match (change, held_at) {
            (KeyState::Pressed, None) => {
                self.held.push(keycode);
                self.state.update_key(keycode, xkb::KeyDirection::Down);
            }
            (KeyState::Released, Some(index)) => {
                self.held.remove(index);
                self.state.update_key(keycode, xkb::KeyDirection::Up);
            }
            _ => return false,
        }
        true
    }

    pub fn release_last_held_key(&mut self) -> Option<Keycode> {
        let keycode = *self.held.last()?;
        self.change_key(keycode, KeyState::Released);
        Some(keycode)
    }

    pub fn set_modifiers(&mut self, masks: ModifierMasks) {
        self.state.update_mask(masks.depressed, masks.latched, masks.locked, 0, 0, masks.group);
    }

    pub fn modifiers(&self) -> ModifiersState {
        let mut modifiers = ModifiersState::default();
        modifiers.update_with(&self.state);
        modifiers
    }

    pub fn decode(&self, keycode: Keycode) -> DecodedKey {
        let keysym = self.state.key_get_one_sym(keycode);
        DecodedKey { keysym, keysyms: self.state.key_get_syms(keycode).to_vec(), raw_keysym: self.raw_latin_or_current_keysym(keycode).unwrap_or(keysym) }
    }

    pub fn held_keys_without_modifiers(&self) -> impl Iterator<Item = (Keycode, &[Keysym])> {
        self.held.iter().map(|&keycode| (keycode, self.unmodified_keysyms(keycode, self.state.key_get_layout(keycode))))
    }

    fn unmodified_keysyms(&self, keycode: Keycode, layout: xkb::LayoutIndex) -> &[Keysym] {
        self.keymap.key_get_syms_by_level(keycode, layout, 0)
    }

    fn raw_latin_or_current_keysym(&self, keycode: Keycode) -> Option<Keysym> {
        let current = self.state.key_get_layout(keycode);
        let base = *self.unmodified_keysyms(keycode, current).first()?;
        if base.key_char().is_none_or(|character| character.is_ascii()) {
            return Some(base);
        }
        let latin = (0..self.keymap.num_layouts()).filter(|&layout| layout != current).find_map(|layout| {
            let keysym = *self.unmodified_keysyms(keycode, layout).first()?;
            keysym.key_char().is_some_and(|character| character.is_ascii() && !character.is_ascii_control()).then_some(keysym)
        });
        latin.or(Some(base))
    }
}
