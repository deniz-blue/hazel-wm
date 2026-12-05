# Module tree

Where each file of `06a3ebf` went. Paths are under `src/`.

- One top-level module per thing: its state, protocol handlers and Lua API
- A thing's Lua API is `lua.rs` or `lua/`, its tests through Lua are `lua_tests.rs` or `lua_tests/`
- `backend/` and `ipc/` stay as they are
- Not in `docs/`, because everything there is published

## animation

- `core/animation/*` → `animation/*`
- `lua/api/anim.rs` → `animation/lua/mod.rs`
- `lua/api/anim_values.rs` → `animation/lua/values.rs`
- `lua/tests/anim.rs` → `animation/lua_tests.rs`

## geometry

- `lua/api/geometry/*` → `geometry/*`
- `lua/api/insets.rs` → `geometry/insets.rs`
- `lua/tests/{geometry,points,odd_arguments}.rs` → `geometry/lua_tests/`

## processes

- `core/processes/{mod,child_environment,lines,run}.rs` → `processes/`
- `lua/api/process.rs` → `processes/lua/mod.rs`
- `lua/api/process_observers.rs` → `processes/lua/observers.rs`

## session

- `core/session_lock.rs` → `session/lock.rs`
- `core/handlers/session_lock.rs` → `session/lock_protocol.rs`
- `core/handlers/idle.rs` → `session/idle.rs`
- `core/processes/session_environment.rs` → `session/environment.rs`
- `lua/api/session_lock.rs` → `session/lua.rs`

## clipboard

- `core/clipboard/*` → `clipboard/*`
- `core/handlers/{selection,data_device,data_control}.rs` → `clipboard/`
- `lua/api/clipboard.rs` → `clipboard/lua.rs`

## capture

- `core/capture/*` → `capture/*`
- `core/handlers/{screencopy,image_copy_capture}.rs` → `capture/`
- `core/screenshot.rs` → `capture/screenshot.rs`
- `wm:screenshot` in `lua/api/wm.rs` → `capture/lua.rs`
- `lua/tests/captures.rs` → `capture/lua_tests.rs`
- `backend/tty/rendering.rs` keeps the tty half

## stall_log

- `core/stall_log/*` → `stall_log/*`

## render (what an output draws each frame)

- `core/render.rs` → `render/elements.rs`, `Hazel::prepare_frame` and the frame callbacks → `render/frame.rs`
- `core/gles_backed.rs` → `render/gles_backed.rs`
- `core/blur/*` → `render/blur/*`
- `core/handlers/background_effect.rs` → `render/blur/background_effect.rs`
- `core/corner_cutout.{rs,frag}` → `render/corner_cutout.{rs,frag}`
- `core/backdrop.rs` → `render/backdrop.rs`
- `lua/api/backdrop_color.rs` → `render/lua.rs`
- `core/drawing/zoomed_element.rs` → `render/zoomed_element.rs`

## drawing (the drawables a compositor makes)

- `core/drawing/*` → `drawing/*`
- `lua/api/drawables.rs` → `drawing/lua/drawables.rs`
- `lua/api/drawable_fields/*` → `drawing/lua/drawable_fields/*`
- `lua/api/text.rs` → `drawing/lua/text.rs`
- `lua/api/color.rs` → `drawing/lua/color.rs`
- `lua/tests/{drawables,image_reloads}.rs` → `drawing/lua_tests/`

## output

- `core/output/*` → `output/*`
- `core/handlers/output.rs` → `output/wl_output.rs`
- `core/handlers/output_management/*` → `output/management/*`
- `core/handlers/output_power.rs` → `output/power.rs`
- `core/backend_post_init.rs` → `backend/outputs.rs`
- `lua/api/output/*` → `output/lua/*`
- `lua/tests/output_{properties,slides,zoom}.rs` → `output/lua_tests/{properties,slides,zoom}.rs`

## window

- `core/window/*` → `window/*`
- `core/popups.rs` → `window/popups.rs`
- `core/handlers/{xdg_shell,xdg_decoration,xdg_activation,xdg_foreign,system_bell,foreign_toplevel,foreign_toplevel_list}.rs` → `window/`
- `core/handlers/kde.rs` → `window/kde_decoration.rs`
- `lua/api/window/*` → `window/lua/*`
- `lua/tests/{size_configures,window_drags,xdg_foreign}.rs` → `window/lua_tests/`

## layers

- `core/handlers/layer_shell.rs` → `layers/layer_shell.rs`
- `core/layer_properties.rs` → `layers/properties.rs`
- `lua/api/layers.rs` → `layers/lua.rs`
- `lua/tests/layer_input.rs` → `layers/lua_tests.rs`

## pointer

