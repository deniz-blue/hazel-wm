---@meta

-- GENERATED FILE, DO NOT EDIT MANUALLY

---@alias Array<T> T[]
---@alias Option<T> T?

---@type table<string, Keysym>
Key = {}

---@type table<string, MouseButton>
Button = {}

--- @class Point
--- @field x number
--- @field y number
--- @overload fun(new: Point): Point
--- @overload fun(x: number, y: number): Point
local Point = {}

--- @class Point
--- @param other Point
--- @return nil
function Point:add(other) end

Point = Point

--- @class Size
--- @field width number
--- @field height number
local Size = {}

--- @class Rect
--- @field x number
--- @field y number
--- @field width number
--- @field height number
--- @overload fun(x: number, y: number, width: number, height: number): Rect
--- @overload fun(position: Point, size: Size): Rect
--- @overload fun(rect: Rect): Rect
--- @overload fun(table: table): Rect
local Rect = {}

--- @class Rect
--- @param point Point
--- @return boolean
function Rect:contains(point) end

--- @class Rect
--- @param other Rect
--- @return boolean
function Rect:intersects(other) end

--- @class Rect
--- @param other Rect
--- @return Option<Rect>
function Rect:intersection(other) end

--- @class Rect
--- @param other Rect
--- @return Rect
function Rect:merge(other) end

--- @class Rect
--- @param top number
--- @param right Option<number>
--- @param bottom Option<number>
--- @param left Option<number>
--- @return Rect
function Rect:inset(top, right, bottom, left) end

--- @class Rect
--- @return Point
function Rect:center() end

--- @class Rect
--- @param other PointOrRect
--- @return PointOrRect
function Rect:constrain(other) end

--- @class Rect
--- @param axis SplitAxis
--- @param ratio number
--- @param gap Option<number>
--- @return Rect, Rect
function Rect:split(axis, ratio, gap) end

Rect = Rect

--- @class Wm
--- @field name string
--- @field input Input
--- @field session_lock SessionLock
--- @field windows WindowList
--- @field layers LayerList
--- @field outputs OutputList
--- @field drawables DrawableList
--- @field is_reload boolean
--- @field wayland_display string
--- @field is_session_locked boolean
--- @field store table
--- @field instruction_budget integer
local Wm = {}

wm = Wm
--- @class Wm
--- @return nil
function Wm:reload() end

--- @class Wm
--- @param path string
--- @param output Option<Output>
--- @param options Option<ScreenshotOptions>
--- @return nil
function Wm:screenshot(path, output, options) end

--- @class Wm
--- @param variables table
--- @return Array<string>
function Wm:import_environment(variables) end

--- @class Wm
--- @return nil
function Wm:quit() end

--- @param event "ready"
--- @param callback fun(e: nil)
--- @return fun() unlisten
function Wm:on(event, callback) end

--- @param event "unload"
--- @param callback fun(e: nil)
--- @return fun() unlisten
function Wm:on(event, callback) end

--- @param event "session_locked"
--- @param callback fun(e: nil)
--- @return fun() unlisten
function Wm:on(event, callback) end

--- @param event "session_unlocked"
--- @param callback fun(e: nil)
--- @return fun() unlisten
function Wm:on(event, callback) end

--- @param event "tick"
--- @param callback fun(e: nil)
--- @return fun() unlisten
function Wm:on(event, callback) end

--- @param event "overrun"
--- @param callback fun(e: OverrunInfo)
--- @return fun() unlisten
function Wm:on(event, callback) end

--- @class Timer
local Timer = {}

Timer = Timer
--- @class Timer
--- @return boolean
function Timer:cancel() end

--- Runs `callback` once, `delay_ms` from now.
---@param delay_ms number
---@param callback fun()
---@return Timer
function Timer.after(delay_ms, callback) end

--- Runs `callback` every `interval_ms` until the timer is cancelled.
---@param interval_ms number
---@param callback fun()
---@return Timer
function Timer.every(interval_ms, callback) end

--- Milliseconds since the compositor started.
---@return integer
function Timer.now() end

--- @class List<T>
local List = {}

