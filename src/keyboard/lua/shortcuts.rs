use mlua::UserData;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitor;

use crate::{
    compositor::GlobalHazel,
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    window::lua::Window as LuaWindow,
};

#[derive(Clone)]
pub struct ShortcutsInhibitor(pub KeyboardShortcutsInhibitor);

impl ShortcutsInhibitor {
    pub const EVENT_NAME: &str = "shortcuts_inhibit_request";
}

impl UserData for ShortcutsInhibitor {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("is_active: boolean", |_, this| Ok(this.0.is_active()));
        fields.add_typed_field("window: Window?", |_, this| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.window_of_surface(this.0.wl_surface()).map(|window| LuaWindow::new(&window))))
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "ShortcutsInhibitor");
        add_text_metamethods(methods, |_, this| {
            let window = GlobalHazel::try_with(|hazel| Ok(hazel.compositor.window_of_surface(this.0.wl_surface()))).ok().flatten();
            Ok(window.map_or_else(|| "ShortcutsInhibitor()".to_owned(), |window| LuaWindow::new(&window).text_with_kind("ShortcutsInhibitor")))
        });
        methods.add_typed_method("activate()", |_, this, ()| {
            this.0.activate();
            Ok(())
        });
        methods.add_typed_method("deactivate()", |_, this, ()| {
            this.0.inactivate();
            Ok(())
        });
    }
}
