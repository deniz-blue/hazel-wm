use smithay::{
    reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
    wayland::shell::xdg::{ToplevelSurface, decoration::XdgDecorationHandler},
};

use crate::compositor::Hazel;

impl Hazel {
    fn emit_decoration_request(&self, toplevel: &ToplevelSurface) {
        if let Some(window) = self.window_for_toplevel(toplevel) {
            self.emit_window_event(&window, "decoration_request", ());
        }
    }
}

impl XdgDecorationHandler for Hazel {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        self.emit_decoration_request(&toplevel);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: Mode) {
        self.emit_decoration_request(&toplevel);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.emit_decoration_request(&toplevel);
    }

    fn decoration_destroyed(&mut self, _: ToplevelSurface) {}
}

#[cfg(test)]
mod tests {
    use wayland_protocols::xdg::decoration::zv1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1;

    use crate::{
        compositor::headless_session::Recorded,
        lua::tests::session::{HANDLES, Session},
    };

    #[test]
    fn an_app_that_destroys_its_decoration_object_goes_back_to_no_mode() {
        let mut session = Session::start("decoration-destroyed");
        session.run(HANDLES);
        let mut client = session.server.connect();
        let (surface, _shell_surface, toplevel) = client.map_toplevel(&mut session.server, (200, 150));
        let manager: ZxdgDecorationManagerV1 = client.bind();
        let decoration = manager.get_toplevel_decoration(&toplevel, &client.handle(), Recorded);
        client.roundtrip(&mut session.server).unwrap();
        session.run(r#"window().decoration = "server""#);

        decoration.destroy();
        surface.commit();
        client.roundtrip(&mut session.server).unwrap();
        session.run(r#"assert(window().decoration == "none", window().decoration)"#);
    }
}
