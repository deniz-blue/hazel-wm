use crate::lua::api::wm_input_events::{InputEvent, PreventableDefault, add_input_event_fields, add_input_event_methods};
use crate::lua::api::unknown_fields::add_unknown_field_errors;

use mlua::UserData;
use smithay::{
    backend::input::{AxisSource, ButtonState},
    input::{
        keyboard::ModifiersState,
        pointer::{ButtonEvent, MotionEvent, PointerHandle, RelativeMotionEvent},
    },
    utils::{Logical, Point, Serial},
};

use crate::{
    core::{
        GlobalHazel, Hazel,
        input::{pointer_grab::holds_exclusive_grab, scroll::Scroll},
    },
    lua::api::{
        wm_input_cursor::Cursor,
        wm_input_gestures::parse_gesture,
        geometry::LuaPoint,
        wm_input_seats::Seat as LuaSeat,
        wm_input_sym::LuaMouseButton,
        wm_windows::Window as LuaWindow,
    },
    lua::typedefs::typed_registration::{TypedFields, TypedMethods},
};

pub struct Pointer(pub PointerHandle<Hazel>);

impl Pointer {
    pub fn position(&self) -> Result<LuaPoint<f64, Logical>, mlua::Error> {
        Ok(LuaPoint(self.0.current_location()))
    }

    pub fn buttons(&self) -> Result<Vec<u32>, mlua::Error> {
        GlobalHazel::try_with(|hazel| {
            Ok(hazel
                .compositor
                .pointers
                .get(&self.0)
                .map(|s| s.pressed_buttons.clone())
                .unwrap_or_default())
        })
    }
}

impl UserData for Pointer {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("cursor: Cursor", |_, this| Ok(Cursor(this.0.clone())));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Pointer");
        methods.add_typed_method("position(): Point", |_, this, (): ()| this.position());
        methods.add_typed_method("buttons(): integer[]", |_, this, (): ()| this.buttons());
        methods.add_typed_method("window_under(): Window?", |_, this, (): ()| {
            GlobalHazel::with(|hazel| {
                hazel
                    .compositor
                    .window_under(this.0.current_location())
                    .map(LuaWindow)
            })
        });
        methods.add_typed_method("move(point: Point)", |_, this, position: LuaPoint<f64, _>| {
            GlobalHazel::try_with(|hazel| {
                hazel
                    .move_pointer(&this.0, position.0, 0)
                    .map_err(|e| mlua::Error::external(e.to_string()))
            })
        });

        methods.add_typed_method(
            "button(button: MouseButton|integer, state: PressState)",
            |_, this, (button, state): (LuaMouseButton, String)| {
                let state = match state.as_str() {
                    "Pressed" | "pressed" => ButtonState::Pressed,
                    "Released" | "released" => ButtonState::Released,
                    other => {
                        return Err(mlua::Error::external(format!(
                            "button state must be \"pressed\" or \"released\", got {other:?}"
                        )));
                    }
                };
                GlobalHazel::try_with(|hazel| {
                    hazel
                        .press_pointer_button(&this.0, None, button.0, state, 0)
                        .map_err(|e| mlua::Error::external(e.to_string()))
                })
            },
        );

        methods.add_typed_method(
            "scroll(horizontal: number, vertical: number, source: PointerScrollSource?)",
            |_, this, (horizontal, vertical, source): (f64, f64, Option<String>)| {
                let scroll = match source.as_deref().unwrap_or("wheel") {
                    "wheel" => Scroll::wheel_notches(horizontal, vertical),
                    "finger" => Scroll::pixels(AxisSource::Finger, horizontal, vertical),
                    "continuous" => Scroll::pixels(AxisSource::Continuous, horizontal, vertical),
                    other => {
                        return Err(mlua::Error::external(format!(
                            "scroll source must be \"wheel\", \"finger\" or \"continuous\", got {other:?}"
                        )));
                    }
                };
                GlobalHazel::try_with(|hazel| {
                    hazel.send_scroll(&this.0, None, scroll, 0).map_err(|error| mlua::Error::external(error.to_string()))?;
                    Ok(())
                })
            },
        );

        methods.add_typed_method(
            "gesture(kind: GestureKind, phase: GesturePhase, options: { fingers: integer?, delta: Point?, scale: number?, rotation: number?, cancelled: boolean? }?)",
            |_, this, (kind, phase, options): (String, String, Option<mlua::Table>)| {
                let gesture = parse_gesture(&kind, &phase, options)?;
                GlobalHazel::try_with(|hazel| {
                    hazel.send_gesture(&this.0, None, gesture, 0).map_err(mlua::Error::external)
                })
            },
        );