--- The item at `index`, counting from 1; nil out of range.
--- @param index integer
--- @return T?
function List:get(index) end

--- A new plain array of the items; changing it changes nothing else.
--- @return T[]
function List:all() end

--- @return integer
function List:count() end

--- What wm:on("overrun") gets after a call into Lua ran over wm.instruction_budget and was stopped.
---@class OverrunInfo
---@field source string "config", "timer", "socket", "process", "clipboard" or the event name
---@field traceback string where the call was when it was stopped
---@field instructions integer counted in steps of 1000

Text = {}

--- Lays `text` out the way a text drawable would, at scale 1, without drawing it.
---@param text string
---@param font Font
---@param max_width number?
---@param options { wrap: boolean? }?
---@return TextMetrics
function Text.measure(text, font, max_width, options) end

--- @class Animated
local Animated = {}

--- @class Animated
--- @return AnimatableValue
function Animated:now() end

--- @class Animated
--- @return AnimatableValue
function Animated:target() end

--- @class Animated
--- @return boolean
function Animated:settled() end

---@alias AnimatableValue number|Point|Size|Rect|string
---@alias AnimatedOr<T> T|Animated

---@class SpringOptions
---@field stiffness number? above 0; the default is 400
---@field damping_ratio number? above 0; 1 does not overshoot, below 1 bounces; the default is 1

Anim = {}

---@param to AnimatableValue
---@param options SpringOptions?
---@return Animated
function Anim.spring(to, options) end

---@param to AnimatableValue
---@param ms number
---@param easing "linear"|"ease_in"|"ease_out"|"ease_in_out"? the default is "ease_out"
---@return Animated
function Anim.tween(to, ms, easing) end

---@param value AnimatedOr<AnimatableValue>
---@param ms number
---@return Animated
function Anim.throttle(value, ms) end

---@param value AnimatedOr<AnimatableValue>
---@param ms number
---@return Animated
function Anim.delay(value, ms) end

---@param a AnimatedOr<AnimatableValue>
---@param b AnimatedOr<AnimatableValue>
---@param t AnimatedOr<number>
---@return Animated
function Anim.mix(a, b, t) end

--- @alias FocusTarget Window|Layer

--- @class Input
--- @field seats SeatList
local Input = {}

--- @class Input
--- @param point Point
--- @return Option<FocusTarget>
function Input:target_under(point) end

--- @param event "key"
--- @param callback fun(e: KeyEvent)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "shortcuts_inhibit_request"
--- @param callback fun(e: ShortcutsInhibitor)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "pointer_move"
--- @param callback fun(e: PointerMoveEvent)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "pointer_button"
--- @param callback fun(e: PointerButtonEvent)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "pointer_button_forwarded"
--- @param callback fun(e: PointerButtonEvent)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "pointer_scroll"
--- @param callback fun(e: PointerScrollEvent)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "pointer_constraint"
--- @param callback fun(e: PointerConstraint)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "pointer_gesture"
--- @param callback fun(e: PointerGestureEvent)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "new_keyboard"
--- @param callback fun(e: Keyboard)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @param event "new_pointer"
--- @param callback fun(e: Pointer)
--- @return fun() unlisten
function Input:on(event, callback) end

--- @class SeatList : List<Seat>
local SeatList = {}

--- @class SeatList
--- @param name string
--- @return Option<Seat>
function SeatList:name(name) end

--- @class ShortcutsInhibitor
local ShortcutsInhibitor = {}

--- @class ShortcutsInhibitor
--- @return nil
function ShortcutsInhibitor:activate() end

--- @class ShortcutsInhibitor
--- @return nil
function ShortcutsInhibitor:deactivate() end

--- @class ShortcutsInhibitor
--- @return boolean
function ShortcutsInhibitor:is_active() end

--- @class ShortcutsInhibitor
--- @return Option<Window>
function ShortcutsInhibitor:window() end

--- @class OutputList : List<Output>
local OutputList = {}

--- @class OutputList
--- @param name string
--- @param size Size
--- @return Output
function OutputList:add_virtual(name, size) end

