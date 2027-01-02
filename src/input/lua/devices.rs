use mlua::UserData;

use crate::{
    compositor::{GlobalHazel, Hazel},
    input::{
        devices::{CAPABILITY_NAMES, DeviceSettings, InputCapabilities, InputDevice},
        lua::seats::Seat as LuaSeat,
    },
    keyboard::settings::{KeyboardSettings, check_key_repeat, check_keyboard_layout},
    lua::{
        collections::{
            name_set::{add_set_fields, add_set_methods},
            readonly_list::add_readonly_list_methods,
        },
        event_handler::{Listened, ListenersById},
        event_list::EventList,
        object_data::{DataOwner, add_data_field},
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{
            field_setter::add_field_setter,
            metamethods::{add_equality_by_value, add_text_metamethods},
            unknown_fields::add_unknown_field_errors,
        },
    },
    output::lua::Output as LuaOutput,
};

pub const INPUT_DEVICE_EVENTS: EventList = EventList::only(&["removed(device: InputDevice)"]);

impl Listened for LuaInputDevice {
    const KIND: &'static str = "input device";
    const EVENTS: EventList = INPUT_DEVICE_EVENTS;
}

pub type InputDeviceListeners = ListenersById<LuaInputDevice>;

impl Hazel {
    pub fn close_input_device_in_lua(&mut self, device: InputDevice) {
        let id = device.id;
        self.compositor.just_removed_input_device = Some(device);
        self.drop_object_data_after(&DataOwner::InputDevice(id), || {
            let lua = &self.lua.lua;
            if let Ok(listeners) = InputDeviceListeners::of(lua) {
                let _ = listeners.emit(lua, id, "removed", (), LuaInputDevice(id));
                listeners.forget(id);
            }
        });
        self.compositor.just_removed_input_device = None;
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct LuaInputDevice(pub u64);

impl LuaInputDevice {
    fn read<R>(&self, read: impl FnOnce(&InputDevice) -> R) -> mlua::Result<R> {
        GlobalHazel::try_with(|hazel| {
            hazel.compositor.readable_input_device(self.0).map(read).ok_or_else(|| mlua::Error::external(format!("the input device {} was unplugged", self.0)))
        })
    }

    fn settings(&self) -> mlua::Result<DeviceSettings> {
        self.read(InputDevice::settings)
    }

    fn change(&self, change: impl FnOnce(&mut DeviceSettings) -> Result<(), String>) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| hazel.change_device_settings(self.0, change).map_err(mlua::Error::external))
    }

    fn change_keyboard(&self, setting: &str, change: impl FnOnce(&mut KeyboardSettings)) -> mlua::Result<()> {
        self.change(|settings| {
            let keyboard = settings.keyboard.as_mut().ok_or_else(|| format!("this device is not a keyboard and has no {setting}"))?;
            change(keyboard);
            Ok(())
        })
    }

    fn assign_output(&self, output: Option<LuaOutput>) -> mlua::Result<()> {
        let name = match output {
            Some(output) => Some(output.0.upgrade().ok_or_else(|| mlua::Error::external("that output was removed"))?.name()),
            None => None,
        };
        if !self.read(|device| device.capabilities.has("touch"))? {
            return Err(mlua::Error::external("this device is not a touchscreen and has no output"));
        }
        self.change(|settings| {
            settings.output = name;
            Ok(())
        })
    }

    fn change_pointer_switch(&self, setting: &str, enabled: bool, switch: fn(&mut DeviceSettings) -> &mut Option<bool>) -> mlua::Result<()> {
        self.change(|settings| {
            let current = switch(settings).as_mut().ok_or_else(|| format!("this device has no {setting} setting"))?;
            *current = enabled;
            Ok(())
        })
    }
}

