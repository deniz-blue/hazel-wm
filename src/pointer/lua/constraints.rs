use mlua::UserData;
use smithay::{
    input::pointer::PointerHandle,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::pointer_constraints::{self, with_pointer_constraint},
};

use crate::{
    compositor::{GlobalHazel, Hazel},
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    pointer::lua::Pointer as LuaPointer,
    window::lua::Window as LuaWindow,
};

pub struct PointerConstraint {
    pub surface: WlSurface,
    pub pointer: PointerHandle<Hazel>,
}

impl PointerConstraint {
    pub const EVENT_NAME: &str = "pointer_constraint";

    fn alive(&self) -> bool {
        with_pointer_constraint(&self.surface, &self.pointer, |constraint| constraint.is_some())
    }

    fn kind(&self) -> Option<&'static str> {
        with_pointer_constraint(&self.surface, &self.pointer, |constraint| {
            constraint.map(|constraint| match &*constraint {
                pointer_constraints::PointerConstraint::Locked(_) => "locked",
                pointer_constraints::PointerConstraint::Confined(_) => "confined",
            })
        })
    }

    fn is_active(&self) -> bool {
        with_pointer_constraint(&self.surface, &self.pointer, |constraint| constraint.is_some_and(|constraint| constraint.is_active()))
    }

    fn activate(&self) {
        with_pointer_constraint(&self.surface, &self.pointer, |constraint| {
            if let Some(constraint) = constraint
                && !constraint.is_active()
            {
                constraint.activate();
            }
        });
    }

    fn prevent_default(&self) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| {
            hazel.compositor.leave_constraint_to_config(&self.surface, &self.pointer);
            Ok(())
        })
    }

    fn deactivate(&self) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| {
            hazel.compositor.leave_constraint_to_config(&self.surface, &self.pointer);
            with_pointer_constraint(&self.surface, &self.pointer, |constraint| {
                if let Some(constraint) = constraint
                    && constraint.is_active()
                {
                    constraint.deactivate(hazel, &self.surface, &self.pointer);
                }
            });
            Ok(())
        })
    }
}

impl UserData for PointerConstraint {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("is_alive: boolean", |_, this| Ok(this.alive()));
        fields.add_typed_field("kind: (\"locked\"|\"confined\")? # nil once the constraint is gone", |_, this| Ok(this.kind()));
        fields.add_typed_field("is_active: boolean", |_, this| Ok(this.is_active()));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(LuaPointer(this.pointer.clone())));
        fields.add_typed_field("window: Window?", |_, this| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.window_of_surface(&this.surface).map(|window| LuaWindow::new(&window))))
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "PointerConstraint");
        add_text_metamethods(methods, |_, this| Ok(format!("PointerConstraint({})", this.kind().unwrap_or("gone"))));
        methods.add_typed_method("prevent_default() # Hazel does not activate or deactivate the constraint itself", |_, this, (): ()| this.prevent_default());
        methods.add_typed_method("activate()", |_, this, (): ()| {
            this.activate();
            Ok(())
        });
        methods.add_typed_method("deactivate()", |_, this, (): ()| this.deactivate());
    }
}