--- @class OutputList
--- @param name string
--- @return Option<Output>
function OutputList:name(name) end

--- @class OutputList
--- @param point Point
--- @return Array<Output>
function OutputList:under(point) end

--- @param event "added"
--- @param callback fun(e: Output)
--- @return fun() unlisten
function OutputList:on(event, callback) end

--- @param event "changed"
--- @param callback fun(e: Output)
--- @return fun() unlisten
function OutputList:on(event, callback) end

--- @param event "removed"
--- @param callback fun(e: Output)
--- @return fun() unlisten
function OutputList:on(event, callback) end

--- @class SeatClipboard
local SeatClipboard = {}

--- @class SeatClipboard
--- @return Option<ClipboardOffer>
function SeatClipboard:current() end

--- @class SeatClipboard
--- @param contents table
--- @return nil
function SeatClipboard:set(contents) end

--- @param event "changed"
--- @param callback fun(offer: Option<ClipboardOffer>)
--- @return fun() unlisten
function SeatClipboard:on(event, callback) end

--- @class SessionLock
local SessionLock = {}

--- @class SessionLock
--- @return string
function SessionLock:state() end

--- @class SessionLock
--- @return Array<LockSurface>
function SessionLock:surfaces() end

--- @class SessionLock
--- @param color string
--- @return nil
function SessionLock:set_backdrop_color(color) end

--- @class LockSurface
local LockSurface = {}

--- @class LockSurface
--- @return Output
function LockSurface:output() end

--- @class LockSurface
--- @return boolean
function LockSurface:has_buffer() end

--- @class ClipboardOffer
--- @field origin string
--- @field seat Option<Seat>
local ClipboardOffer = {}

--- @class ClipboardOffer
--- @return Array<string>
function ClipboardOffer:mime_types() end

--- @class ClipboardOffer
--- @return boolean
function ClipboardOffer:is_current() end

--- @class ClipboardOffer
--- @param mime_type string
--- @param max_bytes integer
--- @param callback function
--- @return nil
function ClipboardOffer:read(mime_type, max_bytes, callback) end

--- @class Seat
--- @field name string
--- @field clipboard SeatClipboard
local Seat = {}

--- @class Seat
--- @return Option<Pointer>
function Seat:pointer() end

--- @class Seat
--- @return Option<Keyboard>
function Seat:keyboard() end

--- @class Seat
--- @return Option<FocusTarget>
function Seat:focused() end

--- @class Seat
--- @param target Option<FocusTarget>
--- @return nil
function Seat:focus(target) end

--- @class Pointer
--- @field cursor Cursor
local Pointer = {}

--- @class Pointer
--- @return Option<Seat>
function Pointer:seat() end

--- @class Pointer
--- @return Point
function Pointer:position() end

--- @class Pointer
--- @return Array<integer>
function Pointer:buttons() end

--- @class Pointer
--- @return Option<Window>
function Pointer:window_under() end

--- @class Pointer
--- @param horizontal number
--- @param vertical number
--- @param source string
--- @return nil
function Pointer:scroll(horizontal, vertical, source) end

--- @class Pointer
--- @param kind string
--- @param phase string
--- @param options table
--- @return nil
function Pointer:gesture(kind, phase, options) end

--- @class Pointer
--- @return nil
function Pointer:grab() end

--- @class Pointer
--- @return nil
function Pointer:ungrab() end

--- @class Pointer
--- @return boolean
function Pointer:grabbed() end

--- @class Pointer
--- @param point Point
--- @return nil
function Pointer:move(point) end

--- @class Pointer
--- @param button MouseButton
--- @param state "pressed"|"released"
--- @return nil
function Pointer:button(button, state) end

--- @class Keyboard
--- @param evdev_code integer linux input-event-codes.h value, e.g. 30 for A
--- @param state "pressed"|"released"
--- @return nil
function Keyboard:key(evdev_code, state) end

--- @class MouseButton
local MouseButton = {}

--- @class MouseButtons
local MouseButtons = {}

Button = MouseButtons
--- @class PointerButtonEvent
--- @field button MouseButton
--- @field state string
--- @field pointer Pointer
--- @field modifiers Modifiers
local PointerButtonEvent = {}

