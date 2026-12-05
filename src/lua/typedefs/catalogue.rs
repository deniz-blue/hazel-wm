use mlua::UserData;

use crate::{
    animation::lua::{LuaAnimated, SPRING_OPTIONS},
    core::input::{
        cursor::CursorShape,
        devices::{CAPABILITY_NAMES, InputCapabilities},
    },
    lua::{
        api::{
            clipboard::{ClipboardOffer, SeatClipboard},
            color::LuaColor,
            drawable_fields::{DRAWABLE_LAYERS, FONT, IMAGE_FITS, TEXT_ALIGNS_X, TEXT_ALIGNS_Y},
            drawables::{DrawableList, LuaDrawableImage, LuaDrawableRect, LuaDrawableText, LuaDrawableWindow, drawable_base_class, drawable_spec_classes},
            geometry::{LuaPoint, LuaRect, LuaSize},
            input::{
                Input,
                constraints::PointerConstraint,
                cursor::Cursor,
                devices::{InputDeviceList, LuaInputDevice},
                gestures::{GESTURE_KINDS, GESTURE_PHASES, PointerGestureEvent},
                keyboard::{KeyEvent, Keyboard, KeysymSet, LOCK_KEY_NAMES, LockKeys, MODIFIER_NAMES, Modifiers},
                pointer::{MouseButtonSet, Pointer, PointerButtonEvent, PointerMoveEvent, PointerScrollEvent},
                seats::{Seat, SeatList},
                shortcuts::ShortcutsInhibitor,
                sym::{LuaKeysym, LuaMouseButton},
                virtual_device_request::VirtualDeviceRequest,
            },
            insets::LuaInsets,
            layers::{LAYER_ANCHOR, Layer, LayerList},
            list::{list_class, list_method_signatures},
            name_set::{set_base_class, set_method_signatures},
            named_values::names,
            output::{
                Output, OutputList,
                modes::{OUTPUT_MODE, TRANSFORMS},
            },
            process::{EXIT_REPORT, LuaProcess, PROCESS_OPTIONS},
            readonly_list::readonly_list_base_class,
            session_lock::{LockSurface, SessionLock},
            text::TEXT_METRICS,
            timers::Timer,
            window::{
                Window, WindowList,
                requests::WindowDragRequest,
                states::{WINDOW_STATES, WindowStates},
                window_box::WindowBox,
            },
            wm::Wm,
        },
        instruction_budget::OVERRUN_INFO,
        typedefs::{
            TableShape,
            descriptions::Description,
            luals::{AliasTypedef, ClassTypedef},
            member_recorder::{RegisteredMembers, members_of},
        },
    },
};

pub struct UserdataClass {
    pub name: &'static str,
    pub members: fn() -> (RegisteredMembers, Vec<Description>),
}

pub enum Typedef {
    Userdata(UserdataClass),
    Class(ClassTypedef),
    Alias(AliasTypedef),
}

fn userdata<T: UserData>(name: &'static str) -> Typedef {
    Typedef::Userdata(UserdataClass { name, members: members_of::<T> })
}

fn shape(shape: &TableShape) -> Typedef {
    Typedef::Class(ClassTypedef {
        name: shape.name.to_owned(),
        description: shape.description,
        fields: shape.fields.iter().map(|field| (*field).to_owned()).collect(),
        ..Default::default()
    })
}

fn alias(name: &'static str, lua_type: impl Into<String>) -> Typedef {
    Typedef::Alias(AliasTypedef { name, lua_type: lua_type.into(), description: None })
}

fn described_alias(name: &'static str, lua_type: impl Into<String>, description: &'static str) -> Typedef {
    Typedef::Alias(AliasTypedef { name, lua_type: lua_type.into(), description: Some(description) })
}

fn quoted_union<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names.into_iter().map(|name| format!("{name:?}")).collect::<Vec<_>>().join("|")
}

