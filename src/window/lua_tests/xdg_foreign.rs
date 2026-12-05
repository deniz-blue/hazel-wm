use wayland_protocols::xdg::{
    foreign::zv2::client::{zxdg_exported_v2::ZxdgExportedV2, zxdg_exporter_v2::ZxdgExporterV2, zxdg_importer_v2::ZxdgImporterV2},
    shell::client::xdg_toplevel::XdgToplevel,
};

use crate::compositor::headless_session::{Recorded, TestConnection};
use crate::lua::tests::session::Session;

const WATCH_PARENTS: &str = r#"
opened, parents_seen = {}, {}
wm.windows:on("new_window", function(window)
    table.insert(opened, window)
    window:on("parent_changed", function(window)
        table.insert(parents_seen, window.parent == opened[1] and "app" or tostring(window.parent))
    end)
end)
"#;

struct ExportingApp {
    client: TestConnection,
    toplevel: XdgToplevel,
    export: ZxdgExportedV2,
}

impl ExportingApp {
    fn open(session: &mut Session) -> Self {
        let mut client = session.server.connect();
        let (surface, _, toplevel) = client.map_toplevel(&mut session.server, (200, 150));
        let exporter: ZxdgExporterV2 = client.bind();
        let export = exporter.export_toplevel(&surface, &client.handle(), Recorded);
        client.roundtrip(&mut session.server).expect("export");
        Self { client, toplevel, export }
    }

    fn exported_handle(&self) -> String {
        let after_quote = self.client.client.received.iter().find_map(|event| event.split_once("handle: \"")).expect("a handle").1;
        after_quote.split('"').next().expect("a closing quote").to_owned()
    }
}

fn dialog_importing(session: &mut Session, handle: String) -> TestConnection {
    let mut client = session.server.connect();
    let surface = client.map_window(&mut session.server, (100, 80));
    let importer: ZxdgImporterV2 = client.bind();
    importer.import_toplevel(handle, &client.handle(), Recorded).set_parent_of(&surface);
    client.roundtrip(&mut session.server).expect("import");
    client
}

fn app_with_dialog(name: &str) -> (Session, ExportingApp, TestConnection) {
    let mut session = Session::start(name);
    session.run(WATCH_PARENTS);
    let app = ExportingApp::open(&mut session);
    let dialog = dialog_importing(&mut session, app.exported_handle());
    (session, app, dialog)
}

fn assert_parents_seen(session: &mut Session, expected: &str) {
    session.run(&format!("local seen = table.concat(parents_seen, ' ') assert(seen == '{expected}', seen)"));
}

#[test]
fn a_toplevel_that_imports_a_handle_gets_the_exporting_window_as_parent() {
    let (mut session, _app, _dialog) = app_with_dialog("foreign-parent");
    session.run("assert(opened[2].parent == opened[1], tostring(opened[2].parent))");
    assert_parents_seen(&mut session, "app");
}

#[test]
fn destroying_the_export_clears_the_parent() {
    let (mut session, mut app, _dialog) = app_with_dialog("foreign-unexport");
    app.export.destroy();
    app.client.roundtrip(&mut session.server).expect("unexport");
    session.run("assert(#wm.windows == 2 and opened[2].parent == nil)");
    assert_parents_seen(&mut session, "app nil");
}

#[test]
fn closing_the_exporting_window_clears_the_parent() {
    let (mut session, mut app, _dialog) = app_with_dialog("foreign-close");
    app.toplevel.destroy();
    app.client.roundtrip(&mut session.server).expect("close");
    session.run("assert(#wm.windows == 1 and opened[2].parent == nil)");
}

#[test]
fn an_exporting_app_that_disconnects_clears_the_parent() {
    let (mut session, app, _dialog) = app_with_dialog("foreign-disconnect");
    session.server.disconnect(app.client);
    session.turn_until("#wm.windows == 1 and #parents_seen == 2");
    session.run("assert(opened[2].parent == nil)");
    assert_parents_seen(&mut session, "app nil");
}

#[test]
fn a_dialog_that_disconnects_leaves_the_exporting_app_working() {
    let (mut session, mut app, dialog) = app_with_dialog("foreign-dialog-gone");
    session.server.disconnect(dialog);
    session.turn_until("#wm.windows == 1");
    app.export.destroy();
    app.client.roundtrip(&mut session.server).expect("unexport");
}