impl UserData for LuaInputDevice {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        add_data_field(fields, "data: table # kept through reloads; nil once the device is gone", |this: &Self| DataOwner::InputDevice(this.0));
        fields.add_typed_field("seat: Seat?", |_, this| {
            let seat_name = this.settings()?.seat;
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.seats.get(&seat_name).cloned().map(LuaSeat)))
        });
        fields.add_typed_field("id: integer", |_, this| Ok(this.0));
        fields.add_typed_field("name: string", |_, this| this.read(|device| device.name.clone()));
        fields.add_typed_field("created_by: string? # the program that made a virtual device; nil for hardware", |_, this| {
            this.read(|device| device.created_by.clone())
        });
        fields.add_typed_field("capabilities: InputCapabilities", |_, this| this.read(|device| device.capabilities.clone()));

        fields.add_typed_field("keyboard_layout: string?", |_, this| Ok(this.settings()?.keyboard.map(|keyboard| keyboard.layout)));
        add_field_setter(fields, "keyboard_layout", |_, this, layout: String| {
            check_keyboard_layout(&layout).map_err(mlua::Error::external)?;
            this.change_keyboard("keyboard_layout", |keyboard| keyboard.layout = layout)
        });
        fields.add_typed_field("key_repeat_rate: integer?", |_, this| Ok(this.settings()?.keyboard.map(|keyboard| keyboard.repeat.rate)));
        add_field_setter(fields, "key_repeat_rate", |_, this, rate: i32| {
            let rate = check_key_repeat("key_repeat_rate", rate).map_err(mlua::Error::external)?;
            this.change_keyboard("key_repeat_rate", |keyboard| keyboard.repeat.rate = rate)
        });
        fields.add_typed_field("key_repeat_delay: integer?", |_, this| Ok(this.settings()?.keyboard.map(|keyboard| keyboard.repeat.delay)));
        add_field_setter(fields, "key_repeat_delay", |_, this, delay: i32| {
            let delay = check_key_repeat("key_repeat_delay", delay).map_err(mlua::Error::external)?;
            this.change_keyboard("key_repeat_delay", |keyboard| keyboard.repeat.delay = delay)
        });

        fields.add_typed_field("output: Output? # the monitor a touchscreen belongs to; nil leaves the choice to Hazel", |_, this| {
            let Some(name) = this.settings()?.output else { return Ok(None) };
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.space.outputs().find(|output| output.name() == name).map(LuaOutput::new)))
        });
        add_field_setter(fields, "output", |_, this, output: Option<LuaOutput>| this.assign_output(output));
        fields.add_typed_field("tap_to_click: boolean?", |_, this| Ok(this.settings()?.tap_to_click));
        add_field_setter(fields, "tap_to_click", |_, this, enabled: bool| {
            this.change_pointer_switch("tap_to_click", enabled, |settings| &mut settings.tap_to_click)
        });
        fields.add_typed_field("natural_scroll: boolean?", |_, this| Ok(this.settings()?.natural_scroll));
        add_field_setter(fields, "natural_scroll", |_, this, enabled: bool| {
            this.change_pointer_switch("natural_scroll", enabled, |settings| &mut settings.natural_scroll)
        });
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "InputDevice");
        add_text_metamethods(methods, |_, this| Ok(format!("InputDevice({})", this.read(|device| device.name.clone()).unwrap_or_else(|_| "gone".to_owned()))));
        add_equality_by_value(methods);
        methods.add_events(INPUT_DEVICE_EVENTS, |lua, this, event_name, handler| {
            let id = this.read(|device| device.id)?;
            InputDeviceListeners::of(lua)?.listen(lua, id, event_name, handler)
        });
        methods.add_typed_method("set_seat(name: string)", |_, this, name: String| {
            if name.is_empty() {
                return Err(mlua::Error::external("a seat name cannot be empty"));
            }
            this.change(|settings| {
                settings.seat = name;
                Ok(())
            })
        });
    }
}

impl UserData for InputCapabilities {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        add_set_fields(fields, CAPABILITY_NAMES, Self::has);
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "InputCapabilities");
        add_set_methods(methods, "InputCapability", |this| this.list().into_iter().map(str::to_owned).collect());
    }
}

#[derive(Default)]
pub struct InputDeviceList;

impl UserData for InputDeviceList {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_readonly_list_methods(methods, "InputDevice", |_| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.input_devices.iter().map(|device| LuaInputDevice(device.id)).collect()))
        });
        methods.add_typed_method("id(id: integer): InputDevice?", |_, _, id: u64| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.input_device(id).map(|device| LuaInputDevice(device.id))))
        });
    }
}
