use mlua::UserData;

use crate::{
    core::{
        GlobalHazel,
        input::devices::{CAPABILITY_NAMES, DeviceSettings, InputCapabilities, InputDevice, KeyboardSettings, check_key_repeat, check_keyboard_layout},
    },
    lua::{
        api::{
            field_setter::add_field_setter,
            input::seats::Seat as LuaSeat,
            list::add_list_methods,
            metamethods::{add_equality_by_value, add_text_metamethods},
            name_set::{add_set_fields, add_set_methods},
            unknown_fields::add_unknown_field_errors,
        },
        object_data::{DataOwner, add_data_field},
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

#[derive(Clone, PartialEq, Eq)]
pub struct LuaInputDevice(pub String);

impl LuaInputDevice {
    fn read<R>(&self, read: impl FnOnce(&InputDevice) -> R) -> mlua::Result<R> {
        GlobalHazel::try_with(|hazel| {
            hazel.compositor.input_device(&self.0).map(read).ok_or_else(|| mlua::Error::external(format!("the input device {} was unplugged", self.0)))
        })
    }

    fn settings(&self) -> mlua::Result<DeviceSettings> {
        self.read(InputDevice::settings)
    }

    fn change(&self, change: impl FnOnce(&mut DeviceSettings) -> Result<(), String>) -> mlua::Result<()> {
        GlobalHazel::try_with(|hazel| hazel.change_device_settings(&self.0, change).map_err(mlua::Error::external))
    }

    fn change_keyboard(&self, setting: &str, change: impl FnOnce(&mut KeyboardSettings)) -> mlua::Result<()> {
        self.change(|settings| {
            let keyboard = settings.keyboard.as_mut().ok_or_else(|| format!("this device is not a keyboard and has no {setting}"))?;
            change(keyboard);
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
        add_data_field(fields, "data: table # kept through reloads; nil once the device is gone", |this: &Self| DataOwner::InputDevice(this.0.clone()));
        fields.add_typed_field("seat: Seat?", |_, this| {
            let seat_name = this.settings()?.seat;
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.seats.get(&seat_name).cloned().map(LuaSeat)))
        });
        fields.add_typed_field("name: string", |_, this| this.read(|device| device.name.clone()));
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
        add_set_fields(fields, CAPABILITY_NAMES, InputCapabilities::has);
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
        add_unknown_field_errors(methods, "InputDeviceList");
        add_list_methods(methods, "InputDevice", |_| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.input_devices.iter().map(|device| LuaInputDevice(device.id.clone())).collect()))
        });
    }
}
