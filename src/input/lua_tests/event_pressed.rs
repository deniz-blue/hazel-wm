use smithay::backend::input::{ButtonState, InputTime, KeyState, Keycode};

use crate::lua::tests::session::Session;

const BTN_LEFT: u32 = 0x110;

#[test]
fn key_and_button_events_say_whether_they_are_a_press() {
    let mut session = Session::start("event-pressed");
    session.run(
        r#"
        seen = {}
        local function note(event) seen[#seen + 1] = tostring(event.pressed) end
        wm.input:on("key", note)
        wm.input:on("pointer_button", note)
        "#,
    );
    session.server.execute(|hazel| {
        let (_, keyboard) = hazel.compositor.get_keyboard_handle("headless").expect("keyboard");
        let (_, pointer) = hazel.compositor.get_pointer_handle("headless").expect("pointer");
        for state in [KeyState::Pressed, KeyState::Released] {
            hazel.press_key(&keyboard, None, Keycode::new(38), state, InputTime::from_millis(0)).expect("key");
        }
        for state in [ButtonState::Pressed, ButtonState::Released] {
            hazel.press_pointer_button(&pointer, None, BTN_LEFT, state, InputTime::from_millis(0)).expect("button");
        }
    });
    session.run("assert(table.concat(seen, ' ') == 'true false true false', table.concat(seen, ' '))");
}