--- @class PointerButtonEvent
--- @return nil
function PointerButtonEvent:prevent_default() end

--- @class PointerMoveEvent
--- @field delta Point
--- @field delta_unaccel Point
--- @field position Point
--- @field output_position Option<Point>
--- @field pointer Pointer
--- @field modifiers Modifiers
local PointerMoveEvent = {}

--- @class PointerMoveEvent
--- @return nil
function PointerMoveEvent:prevent_default() end

--- @class PointerScrollEvent
--- @field delta Point
--- @field source PointerScrollSource
--- @field pointer Pointer
--- @field modifiers Modifiers
local PointerScrollEvent = {}

--- @class PointerScrollEvent
--- @return nil
function PointerScrollEvent:prevent_default() end

--- @class Cursor
--- @field shape Option<CursorShapeName>
--- @field app_shape string
--- @field size Option<AnimatedOr<number>>
--- @field theme Option<string>
--- @field drawables DrawableList
local Cursor = {}

--- @param event "app_shape_changed"
--- @param callback fun(e: Cursor)
--- @return fun() unlisten
function Cursor:on(event, callback) end

---@alias CursorShapeName "default"|"context-menu"|"help"|"pointer"|"progress"|"wait"|"cell"|"crosshair"|"text"|"vertical-text"|"alias"|"copy"|"move"|"no-drop"|"not-allowed"|"grab"|"grabbing"|"e-resize"|"n-resize"|"ne-resize"|"nw-resize"|"s-resize"|"se-resize"|"sw-resize"|"w-resize"|"ew-resize"|"ns-resize"|"nesw-resize"|"nwse-resize"|"col-resize"|"row-resize"|"all-scroll"|"zoom-in"|"zoom-out"|"dnd-ask"|"all-resize"|"none"

--- @class PointerGestureEvent
--- @field kind string
--- @field phase string
--- @field fingers number
--- @field delta Point
--- @field scale number
--- @field rotation number
--- @field cancelled boolean
--- @field pointer Pointer
--- @field modifiers Modifiers
local PointerGestureEvent = {}

--- @class PointerGestureEvent
--- @return nil
function PointerGestureEvent:prevent_default() end

--- @class PointerConstraint
local PointerConstraint = {}

--- @class PointerConstraint
--- @return boolean
function PointerConstraint:alive() end

--- @class PointerConstraint
--- @return Option<string>
function PointerConstraint:kind() end

--- @class PointerConstraint
--- @return boolean
function PointerConstraint:is_active() end

--- @class PointerConstraint
--- @return nil
function PointerConstraint:activate() end

--- @class PointerConstraint
--- @return nil
function PointerConstraint:deactivate() end

--- @class PointerConstraint
--- @return Pointer
function PointerConstraint:pointer() end

--- @class PointerConstraint
--- @return Option<Window>
function PointerConstraint:window() end

--- @class Keysym
local Keysym = {}

--- @class Keys
local Keys = {}

Key = Keys
--- @class Keyboard
--- @field layout string
--- @field repeat_rate integer
--- @field repeat_delay integer
local Keyboard = {}

--- @class Keyboard
--- @return Option<Seat>
function Keyboard:seat() end

--- @class KeyEvent
--- @field keyboard Keyboard
--- @field state string
--- @field serial number
--- @field time number
--- @field keycode number
--- @field key Keysym
--- @field raw_key Keysym
--- @field keys Array<Keysym>
--- @field modifiers Modifiers
--- @field shortcuts_inhibited boolean
local KeyEvent = {}

--- @class KeyEvent
--- @return nil
function KeyEvent:prevent_default() end

--- @class Modifiers
--- @field shift boolean
--- @field ctrl boolean
--- @field alt boolean
--- @field super boolean
--- @field caps_lock boolean
--- @field num_lock boolean
--- @field altgr boolean
local Modifiers = {}

--- @class OutputMode
--- @field size Size
--- @field refresh number
--- @field current boolean
--- @field preferred boolean
local OutputMode = {}

