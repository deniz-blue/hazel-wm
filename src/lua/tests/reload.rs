use crate::lua::tests::session::Session;

fn reload_with_three_outputs(name: &str, on_the_first: &str) -> Session {
    let mut session = Session::start(name);
    session.server.add_output("virt-2", 800, 600);
    session.server.add_output("virt-3", 800, 600);
    let config = format!(
        r#"
        added = {{}}
        wm.outputs:on("added", function(output)
            added[#added + 1] = output.name
            if output.name == "virt-1" then {on_the_first} end
        end)
        "#
    );
    session.write_config_file("main.lua", &config);
    session.reload();
    session
}

#[test]
fn a_reload_announces_every_output_once_when_a_handler_ignores_one() {
    let mut session = reload_with_three_outputs("reload-ignore", "output.ignored = true");
    session.run(r#"assert(table.concat(added, " ") == "virt-1 virt-2 virt-3", table.concat(added, " "))"#);
}

#[test]
fn a_reload_announces_every_output_once_when_a_handler_adds_one() {
    let mut session = reload_with_three_outputs("reload-add", r#"wm.outputs:add_virtual("virt-4", Size(800, 600))"#);
    session.run(r#"table.sort(added) assert(table.concat(added, " ") == "virt-1 virt-2 virt-3 virt-4", table.concat(added, " "))"#);
}
