use mlua::UserData;

use crate::{
    compositor::GlobalHazel,
    input::{devices::InputCapabilities, lua::events::PreventableDefault},
    lua::{
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
};

#[derive(Clone)]
pub struct VirtualDeviceRequest {
    virtual_device: u64,
    created_by: String,
    capability: &'static str,
    pub default_action: PreventableDefault,
}

impl VirtualDeviceRequest {
    pub const EVENT_NAME: &str = "virtual_device_request";

    pub fn new(virtual_device: u64, created_by: String, capability: &'static str) -> Self {
        Self { virtual_device, created_by, capability, default_action: PreventableDefault::default() }
    }
}

impl UserData for VirtualDeviceRequest {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("created_by: string # the program asking", |_, this| Ok(this.created_by.clone()));
        fields.add_typed_field("capabilities: InputCapabilities", |_, this| Ok(InputCapabilities::from_names(&[this.capability])));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "VirtualDeviceRequest");
        add_text_metamethods(methods, |_, this| Ok(format!("VirtualDeviceRequest({} virtual {})", this.created_by, this.capability)));
        methods.add_typed_method("prevent_default() # Hazel does not make the device itself; it waits for allow or refuse", |_, this, ()| {
            this.default_action.prevent();
            Ok(())
        });
        methods.add_typed_method("allow() # makes the device", |_, this, ()| GlobalHazel::with(|hazel| hazel.allow_virtual_device(this.virtual_device)));
        methods
            .add_typed_method("refuse() # turns the program down", |_, this, ()| GlobalHazel::with(|hazel| hazel.refuse_virtual_device(this.virtual_device)));
    }
}