--- @class Output
--- @field name string
--- @field description string
--- @field properties table
--- @field drawables DrawableList
--- @field mode Option<OutputMode>
--- @field transform Option<OutputTransform>
--- @field position Option<Point>
--- @field scale Option<number>
local Output = {}

--- @class Output
--- @return Array<OutputMode>
function Output:modes() end

--- @class Output
--- @return Size
function Output:size() end

--- @class Output
--- @return Rect
function Output:usable_area() end

--- @class Output
--- @return Rect
function Output:area() end

--- @class Output
--- @return nil
function Output:remove() end

--- @class WindowList : List<Window>
local WindowList = {}

--- @class WindowList
--- @param point Point
--- @return Option<Window>
function WindowList:under(point) end

--- @param event "new_window"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function WindowList:on(event, callback) end

--- @class Window
--- @field size Option<Size>
--- @field min_size Size
--- @field max_size Size
--- @field layer WindowLayerName
--- @field activated boolean
--- @field decoration WindowDecoration
--- @field input Option<InputSetting>
--- @field title Option<string>
--- @field app_id Option<string>
--- @field kind string
--- @field id integer
--- @field parent Option<Window>
--- @field has_content boolean
--- @field focused_seats Array<Seat>
--- @field states WindowStates
--- @field drawables DrawableList
local Window = {}

--- @class Window
--- @return nil
function Window:close() end

--- @class Window
--- @return nil
function Window:raise() end

--- @class Window
--- @param size Option<AnimatedOr<Size>>
--- @return nil
function Window:request_size(size) end

--- @param event "first_content"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "closed"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "title_changed"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "app_id_changed"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "parent_changed"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "bell"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "maximize_request"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "unmaximize_request"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "unfullscreen_request"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "minimize_request"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "unminimize_request"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "decoration_request"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "resized"
--- @param callback fun(e: Window)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "focus"
--- @param callback fun(window: Window, seat: Seat, focused: boolean)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "move_request"
--- @param callback fun(window: Window, request: WindowDragRequest)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "resize_request"
--- @param callback fun(window: Window, request: WindowDragRequest)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "fullscreen_request"
--- @param callback fun(window: Window, output: Option<Output>)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @param event "activation_request"
--- @param callback fun(window: Window, token_age_ms: Option<integer>)
--- @return fun() unlisten
function Window:on(event, callback) end

--- @class WindowBox
--- @field position AnimatedOr<Point>
--- @field size Option<AnimatedOr<Size>>
--- @field opacity AnimatedOr<number>
--- @field corner_radius Option<CornerRadius>
--- @field visible boolean
local WindowBox = {}

--- @class Window
--- @field box WindowBox the drawn geometry; reading a field gives an Animated, a plain value assigned reads back settled

---@alias InputSetting "drawn"|"target"|Rect|Animated
---@alias CornerRadius AnimatedOr<number>|AnimatedOr<number>[] one value, or four in CSS order: top-left, top-right, bottom-right, bottom-left
---@alias WindowLayerName "below"|"normal"|"above"
---@alias ScreenshotOptions { cursor: boolean? }
---@alias SplitAxis "horizontal"|"vertical" horizontal puts the two parts side by side, vertical one above the other
---@alias PointOrRect Point|Rect
---@alias PointerScrollSource "wheel"|"finger"|"continuous"
---@alias OutputTransform "normal"|"90"|"180"|"270"|"flipped"|"flipped_90"|"flipped_180"|"flipped_270"
---@alias LayerDepth "background"|"bottom"|"top"|"overlay"
---@alias WindowDecoration "server"|"client"|"none"

--- @class WindowStates
local WindowStates = {}

--- @class WindowStates
--- @param name string
--- @return boolean
function WindowStates:has(name) end

--- @class WindowStates
--- @return Array<string>
function WindowStates:list() end

--- @class WindowStates
--- @param name string
--- @param enabled boolean
--- @return nil
function WindowStates:set(name, enabled) end

--- @class WindowDragRequest
--- @field window Window
--- @field pointer Pointer
--- @field edges Option<string>
local WindowDragRequest = {}

--- @class LayerList : List<Layer>
local LayerList = {}

