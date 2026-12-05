use smithay::{
    input::keyboard::{KeyboardHandle, KeymapFile, ModifiersState},
    reexports::wayland_server::{Resource, protocol::wl_keyboard::WlKeyboard},
    utils::SERIAL_COUNTER,
    wayland::input_method::InputMethodSeat,
};
use tracing::warn;

use crate::{compositor::Hazel, input::virtual_devices::keyboard::VirtualKeymap};

pub struct KeymapLoan {
    wl_keyboard: WlKeyboard,
    seat_keyboard: KeyboardHandle<Hazel>,
    lender: u64,
    version: u64,
}

#[derive(Default)]
pub struct KeymapLoans(Vec<KeymapLoan>);

pub fn send_keymap(file: &KeymapFile, wl_keyboard: &WlKeyboard) {
    if let Err(e) = file.send(wl_keyboard) {
        warn!("Could not send a keymap to an app: {e}");
    }
}

pub fn send_modifiers(modifiers: ModifiersState, wl_keyboard: &WlKeyboard) {
    let masks = modifiers.serialized;
    wl_keyboard.modifiers(SERIAL_COUNTER.next_serial().into(), masks.depressed, masks.latched, masks.locked, masks.layout_effective);
}

pub fn for_each_focused_wl_keyboard(seat_keyboard: &KeyboardHandle<Hazel>, mut f: impl FnMut(&WlKeyboard)) {
    let Some(client) = seat_keyboard.current_focus().and_then(|surface| surface.client()) else { return };
    for wl_keyboard in seat_keyboard.client_keyboards(&client) {
        f(&wl_keyboard);
    }
}

impl KeymapLoans {
    pub fn lend(&mut self, wl_keyboard: &WlKeyboard, seat_keyboard: &KeyboardHandle<Hazel>, lender: u64, keymap: &VirtualKeymap) {
        self.0.retain(|loan| loan.wl_keyboard.is_alive());
        match self.0.iter_mut().find(|loan| loan.wl_keyboard == *wl_keyboard) {
            Some(loan) if loan.version == keymap.version => return,
            Some(loan) => (loan.lender, loan.version) = (lender, keymap.version),
            None => self.0.push(KeymapLoan { wl_keyboard: wl_keyboard.clone(), seat_keyboard: seat_keyboard.clone(), lender, version: keymap.version }),
        }
        send_keymap(&keymap.file, wl_keyboard);
    }

    fn take_first(&mut self, wanted: impl Fn(&KeymapLoan) -> bool) -> Option<KeymapLoan> {
        let index = self.0.iter().position(wanted)?;
        Some(self.0.swap_remove(index))
    }
}

impl Hazel {
    pub fn return_keymaps_to_focused_app(&mut self, seat_keyboard: &KeyboardHandle<Self>) {
        if self.compositor.virtual_devices.keymap_loans.0.is_empty() || self.input_method_holds(seat_keyboard) {
            return;
        }
        let Some(client) = seat_keyboard.current_focus().and_then(|surface| surface.client()) else { return };
        while let Some(loan) = self.compositor.virtual_devices.keymap_loans.take_first(|loan| loan.wl_keyboard.client().as_ref() == Some(&client)) {
            self.give_back(&loan);
        }
    }

    pub fn return_keymaps_lent_by(&mut self, lender: u64) {
        while let Some(loan) = self.compositor.virtual_devices.keymap_loans.take_first(|loan| loan.lender == lender) {
            self.give_back(&loan);
        }
    }

    fn input_method_holds(&self, seat_keyboard: &KeyboardHandle<Self>) -> bool {
        self.compositor.seat_of_keyboard(seat_keyboard).is_some_and(|seat| seat.input_method().keyboard_grabbed())
    }

    fn give_back(&mut self, loan: &KeymapLoan) {
        if !loan.wl_keyboard.is_alive() {
            return;
        }
        let seat_keymap = loan.seat_keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().unwrap();
            // SAFETY: only the keymap's text is kept, no reference to the keymap.
            KeymapFile::new(unsafe { xkb.keymap() })
        });
        send_keymap(&seat_keymap, &loan.wl_keyboard);
        for_each_focused_wl_keyboard(&loan.seat_keyboard, |focused| {
            if *focused == loan.wl_keyboard {
                send_modifiers(loan.seat_keyboard.modifier_state(), focused);
            }
        });
    }
}
