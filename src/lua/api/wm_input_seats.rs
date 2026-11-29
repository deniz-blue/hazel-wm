use crate::lua::api::unknown_fields::add_unknown_field_errors;
use crate::lua::api::metamethods::add_equality_by_value;
use mlua::UserData;

use crate::{
    lua::api::list::add_list_methods,
    core::{GlobalHazel, Hazel},
    lua::api::{
        wm_clipboard::SeatClipboard, wm_input::LuaFocusTarget, wm_input_keyboard::Keyboard as LuaKeyboard,
        wm_input_pointer::Pointer as LuaPointer,
    },
    lua::typedefs::typed_registration::{TypedFields, TypedMethods},
};

#[derive(Default)]
pub struct SeatList;

impl UserData for SeatList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "SeatList");
        add_list_methods(methods, "SeatList", "Seat", |_| {
            GlobalHazel::try_with(|hazel| {
                let mut seats: Vec<_> = hazel.compositor.seats.values().cloned().map(Seat).collect();
                seats.sort_by_key(|seat| seat.0.name().to_owned());
                Ok(seats)
            })
        });

        methods.add_typed_method("name(name: string): Seat?", |_, _, name: String| {
            GlobalHazel::with(|hazel| {
                hazel
                    .compositor
                    .seats
                    .get(&name)
                    .map(|seat| Seat(seat.clone()))
            })
        });
    }
}

#[derive(PartialEq)]
pub struct Seat(pub smithay::input::Seat<Hazel>);

impl UserData for Seat {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("name: string", |_, this| Ok(this.0.name().to_string()));
        fields.add_typed_field("clipboard: SeatClipboard", |_, this| Ok(SeatClipboard(this.0.clone())));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Seat");
        add_equality_by_value(methods);
        methods.add_typed_method("pointer(): Pointer?", |_, this, (): ()| {
            Ok(this.0.get_pointer().map(LuaPointer))
        });

        methods.add_typed_method("keyboard(): Keyboard?", |_, this, (): ()| {
            Ok(this.0.get_keyboard().map(LuaKeyboard))
        });

        methods.add_typed_method("focused(): FocusTarget?", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.keyboard_focus_target_of(&this.0).map(LuaFocusTarget))
            })
        });

        methods.add_typed_method("focus(target: FocusTarget?)", |_, this, target: Option<LuaFocusTarget>| {
            GlobalHazel::try_with(|hazel| {
                hazel.set_keyboard_focus(&this.0, target.as_ref().map(|t| &t.0));
                Ok(())
            })
        });
    }
}
