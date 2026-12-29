use crate::lua::tests::session::Session;

const TICKS: usize = 2000;

fn used_bytes(session: &Session) -> usize {
    session.server.hazel.lua.lua.used_memory()
}

fn live_bytes(session: &Session) -> usize {
    for _ in 0..2 {
        session.server.hazel.lua.lua.gc_collect().expect("collect");
    }
    used_bytes(session)
}

#[test]
fn values_made_on_every_tick_do_not_pile_up() {
    let mut session = Session::start("garbage");
    session.run(r#"wm:on("tick", function() for i = 1, 100 do local _ = Point(i, i) end end)"#);
    let live = live_bytes(&session);
    let largest = (0..TICKS).map(|_| {
        session.server.turn();
        used_bytes(&session)
    });
    let largest = largest.max().expect("ticks");
    assert!(largest < 4 * live, "{live} B live grew to {largest} B over {TICKS} ticks");
}