--- @class LayerList
--- @param name string
--- @return Array<Layer>
function LayerList:namespace(name) end

--- @class LayerList
--- @param depth LayerDepth
--- @return Array<Layer>
function LayerList:depth(depth) end

--- @class LayerList
--- @param name string
--- @return Array<Layer>
function LayerList:on_output(name) end

--- @class LayerList
--- @param point Point
--- @return Option<Layer>
function LayerList:under(point) end

--- @param event "new_layer"
--- @param callback fun(e: Layer)
--- @return fun() unlisten
function LayerList:on(event, callback) end

--- @class Layer
--- @field namespace string
--- @field kind string
--- @field depth LayerDepth
--- @field output Option<Output>
--- @field position Point
--- @field size Size
--- @field requested_size Size
--- @field anchor LayerAnchor
--- @field margin LayerMargin
--- @field exclusive_zone integer
--- @field exclusive_edge Option<string>
--- @field keyboard_interactivity string
--- @field has_content boolean
local Layer = {}

--- @class Layer
--- @return nil
function Layer:close() end

--- @param event "first_content"
--- @param callback fun(e: Layer)
--- @return fun() unlisten
function Layer:on(event, callback) end

--- @param event "changed"
--- @param callback fun(e: Layer)
--- @return fun() unlisten
function Layer:on(event, callback) end

--- @param event "closed"
--- @param callback fun(e: Layer)
--- @return fun() unlisten
function Layer:on(event, callback) end

---@alias DrawableLayer "background"|"bottom"|"top"|"overlay"
---@alias TextAlign "left"|"center"|"right"
---@alias ImageFit "stretch"|"contain"|"cover"

--- A rectangle, a line of text, a PNG image or a picture of a window. It draws nothing by itself; it is drawn in each DrawableList it is in,
--- relative to that list's window, output or the desktop. Setting a field changes it everywhere it is drawn.
--- Fields marked Animated take a plain value or an Animated one and read back as Animated; nil clears an anchor.
--- Each axis takes at most two of left, right and width (top, bottom and height).
---@class Drawable
---@field kind "rect"|"text"|"image"|"window" read-only
---@field left AnimatedOr<integer>? offset from the parent's left edge
---@field top AnimatedOr<integer>?
---@field right AnimatedOr<integer>? offset from the parent's right edge; not in wm.drawables
---@field bottom AnimatedOr<integer>? not in wm.drawables
---@field width AnimatedOr<integer>? on text, the box the text is aligned in; on an image or window, nil means its own width
---@field height AnimatedOr<integer>? not on text; on an image or window, nil means its own height
---@field z integer higher is in front; equal z keeps list order, later in front. On a window, below 0 is behind the window's surface; in wm.drawables, behind all windows
---@field layer DrawableLayer? only used in an output's list; nil means "top"
---@field visible boolean
---@field fill AnimatedOr<string>? rect only, "#rrggbb[aa]"; nil for none
---@field radius AnimatedOr<integer> rect only, corner radius
---@field border_width AnimatedOr<integer> rect only, drawn inside the rectangle
---@field border_color AnimatedOr<string> rect only
---@field text string text only
---@field font Font text only; setting it replaces the whole font
---@field color AnimatedOr<string> text only
---@field max_width integer? text only; longer text is cut with an ellipsis, or wrapped with wrap = true
---@field wrap boolean text only; with max_width, break lines instead of cutting
---@field align TextAlign text only, where the text sits in its box
---@field path string image only; a PNG file, relative paths are from the config directory. Setting it loads the file, or errors naming the path
---@field fit ImageFit image and window; contain shows the whole image inside the box, cover fills the box and crops the rest
---@field window Window? window only; nil once the window has closed, while its last frame stays drawn
---@field popups boolean window only; draw the window's popups too, default false

---@class RectSpec
---@field left AnimatedOr<integer>?
---@field top AnimatedOr<integer>?
---@field right AnimatedOr<integer>?
---@field bottom AnimatedOr<integer>?
---@field width AnimatedOr<integer>?
---@field height AnimatedOr<integer>?
---@field z integer?
---@field layer DrawableLayer?
---@field visible boolean?
---@field fill AnimatedOr<string>?
---@field radius AnimatedOr<integer>?
---@field border_width AnimatedOr<integer>?
---@field border_color AnimatedOr<string>?

