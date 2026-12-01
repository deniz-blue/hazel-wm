use crate::lua::api::unknown_fields::add_unknown_field_errors;
use crate::lua::api::metamethods::{add_equality_by_value, add_text_metamethods};
use mlua::UserData;

use crate::{
    lua::api::list::add_list_methods,
    core::{GlobalHazel, Hazel, compositor::HazelCompositor, focus::FocusTarget, input::devices::DEFAULT_SEAT_NAME},
    lua::api::{
        wm_clipboard::SeatClipboard, wm_input::LuaFocusTarget, wm_input_keyboard::Keyboard as LuaKeyboard,
        wm_input_pointer::Pointer as LuaPointer,
    },
    lua::typedefs::typed_registration::{TypedFields, TypedMethods},
};

pub fn seat_name_or_none(find: impl FnOnce(&HazelCompositor) -> Option<smithay::input::Seat<Hazel>>) -> String {
    GlobalHazel::try_with(|hazel| Ok(find(&hazel.compositor).map(|seat| seat.name().to_owned()))).ok().flatten().unwrap_or_else(|| "none".to_owned())
}

#[derive(Default)]
pub struct SeatList;

impl UserData for SeatList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "SeatList");
        add_list_methods(methods, "Seat", |_| {
            GlobalHazel::try_with(|hazel| {
                let mut seats: Vec<_> = hazel.compositor.seats.values().cloned().map(Seat).collect();
                seats.sort_by_key(|seat| seat.0.name().to_owned());
                Ok(seats)
            })
        });

        methods.add_typed_method("default(): Seat?", |_, _, (): ()| {
            GlobalHazel::with(|hazel| hazel.compositor.seats.get(DEFAULT_SEAT_NAME).map(|seat| Seat(seat.clone())))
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
        fields.add_typed_field("pointer: Pointer?", |_, this| {
            Ok(this.0.get_pointer().map(LuaPointer))
        });
        fields.add_typed_field("keyboard: Keyboard?", |_, this| {
            Ok(this.0.get_keyboard().map(LuaKeyboard))
        });
        fields.add_typed_field("name: string", |_, this| Ok(this.0.name().to_string()));
        fields.add_typed_field("clipboard: SeatClipboard", |_, this| Ok(SeatClipboard(this.0.clone())));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Seat");
        add_text_metamethods(methods, |_, this| Ok(format!("Seat({})", this.0.name())));
        add_equality_by_value(methods);


        methods.add_typed_method(
            [
                "focused(kind: \"window\"): Window?",
                "focused(kind: \"layer\"): Layer?",
                "focused(kind: \"window\"|\"layer\"|nil): FocusTarget?",
            ],
            |_, this, kind: Option<String>| {
                let wants_window = match kind.as_deref() {
                    None => None,
                    Some(kind @ ("window" | "layer")) => Some(kind == "window"),
                    Some(other) => {
                        return Err(mlua::Error::external(format!("focused kind must be \"window\" or \"layer\", got {other:?}")));
                    }
                };
                GlobalHazel::try_with(|hazel| {
                    Ok(hazel
                        .compositor
                        .keyboard_focus_target_of(&this.0)
                        .filter(|target| wants_window.is_none_or(|wants_window| matches!(target, FocusTarget::Window(_)) == wants_window))
                        .map(LuaFocusTarget))
                })
            },
        );

        methods.add_typed_method("focus(target: FocusTarget?)", |_, this, target: Option<LuaFocusTarget>| {
            GlobalHazel::try_with(|hazel| {
                hazel.set_keyboard_focus(&this.0, target.as_ref().map(|t| &t.0));
                Ok(())
            })
        });
    }
}
