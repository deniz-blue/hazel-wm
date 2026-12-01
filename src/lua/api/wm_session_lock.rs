use crate::lua::api::metamethods::add_text_metamethods;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::{output::Output, wayland::session_lock};

use crate::{
    core::GlobalHazel,
    lua::{
        api::{drawable_fields::add_backdrop_color_field, wm_outputs::Output as LuaOutput},
        typedefs::typed_registration::TypedFields,
    },
};

#[derive(Default)]
pub struct SessionLock;

impl UserData for SessionLock {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("state: \"unlocked\"|\"locking\"|\"locked\"", |_, _| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.session_lock.phase_name()))
        });
        fields.add_typed_field("surfaces: LockSurface[]", |_, _| {
            GlobalHazel::try_with(|hazel| {
                let surfaces: Vec<_> = hazel
                    .compositor
                    .session_lock
                    .live_surfaces()
                    .map(|(surface, output)| LockSurface { surface: surface.clone(), output: output.clone() })
                    .collect();
                Ok(surfaces)
            })
        });
        add_backdrop_color_field(fields, "backdrop_color: AnimatedOr<Color|string> # what shows behind the lock surfaces; the default is black", |compositor| &mut compositor.session_lock.backdrop);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "SessionLock");
        add_text_metamethods(methods, |_, _| GlobalHazel::try_with(|hazel| Ok(format!("SessionLock({})", hazel.compositor.session_lock.phase_name()))));


    }
}

#[derive(Clone)]
pub struct LockSurface {
    surface: session_lock::LockSurface,
    output: Output,
}

impl UserData for LockSurface {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("output: Output", |_, this| Ok(LuaOutput::new(&this.output)));
        fields.add_typed_field("has_content: boolean", |_, this| {
            Ok(smithay::backend::renderer::utils::with_renderer_surface_state(this.surface.wl_surface(), |state| {
                state.buffer().is_some()
            })
            .unwrap_or(false))
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "LockSurface");
        add_text_metamethods(methods, |_, this| Ok(format!("LockSurface({})", this.output.name())));
    }
}
