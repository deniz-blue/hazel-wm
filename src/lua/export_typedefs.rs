use smithay::utils::Logical;

use crate::core::input::cursor::CursorShape;
use crate::lua::{
    api::{
        anim::{ANIM_TYPEDEFS, LuaAnimated},
        utils::{LuaPoint, LuaRect, LuaSize},
        wm::Wm,
        wm_clipboard::{SeatClipboard, ClipboardOffer},
        wm_input::Input,
        wm_input_keyboard::{KeyEvent, Modifiers, Keyboard as LuaKeyboard},
        wm_window_requests::WindowDragRequest,
        wm_input_constraints::PointerConstraint,
        wm_input_gestures::PointerGestureEvent,
        wm_input_cursor::Cursor,
        wm_input_pointer::{PointerButtonEvent, PointerMoveEvent, PointerScrollEvent, Pointer as LuaPointer},
        wm_input_seats::{SeatList, Seat as LuaSeat},
        wm_input_shortcuts::ShortcutsInhibitor,
        wm_input_sym::{LuaKeys, LuaKeysym, LuaMouseButton, LuaMouseButtons},
        wm_layers::{Layer as LuaLayer, LayerList},
        wm_output_modes::LuaOutputMode,
        wm_session_lock::{LockSurface, SessionLock},
        wm_drawables::{DRAWABLE_TYPEDEFS, DrawableList},
        wm_outputs::{Output as LuaOutput, OutputList},
        list::LIST_TYPEDEFS,
        text::TEXT_TYPEDEFS,
        wm_timers::{TIMER_TYPEDEFS, Timer},
        wm_window_box::WindowBox,
        wm_window_states::WindowStates,
        wm_windows::{Window as LuaWindow, WindowList},
    },
    typedefs::LuaTypeDef,
};