- `core/input/pointer.rs` → `pointer/state.rs` and `pointer/absolute.rs`
- `core/input/pointer_events.rs` → `pointer/motion.rs`, `pointer/buttons.rs`, `pointer/scroll_delivery.rs`, `pointer/absolute.rs`
- `core/input/scroll.rs` → `pointer/scroll.rs`
- `core/input/gestures.rs` → `pointer/gestures.rs`
- `core/input/pointer_grab.rs` → `pointer/grab.rs`
- `core/input/pointer_constraints.rs` and `core/handlers/pointer_constraints.rs` → `pointer/constraints.rs`
- `core/input/surface_under.rs` → `pointer/surface_under.rs`
- `core/input/cursor.rs` → `pointer/cursor/images.rs`
- `core/cursor_rendering.rs` → `pointer/cursor/elements.rs`
- `core/input/pointer_surfaces.rs` → `pointer/cursor/surfaces.rs`
- `core/handlers/dnd_grab.rs` → `pointer/drag_and_drop.rs`
- `core/handlers/pointer_gestures.rs` is empty and goes
- `lua/api/input/pointer.rs` → `pointer/lua/mod.rs`
- `lua/api/input/{constraints,gestures}.rs` → `pointer/lua/`
- `lua/api/input/cursor.rs` → `pointer/cursor/lua.rs`
- `MouseButton` in `lua/api/input/sym.rs` → `pointer/lua/mouse_button.rs`
- `lua/tests/pointer_constraints.rs` → `pointer/lua_tests.rs`

## keyboard

- `core/input/keyboard_events.rs` → `keyboard/keys.rs`
- `core/focus.rs` → `keyboard/focus.rs`, its surface lookups, `window_for_toplevel` and `client_of` → `surface/lookups.rs`
- `core/input/keyboard_leds.rs` → `keyboard/leds.rs`
- `core/input/lock_keys.rs` → `keyboard/lock_keys.rs`
- layout and repeat settings in `core/input/devices.rs` → `keyboard/settings.rs`
- `core/handlers/{shortcuts_inhibit,input_method}.rs` → `keyboard/`
- `lua/api/input/keyboard.rs` → `keyboard/lua/mod.rs`
- `lua/api/input/shortcuts.rs` → `keyboard/lua/shortcuts.rs`
- `Keysym` in `lua/api/input/sym.rs` → `keyboard/lua/keysym.rs`
- `lua/tests/lock_keys.rs` → `keyboard/lua_tests.rs`

## input (devices and seats)

- `core/input/mod.rs` → `input/mod.rs`
- `core/input/devices.rs` → `input/devices.rs`
- `core/input/device_events.rs` → `input/device_registry.rs`
- `core/input/seats.rs` → `input/seats.rs`
- `core/handlers/seat.rs` → `input/seat_protocol.rs`
- `core/input/virtual_devices/*` → `input/virtual_devices/*`, `keyboard_events.rs` → `keyboard_requests.rs`, `pointer_events.rs` → `pointer_requests.rs`
- `core/handlers/virtual_keyboard.rs` → `input/virtual_devices/keyboard_protocol.rs`
- `core/handlers/virtual_pointer.rs` → `input/virtual_devices/pointer_protocol.rs`
- `core/client_program.rs` → `input/virtual_devices/client_program.rs`
- `lua/api/input/{mod,events,seats,devices}.rs` → `input/lua/`
- `lua/api/input/virtual_device_request.rs` → `input/virtual_devices/lua.rs`
- `lua/tests/{synthetic_input,buttons_and_keys,event_pressed}.rs` → `input/lua_tests/`
- `lua/tests/virtual_input/*` → `input/virtual_devices/lua_tests/`

## surface (client surfaces)

- `core/handlers/compositor.rs` → `surface/wl_compositor.rs`
- `core/client_state.rs` → `surface/client_state.rs`
- `core/commit_barriers/*` → `surface/commit_barriers/*`
- `core/presentation/*` → `surface/presentation/*`
- `core/shown_on_output.rs` → `surface/shown_on_output.rs`
- `core/handlers/{shm,dmabuf,fractional_scale}.rs` → `surface/`

## lua (runtime)

- `core/lua_loading.rs` → `lua/reload.rs`
- `core/lua_errors.rs` → `lua/errors.rs`
- `lua/api/wm.rs` → `lua/wm.rs`
- `lua/api/timers.rs` → `lua/timers/mod.rs`, `lua/timers.rs` → `lua/timers/schedule.rs`
- `lua/api/{list,readonly_list,name_set}.rs` → `lua/collections/`
- `lua/api/{metamethods,field_setter,unknown_fields}.rs` → `lua/userdata/`
- `lua/api/{named_values,option_tables}.rs` → `lua/`
- `lua/ext.rs` → `lua/conversions.rs`
- `lua/api/globals.rs` is empty and goes
- `Session` and `HANDLES` in `lua/tests/object_data.rs` → `lua/tests/session.rs`
- `lua/tests/{example_compositor,ids,layouts,object_data}.rs` stay

## compositor (the whole state)

- `core/mod.rs` → `compositor/mod.rs`
- `core/compositor.rs` → `compositor/state.rs`
- `core/protocol_states.rs` → `compositor/protocol_states.rs`
- `core/handlers/mod.rs`: `delegate_dispatch2!` → `compositor/protocol_states.rs`, `VirtualDeviceResource` → `input/virtual_devices/mod.rs`
- `core/event_loop_turn.rs` → `compositor/event_loop.rs`
- `core/headless_session.rs` → `compositor/headless_session.rs`

## Loose files

- `core/fd_transfer.rs` → `fd_transfer.rs`
- `core/locking.rs` → `locking.rs`
