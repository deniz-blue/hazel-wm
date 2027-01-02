use std::fmt::{self, Display, Formatter};

use smithay::output::Output;

#[derive(Clone, Copy)]
pub enum Work<'a> {
    EventLoopTurn,
    EndOfTurn,
    InputEvent,
    ClientRequests,
    OutputRender(&'a Output),
    Capture(&'a Output),
    WindowCapture(&'a str),
    ConnectorProbe,
    OutputSetup(&'a str),
    OutputTeardown(&'a Output),
    ConfigLoad,
    ConfigReload,
    LuaEvent { owner: &'static str, event: &'a str },
    LuaTimerCallback,
    LuaProcessCallback,
    LuaClipboardCallback,
    LuaSocketChunk,
}

impl Work<'_> {
    pub const fn hides_inner_warnings(self) -> bool {
        matches!(self, Self::ConfigLoad | Self::ConfigReload)
    }
}

impl Display for Work<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventLoopTurn => f.write_str("event loop turn"),
            Self::EndOfTurn => f.write_str("end of turn work"),
            Self::InputEvent => f.write_str("input event"),
            Self::ClientRequests => f.write_str("client requests"),
            Self::OutputRender(output) => write!(f, "render of output {}", output.name()),
            Self::Capture(output) => write!(f, "capture of output {}", output.name()),
            Self::WindowCapture(app_id) => write!(f, "capture of a {app_id} window"),
            Self::ConnectorProbe => f.write_str("connector probe"),
            Self::OutputSetup(connector) => write!(f, "setup of output {connector}"),
            Self::OutputTeardown(output) => write!(f, "teardown of output {}", output.name()),
            Self::ConfigLoad => f.write_str("config load"),
            Self::ConfigReload => f.write_str("config reload"),
            Self::LuaEvent { owner, event } => write!(f, "Lua {owner} {event} event"),
            Self::LuaTimerCallback => f.write_str("Lua timer callback"),
            Self::LuaProcessCallback => f.write_str("Lua process callback"),
            Self::LuaClipboardCallback => f.write_str("Lua clipboard callback"),
            Self::LuaSocketChunk => f.write_str("Lua socket chunk"),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Wakeup<'a> {
    EventLoop,
    LuaTimer,
    RedrawTimer(&'a Output),
    ReloadTimer,
    SessionLockTimer,
    Vblank(&'a Output),
}

impl Display for Wakeup<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventLoop => f.write_str("event loop wakeup"),
            Self::LuaTimer => f.write_str("Lua timer"),
            Self::RedrawTimer(output) => write!(f, "redraw timer of output {}", output.name()),
            Self::ReloadTimer => f.write_str("reload timer"),
            Self::SessionLockTimer => f.write_str("session lock timer"),
            Self::Vblank(output) => write!(f, "vblank of output {}", output.name()),
        }
    }
}
