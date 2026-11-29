use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::{
    input::pointer::PointerHandle,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::pointer_constraints::{self, with_pointer_constraint},
};

use crate::{
    core::{GlobalHazel, Hazel},
    lua::api::{wm_input_pointer::Pointer as LuaPointer, wm_windows::Window as LuaWindow},
    lua_typedef,
};

pub struct PointerConstraint {
    pub surface: WlSurface,
    pub pointer: PointerHandle<Hazel>,
}

impl PointerConstraint {
    pub fn name() -> String {
        String::from("pointer_constraint")
    }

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
        with_pointer_constraint(&self.surface, &self.pointer, |constraint| {
            constraint.is_some_and(|constraint| constraint.is_active())
        })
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

    fn deactivate(&self) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| {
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
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "PointerConstraint");
        methods.add_method("alive", |_, this, _: ()| Ok(this.alive()));
        methods.add_method("kind", |_, this, _: ()| Ok(this.kind()));
        methods.add_method("is_active", |_, this, _: ()| Ok(this.is_active()));
        methods.add_method("activate", |_, this, _: ()| {
            this.activate();
            Ok(())
        });
        methods.add_method("deactivate", |_, this, _: ()| this.deactivate());
        methods.add_method("pointer", |_, this, _: ()| Ok(LuaPointer(this.pointer.clone())));
        methods.add_method("window", |_, this, _: ()| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .window_of_surface(&this.surface)
                    .map(LuaWindow))
            })
        });
    }
}

lua_typedef!(PointerConstraint => PointerConstraint {
    fn alive() -> boolean;
    fn kind() -> Option<string>;
    fn is_active() -> boolean;
    fn activate() -> nil;
    fn deactivate() -> nil;
    fn pointer() -> Pointer;
    fn window() -> Option<Window>;
});