        methods.add_typed_method("grab()", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                hazel.grab_pointer_exclusively(&this.0);
                Ok(())
            })
        });

        methods.add_typed_method("ungrab()", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                hazel.release_pointer_grab(&this.0);
                Ok(())
            })
        });

        methods.add_typed_method("grabbed(): boolean", |_, this, (): ()| Ok(holds_exclusive_grab(&this.0)));

        methods.add_typed_method("seat(): Seat?", |_, this, (): ()| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .seats
                    .values()
                    .find(|seat| seat.get_pointer().is_some_and(|p| p == this.0))
                    .map(|s| LuaSeat(s.clone())))
            })
        });
    }
}

#[derive(Clone)]
pub struct PointerButtonEvent {
    pub device: Option<String>,
    pub serial: Serial,
    pub utime: u64,
    pub button: u32,
    pub state: ButtonState,
    pub pointer: PointerHandle<Hazel>,
    pub modifiers: ModifiersState,
    pub default_action: PreventableDefault,
}

impl PointerButtonEvent {
    pub const EVENT_NAME: &str = "pointer_button";

    pub const FORWARDED_EVENT_NAME: &str = "pointer_button_forwarded";

    pub fn button_event(&self) -> ButtonEvent {
        ButtonEvent {
            serial: self.serial,
            time: (self.utime / 1000) as u32,
            button: self.button,
            state: self.state,
        }
    }
}

impl InputEvent for PointerButtonEvent {
    const TYPE_NAME: &'static str = "PointerButtonEvent";

    fn modifiers(&self) -> ModifiersState {
        self.modifiers
    }

    fn default_action(&self) -> &PreventableDefault {
        &self.default_action
    }

    fn device_id(&self) -> Option<&str> {
        self.device.as_deref()
    }
}

impl UserData for PointerButtonEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("button: MouseButton", |_, this| Ok(LuaMouseButton(this.button)));
        fields.add_typed_field("state: \"Pressed\"|\"Released\"", |_, this| Ok(format!("{:?}", this.state)));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(Pointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

#[derive(Clone)]
pub struct PointerScrollEvent {
    pub device: Option<String>,
    pub scroll: Scroll,
    pub pointer: PointerHandle<Hazel>,
    pub modifiers: ModifiersState,
    pub default_action: PreventableDefault,
}

impl PointerScrollEvent {
    pub const EVENT_NAME: &str = "pointer_scroll";
}

impl InputEvent for PointerScrollEvent {
    const TYPE_NAME: &'static str = "PointerScrollEvent";

    fn modifiers(&self) -> ModifiersState {
        self.modifiers
    }

    fn default_action(&self) -> &PreventableDefault {
        &self.default_action
    }

    fn device_id(&self) -> Option<&str> {
        self.device.as_deref()
    }
}

impl UserData for PointerScrollEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("delta: Point", |_, this| Ok(LuaPoint(Point::<f64, Logical>::from(this.scroll.pixel_amounts()))));
        fields.add_typed_field("source: PointerScrollSource", |_, this| Ok(this.scroll.source_name()));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(Pointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}

#[derive(Clone)]
pub struct PointerMoveEvent {
    pub device: Option<String>,
    pub delta: Point<f64, Logical>,
    pub delta_unaccel: Point<f64, Logical>,
    pub position: Point<f64, Logical>,
    pub output_position: Option<Point<f64, Logical>>,
    pub pointer: PointerHandle<Hazel>,
    pub utime: u64,
    pub modifiers: ModifiersState,
    pub default_action: PreventableDefault,
    pub serial: Serial,
}

impl PointerMoveEvent {
    pub const EVENT_NAME: &str = "pointer_move";

    pub fn time_msec(&self) -> u32 {
        (self.utime / 1000) as u32
    }

    pub fn motion(&self) -> MotionEvent {
        MotionEvent {
            location: self.position,
            serial: self.serial,
            time: self.time_msec(),
        }
    }

    pub fn relative_motion(&self) -> RelativeMotionEvent {
        RelativeMotionEvent {
            delta: self.delta,
            delta_unaccel: self.delta_unaccel,
            utime: self.utime,
        }
    }
}

impl InputEvent for PointerMoveEvent {
    const TYPE_NAME: &'static str = "PointerMoveEvent";

    fn modifiers(&self) -> ModifiersState {
        self.modifiers
    }

    fn default_action(&self) -> &PreventableDefault {
        &self.default_action
    }

    fn device_id(&self) -> Option<&str> {
        self.device.as_deref()
    }
}

impl UserData for PointerMoveEvent {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("delta: Point", |_, this| Ok(LuaPoint(this.delta)));
        fields.add_typed_field("delta_unaccel: Point", |_, this| Ok(LuaPoint(this.delta_unaccel)));
        fields.add_typed_field("position: Point", |_, this| Ok(LuaPoint(this.position)));
        fields.add_typed_field("output_position: Point?", |_, this| Ok(this.output_position.map(LuaPoint)));
        fields.add_typed_field("pointer: Pointer", |_, this| Ok(Pointer(this.pointer.clone())));
        add_input_event_fields(fields);
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_input_event_methods(methods);
    }
}
