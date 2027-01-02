use crate::compositor::headless_session::HeadlessHazel;

const REPEATS_BEFORE_THE_HANDLER_STOPS: usize = 5;

fn run(server: &mut HeadlessHazel, script: &str) {
    let lua = server.hazel.lua.lua.clone();
    server.execute(|_| lua.load(script).exec()).unwrap_or_else(|error| panic!("{error}"));
}

fn removals_heard(leaving: &str, in_the_handler: &str) -> (HeadlessHazel, usize) {
    let mut server = HeadlessHazel::start();
    server.add_output("A", 800, 600);
    run(
        &mut server,
        &format!(
            "heard = 0 wm.outputs:on('removed', function(output) heard = heard + 1 if heard < {REPEATS_BEFORE_THE_HANDLER_STOPS} then {in_the_handler} end end)"
        ),
    );
    run(&mut server, &format!("wm.outputs:name('A'){leaving}"));
    let heard = server.hazel.lua.lua.globals().get("heard").unwrap();
    (server, heard)
}

#[test]
fn ignoring_an_output_from_its_own_removed_handler_announces_it_once() {
    for leaving in [".ignored = true", ":remove()"] {
        let (_, heard) = removals_heard(leaving, "output.ignored = true");
        assert_eq!(heard, 1, "{leaving}");
    }
}

#[test]
fn removing_a_virtual_output_from_its_own_removed_handler_announces_it_once_and_removes_it() {
    for leaving in [".ignored = true", ":remove()"] {
        let (mut server, heard) = removals_heard(leaving, "output:remove()");
        assert_eq!(heard, 1, "{leaving}");
        run(&mut server, "assert(#wm.outputs == 0)");
    }
}
