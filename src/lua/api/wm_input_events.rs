use std::{cell::Cell, rc::Rc};

use mlua::{UserData, UserDataFields, UserDataMethods};
use smithay::input::keyboard::ModifiersState;

use crate::lua::{
    api::{unknown_fields::add_unknown_field_errors, wm_input_keyboard::Modifiers},
    typedefs::typed_registration::{TypedFields, TypedMethods},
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
}

pub fn add_input_event_fields<T: InputEvent, F: UserDataFields<T>>(fields: &mut F) {
    fields.add_typed_field("modifiers: Modifiers", |_, this| Ok(Modifiers(this.modifiers())));
}

pub fn add_input_event_methods<T: InputEvent, M: UserDataMethods<T>>(methods: &mut M) {
    add_unknown_field_errors(methods, T::TYPE_NAME);
    methods.add_typed_method("prevent_default()", |_, this, ()| {
        this.default_action().prevent();
        Ok(())
    });
}