pub fn dump_typedefs() {
    println!("---@meta");
    println!();
    println!("-- GENERATED FILE, DO NOT EDIT MANUALLY");
    println!();
    println!("---@alias Array<T> T[]");
    println!("---@alias Option<T> T?");
    println!();
    println!("---@type table<string, Keysym>");
    println!("Key = {{}}");
    println!();
    println!("---@type table<string, MouseButton>");
    println!("Button = {{}}");
    println!();

    LuaPoint::<f64, Logical>::dump();
    println!("Point = Point\n");
    LuaSize::<f64, Logical>::dump();
    LuaRect::dump();
    println!("Rect = Rect\n");

    Wm::dump();
    Timer::dump();
    for line in TIMER_TYPEDEFS {
        println!("{line}");
    }
    for line in LIST_TYPEDEFS {
        println!("{line}");
    }
    for line in crate::lua::instruction_budget::OVERRUN_TYPEDEFS {
        println!("{line}");
    }
    for line in TEXT_TYPEDEFS {
        println!("{line}");
    }

    LuaAnimated::dump();
    for line in ANIM_TYPEDEFS {
        println!("{line}");
    }

    println!("--- @alias FocusTarget Window|Layer\n");
    Input::dump();
    SeatList::dump();
    ShortcutsInhibitor::dump();
    OutputList::dump();
    SeatClipboard::dump();
    SessionLock::dump();
    LockSurface::dump();
    ClipboardOffer::dump();

    LuaSeat::dump();
    LuaPointer::dump();
    // Manual: "move" is a Rust keyword, can't use in macro
    println!("--- @class Pointer");
    println!("--- @param point Point");
    println!("--- @return nil");
    println!("function Pointer:move(point) end\n");
    println!("--- @class Pointer");
    println!("--- @param button MouseButton");
    println!("--- @param state \"pressed\"|\"released\"");
    println!("--- @return nil");
    println!("function Pointer:button(button, state) end\n");
    println!("--- @class Keyboard");
    println!("--- @param evdev_code integer linux input-event-codes.h value, e.g. 30 for A");
    println!("--- @param state \"pressed\"|\"released\"");
    println!("--- @return nil");
    println!("function Keyboard:key(evdev_code, state) end\n");
    LuaMouseButton::dump();
    LuaMouseButtons::dump();
    PointerButtonEvent::dump();
    PointerMoveEvent::dump();
    PointerScrollEvent::dump();
    Cursor::dump();
    let shape_names: Vec<String> = CursorShape::all().map(|shape| format!("{:?}", shape.name())).collect();
    println!("---@alias CursorShapeName {}\n", shape_names.join("|"));
    PointerGestureEvent::dump();
    PointerConstraint::dump();

    LuaKeysym::dump();
    LuaKeys::dump();
    LuaKeyboard::dump();
    KeyEvent::dump();
    Modifiers::dump();

    LuaOutputMode::dump();
    LuaOutput::dump();

    WindowList::dump();
    LuaWindow::dump();
    WindowBox::dump();
    for line in [
        "--- @class Window",
        "--- @field box WindowBox the drawn geometry; reading a field gives an Animated, a plain value assigned reads back settled",
        "",
        "---@alias InputSetting \"drawn\"|\"target\"|Rect|Animated",
        "---@alias CornerRadius AnimatedOr<number>|AnimatedOr<number>[] one value, or four in CSS order: top-left, top-right, bottom-right, bottom-left",
        "---@alias WindowLayerName \"below\"|\"normal\"|\"above\"",
        "---@alias ScreenshotOptions { cursor: boolean? }",
        "---@alias SplitAxis \"horizontal\"|\"vertical\" horizontal puts the two parts side by side, vertical one above the other",
        "---@alias PointOrRect Point|Rect",
        "---@alias PointerScrollSource \"wheel\"|\"finger\"|\"continuous\"",
        "---@alias OutputTransform \"normal\"|\"90\"|\"180\"|\"270\"|\"flipped\"|\"flipped_90\"|\"flipped_180\"|\"flipped_270\"",
        "---@alias LayerDepth \"background\"|\"bottom\"|\"top\"|\"overlay\"",
        "---@alias WindowDecoration \"server\"|\"client\"|\"none\"",
        "",
    ] {
        println!("{line}");
    }
    WindowStates::dump();
    WindowDragRequest::dump();

    LayerList::dump();
    LuaLayer::dump();

    for line in DRAWABLE_TYPEDEFS {
        println!("{line}");
    }
    DrawableList::dump();
    for line in [
        "---@class Font",
        "---@field family string? a family name, or \"sans-serif\", \"serif\", \"monospace\"; the default is \"sans-serif\"",
        "---@field file string? path of a font file, instead of a family",
        "---@field size number? logical pixels, above 0 and at most 1024; the default is 14",
        "---@field weight integer? 1 to 1000; the default is 400",
        "",
        "---@class TextMetrics",
        "---@field width number",
        "---@field height number",
        "---@field baseline number distance from the top to the baseline",
        "---@field text string what would be drawn: line breaks turned into spaces, and cut with an ellipsis to max_width",
        "",
        "---@class LayerAnchor",
        "---@field top boolean",
        "---@field bottom boolean",
        "---@field left boolean",
        "---@field right boolean",
        "",
        "---@class LayerMargin",
        "---@field top integer",
        "---@field right integer",
        "---@field bottom integer",
        "---@field left integer",
        "",
    ] {
        println!("{line}");
    }

    for line in [
        "---@class ExitReport",
        "---@field status integer? exit code, nil when the process was killed by a signal",
        "---@field signal integer? the signal that killed the process",
        "---@field timed_out boolean",
        "",
        "---@class ProcessOptions",
        "---@field env table<string, string>?",
        "---@field cwd string?",
        "---@field timeout number? milliseconds before the process gets SIGTERM, and SIGKILL a second later",
        "---@field on_stdout fun(line: string)?",
        "---@field on_stderr fun(line: string)?",
        "---@field on_exit fun(report: ExitReport)?",
        "---@field survives_reload boolean? keep the process running through a reload; its callbacks are dropped",
        "",
        "Process = {}",
        "",
        "--- Starts a process without waiting for it. Processes with an on_* callback are stopped on reload unless survives_reload is set.",
        "---@param program string",
        "---@param args string[]?",
        "---@param options ProcessOptions?",
        "---@return integer pid",
        "function Process.spawn(program, args, options) end",
        "",
        "--- Signals a process started with Process.spawn.",
        "---@param pid integer",
        "---@param signal \"term\"|\"kill\"|\"int\"|\"hup\"?",
        "---@return boolean found",
        "function Process.kill(pid, signal) end",
    ] {
        println!("{line}");
    }
}
