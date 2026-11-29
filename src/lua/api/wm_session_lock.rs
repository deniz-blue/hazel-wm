use crate::lua::api::unknown_fields::add_unknown_field_errors;
use mlua::UserData;
use smithay::{output::Output, wayland::session_lock};

use crate::{
    core::{GlobalHazel, drawing::pixels::parse_hex_color},
    lua::{api::wm_outputs::Output as LuaOutput, typedefs::typed_registration::TypedMethods},
};

#[derive(Default)]
pub struct SessionLock;

impl UserData for SessionLock {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "SessionLock");
        methods.add_typed_method("state(): \"unlocked\"|\"locking\"|\"locked\"", |_, _, ()| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.session_lock.phase_name()))
        });

        methods.add_typed_method("surfaces(): LockSurface[]", |_, _, ()| {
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

        methods.add_typed_method("set_backdrop_color(color: string) # \"#rrggbb\" or \"#rrggbbaa\"", |_, _, color: String| {
            let rgba = parse_hex_color(&color)
                .ok_or_else(|| mlua::Error::external(format!("{color:?} is not a #rrggbb or #rrggbbaa colour")))?;
            GlobalHazel::try_with(|hazel| {
                hazel.compositor.session_lock.set_backdrop_color(rgba);
                Ok(())
            })
        });
    }
}

#[derive(Clone)]
pub struct LockSurface {
    surface: session_lock::LockSurface,
    output: Output,
}

impl UserData for LockSurface {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "LockSurface");
        methods.add_typed_method("output(): Output", |_, this, ()| Ok(LuaOutput::new(&this.output)));
        methods.add_typed_method("has_buffer(): boolean", |_, this, ()| {
            Ok(smithay::backend::renderer::utils::with_renderer_surface_state(this.surface.wl_surface(), |state| {
                state.buffer().is_some()
            })
            .unwrap_or(false))
        });
    }
}