---@class TextSpec
---@field left AnimatedOr<integer>?
---@field top AnimatedOr<integer>?
---@field right AnimatedOr<integer>?
---@field bottom AnimatedOr<integer>?
---@field width AnimatedOr<integer>?
---@field z integer?
---@field layer DrawableLayer?
---@field visible boolean?
---@field text string?
---@field font Font?
---@field color AnimatedOr<string>?
---@field max_width integer?
---@field wrap boolean?
---@field align TextAlign?

---@class ImageSpec
---@field path string
---@field fit ImageFit?
---@field left AnimatedOr<integer>?
---@field top AnimatedOr<integer>?
---@field right AnimatedOr<integer>?
---@field bottom AnimatedOr<integer>?
---@field width AnimatedOr<integer>?
---@field height AnimatedOr<integer>?
---@field z integer?
---@field layer DrawableLayer?
---@field visible boolean?

---@class WindowPictureSpec
---@field window Window
---@field popups boolean?
---@field fit ImageFit?
---@field left AnimatedOr<integer>?
---@field top AnimatedOr<integer>?
---@field right AnimatedOr<integer>?
---@field bottom AnimatedOr<integer>?
---@field width AnimatedOr<integer>?
---@field height AnimatedOr<integer>?
---@field z integer?
---@field layer DrawableLayer?
---@field visible boolean?

---@class DrawableConstructors
Drawable = {}

---@param spec RectSpec?
---@return Drawable
function Drawable.rect(spec) end

---@param spec TextSpec?
---@return Drawable
function Drawable.text(spec) end

---@param spec ImageSpec
---@return Drawable
function Drawable.image(spec) end

--- A copy of a window's surfaces scaled into the box. It takes no input.
---@param spec WindowPictureSpec
---@return Drawable
function Drawable.window(spec) end

--- @class DrawableList : List<Drawable>
local DrawableList = {}

--- @class DrawableList
--- @param drawable Drawable
--- @return nil
function DrawableList:add(drawable) end

--- @class DrawableList
--- @param drawable Drawable
--- @return boolean
function DrawableList:remove(drawable) end

--- @class DrawableList
--- @return nil
function DrawableList:clear() end

---@class Font
---@field family string? a family name, or "sans-serif", "serif", "monospace"; the default is "sans-serif"
---@field file string? path of a font file, instead of a family
---@field size number? logical pixels, above 0 and at most 1024; the default is 14
---@field weight integer? 1 to 1000; the default is 400

---@class TextMetrics
---@field width number
---@field height number
---@field baseline number distance from the top to the baseline
---@field text string what would be drawn: line breaks turned into spaces, and cut with an ellipsis to max_width

---@class LayerAnchor
---@field top boolean
---@field bottom boolean
---@field left boolean
---@field right boolean

---@class LayerMargin
---@field top integer
---@field right integer
---@field bottom integer
---@field left integer

---@class ExitReport
---@field status integer? exit code, nil when the process was killed by a signal
---@field signal integer? the signal that killed the process
---@field timed_out boolean

---@class ProcessOptions
---@field env table<string, string>?
---@field cwd string?
---@field timeout number? milliseconds before the process gets SIGTERM, and SIGKILL a second later
---@field on_stdout fun(line: string)?
---@field on_stderr fun(line: string)?
---@field on_exit fun(report: ExitReport)?
---@field survives_reload boolean? keep the process running through a reload; its callbacks are dropped

Process = {}

--- Starts a process without waiting for it. Processes with an on_* callback are stopped on reload unless survives_reload is set.
---@param program string
---@param args string[]?
---@param options ProcessOptions?
---@return integer pid
function Process.spawn(program, args, options) end

--- Signals a process started with Process.spawn.
---@param pid integer
---@param signal "term"|"kill"|"int"|"hup"?
---@return boolean found
function Process.kill(pid, signal) end