pub fn catalogue() -> Vec<Typedef> {
    let mut typedefs = vec![
        alias("AnimatableValue", "number|Point|Size|Rect|Insets|Color|string"),
        alias("AnimatedOr<T>", "T|Animated"),
        alias("FocusTarget", "Window|Layer"),
        described_alias(
            "CornerRadius",
            "AnimatedOr<number>|AnimatedOr<number>[]",
            "One value, or four in CSS order: top-left, top-right, bottom-right, bottom-left.",
        ),
        described_alias("SplitAxis", quoted_union(["horizontal", "vertical"]), "horizontal puts the two parts side by side, vertical one above the other."),
        alias("PointerScrollSource", quoted_union(["wheel", "finger", "continuous"])),
        alias("OutputTransform", quoted_union(names(&TRANSFORMS))),
        alias("LayerDepth", quoted_union(["background", "bottom", "top", "overlay"])),
        alias("WindowDecoration", quoted_union(["server", "client", "none"])),
        alias("WindowState", quoted_union(names(&WINDOW_STATES))),
        alias("CursorShapeName", quoted_union(CursorShape::all().map(CursorShape::name))),
        alias("GestureKind", quoted_union(names(&GESTURE_KINDS))),
        alias("GesturePhase", quoted_union(names(&GESTURE_PHASES))),
        alias("InputCapability", quoted_union(CAPABILITY_NAMES)),
        alias("ModifierName", quoted_union(MODIFIER_NAMES)),
        alias("LockKeyName", quoted_union(LOCK_KEY_NAMES)),
        alias("ResizeEdges", quoted_union(["top", "bottom", "left", "right", "top_left", "top_right", "bottom_left", "bottom_right", "none"])),
        userdata::<LuaPoint>("Point"),
        userdata::<LuaSize>("Size"),
        userdata::<LuaRect>("Rect"),
        userdata::<LuaInsets>("Insets"),
        userdata::<LuaColor>("Color"),
        userdata::<Wm>("Wm"),
        shape(&OVERRUN_INFO),
        userdata::<Timer>("Timer"),
        Typedef::Class(readonly_list_base_class()),
        Typedef::Class(list_class()),
        Typedef::Class(set_base_class()),
        shape(&TEXT_METRICS),
        shape(&FONT),
        userdata::<LuaAnimated>("Animated"),
        shape(&SPRING_OPTIONS),
        userdata::<Input>("Input"),
        userdata::<SeatList>("SeatList"),
        userdata::<InputDeviceList>("InputDeviceList"),
        userdata::<LuaInputDevice>("InputDevice"),
        userdata::<InputCapabilities>("InputCapabilities"),
        userdata::<ShortcutsInhibitor>("ShortcutsInhibitor"),
        userdata::<VirtualDeviceRequest>("VirtualDeviceRequest"),
        userdata::<OutputList>("OutputList"),
        userdata::<SeatClipboard>("SeatClipboard"),
        userdata::<SessionLock>("SessionLock"),
        userdata::<LockSurface>("LockSurface"),
        userdata::<ClipboardOffer>("ClipboardOffer"),
        userdata::<Seat>("Seat"),
        userdata::<Pointer>("Pointer"),
        userdata::<LuaMouseButton>("MouseButton"),
        userdata::<PointerButtonEvent>("PointerButtonEvent"),
        userdata::<PointerMoveEvent>("PointerMoveEvent"),
        userdata::<PointerScrollEvent>("PointerScrollEvent"),
        userdata::<Cursor>("Cursor"),
        userdata::<PointerGestureEvent>("PointerGestureEvent"),
        userdata::<PointerConstraint>("PointerConstraint"),
        userdata::<LuaKeysym>("Keysym"),
        userdata::<Keyboard>("Keyboard"),
        userdata::<KeyEvent>("KeyEvent"),
        userdata::<Modifiers>("Modifiers"),
        userdata::<LockKeys>("LockKeys"),
        userdata::<KeysymSet>("KeysymSet"),
        userdata::<MouseButtonSet>("MouseButtonSet"),
        shape(&OUTPUT_MODE),
        userdata::<Output>("Output"),
        userdata::<WindowList>("WindowList"),
        userdata::<Window>("Window"),
        userdata::<WindowBox>("WindowBox"),
        userdata::<WindowStates>("WindowStates"),
        userdata::<WindowDragRequest>("WindowDragRequest"),
        userdata::<LayerList>("LayerList"),
        userdata::<Layer>("Layer"),
        shape(&LAYER_ANCHOR),
        alias("DrawableLayer", quoted_union(names(&DRAWABLE_LAYERS))),
        alias("TextAlignX", quoted_union(names(&TEXT_ALIGNS_X))),
        alias("TextAlignY", quoted_union(names(&TEXT_ALIGNS_Y))),
        alias("ImageFit", quoted_union(names(&IMAGE_FITS))),
        Typedef::Class(drawable_base_class()),
        userdata::<LuaDrawableRect>("DrawableRect"),
        userdata::<LuaDrawableText>("DrawableText"),
        userdata::<LuaDrawableImage>("DrawableImage"),
        userdata::<LuaDrawableWindow>("DrawableWindow"),
    ];
    typedefs.extend(drawable_spec_classes().into_iter().map(Typedef::Class));
    typedefs.extend([userdata::<DrawableList>("DrawableList"), userdata::<LuaProcess>("Process"), shape(&EXIT_REPORT), shape(&PROCESS_OPTIONS)]);
    typedefs
}

pub fn base_classes() -> Vec<ClassTypedef> {
    vec![readonly_list_base_class(), set_base_class(), drawable_base_class()]
}

pub fn userdata_class_typedef(class: &UserdataClass, constructors: Vec<&'static str>) -> ClassTypedef {
    let (_, descriptions) = (class.members)();
    let mut typedef = ClassTypedef { name: class.name.to_owned(), constructors, ..Default::default() };
    for description in descriptions {
        match description {
            Description::Field(field) => typedef.fields.push(field),
            Description::Method(signatures) => typedef.methods.push(signatures.into_iter().map(str::to_owned).collect()),
            Description::Operator(signatures) => typedef.operators.extend(signatures),
            Description::Events(events) => typedef.events = Some(events),
            Description::Parent(parent) => {
                if let Some(item_type) = parent.strip_prefix("ReadonlyList<").and_then(|rest| rest.strip_suffix('>')) {
                    typedef.methods.extend(list_method_signatures(item_type, item_type));
                    typedef.integer_index_type = Some(format!("{item_type}?"));
                }
                if let Some(name_type) = parent.strip_prefix("Set<").and_then(|rest| rest.strip_suffix('>')) {
                    typedef.methods.extend(set_method_signatures(name_type));
                }
                typedef.parent = Some(parent);
            }
            Description::Global { .. } | Description::GlobalFunction { .. } | Description::Constructor { .. } => {}
        }
    }
    typedef
}
