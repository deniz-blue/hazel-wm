use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitor;

use crate::{
    core::GlobalHazel,
    lua::{api::wm_windows::Window as LuaWindow, typedefs::typed_registration::TypedMethods},
};

#[derive(Clone)]
pub struct ShortcutsInhibitor(pub KeyboardShortcutsInhibitor);

impl ShortcutsInhibitor {
    pub fn name() -> String {
        String::from("shortcuts_inhibit_request")
    }
}

impl UserData for ShortcutsInhibitor {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "ShortcutsInhibitor");
        methods.add_typed_method("activate()", |_, this, ()| {
            this.0.activate();
            Ok(())
        });
        methods.add_typed_method("deactivate()", |_, this, ()| {
            this.0.inactivate();
            Ok(())
        });
        methods.add_typed_method("is_active(): boolean", |_, this, ()| Ok(this.0.is_active()));
        methods.add_typed_method("window(): Window?", |_, this, ()| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.window_of_surface(this.0.wl_surface()).map(LuaWindow))
            })
        });
    }
}
