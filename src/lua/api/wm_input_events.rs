use crate::lua::api::metamethods::add_text_metamethods;
use std::{cell::Cell, rc::Rc};

use mlua::{UserData, UserDataFields, UserDataMethods};
use smithay::input::keyboard::ModifiersState;

use crate::{
    core::GlobalHazel,
    lua::{
        api::{
            unknown_fields::add_unknown_field_errors,
            wm_input_devices::LuaInputDevice,
            wm_input_keyboard::{LockKeys, Modifiers},
        },
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

#[derive(Clone, Debug, Default)]
pub struct PreventableDefault(Rc<Cell<bool>>);

impl PreventableDefault {
    pub fn prevent(&self) {
        self.0.set(true);
    }

    pub fn is_prevented(&self) -> bool {
        self.0.get()
    }
}

pub trait InputEvent: UserData + 'static {
    const TYPE_NAME: &'static str;

    fn modifiers(&self) -> ModifiersState;
    fn default_action(&self) -> &PreventableDefault;
    fn device_id(&self) -> Option<&str>;
    fn summary(&self) -> String;
}

pub fn add_input_event_fields<T: InputEvent, F: UserDataFields<T>>(fields: &mut F) {
    fields.add_typed_field("modifiers: Modifiers", |_, this| Ok(Modifiers::held(this.modifiers())));
    fields.add_typed_field("locks: LockKeys", |_, this| Ok(LockKeys::on(this.modifiers())));
    fields.add_typed_field("device: InputDevice?", |_, this| {
        let Some(id) = this.device_id() else {
            return Ok(None);
        };
        GlobalHazel::try_with(|hazel| Ok(hazel.compositor.input_device(id).map(|device| LuaInputDevice(device.id.clone()))))
    });
}

pub fn add_input_event_methods<T: InputEvent, M: UserDataMethods<T>>(methods: &mut M) {
    add_unknown_field_errors(methods, T::TYPE_NAME);
    add_text_metamethods(methods, |_, this| Ok(format!("{}({})", T::TYPE_NAME, this.summary())));
    methods.add_typed_method("prevent_default()", |_, this, ()| {
        this.default_action().prevent();
        Ok(())
    });
}
