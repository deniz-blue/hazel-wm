use std::{cell::RefCell, collections::HashMap};

use mlua::{AnyUserData, AppDataRef, IntoLua, Lua, RegistryKey, Table, UserDataFields, Value};
use smithay::{
    desktop::{LayerSurface, Window, layer_map_for_output},
    input::Seat,
    output::WeakOutput,
};
use tracing::error;

use crate::{
    core::{GlobalHazel, Hazel},
    lua::{
        api::{
            input::{devices::LuaInputDevice, seats::Seat as LuaSeat},
            layers::Layer as LuaLayer,
            output::Output as LuaOutput,
            process::LuaProcess,
            window::Window as LuaWindow,
        },
        typedefs::typed_registration::TypedFields,
    },
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DataOwner {
    Window(Window),
    Layer(LayerSurface),
    Output(WeakOutput),
    Seat(Seat<Hazel>),
    InputDevice(String),
    Process(u32),
}

impl DataOwner {
    pub fn behind(handle: &AnyUserData) -> Option<Self> {
        if let Ok(window) = handle.borrow::<LuaWindow>() {
            return Some(Self::Window(window.0.clone()));
        }
        if let Ok(layer) = handle.borrow::<LuaLayer>() {
            return Some(Self::Layer(layer.0.clone()));
        }
        if let Ok(output) = handle.borrow::<LuaOutput>() {
            return Some(Self::Output(output.0.clone()));
        }
        if let Ok(seat) = handle.borrow::<LuaSeat>() {
            return Some(Self::Seat(seat.0.clone()));
        }
        if let Ok(device) = handle.borrow::<LuaInputDevice>() {
            return Some(Self::InputDevice(device.0.clone()));
        }
        handle.borrow::<LuaProcess>().ok().map(|process| Self::Process(process.pid))
    }

    pub fn new_handle(&self, lua: &Lua) -> mlua::Result<Value> {
        match self.clone() {
            Self::Window(window) => LuaWindow(window).into_lua(lua),
            Self::Layer(layer) => LuaLayer(layer).into_lua(lua),
            Self::Output(output) => LuaOutput(output).into_lua(lua),
            Self::Seat(seat) => LuaSeat(seat).into_lua(lua),
            Self::InputDevice(id) => LuaInputDevice(id).into_lua(lua),
            Self::Process(pid) => LuaProcess { pid }.into_lua(lua),
        }
    }

    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Window(_) => "window",
            Self::Layer(_) => "layer",
            Self::Output(_) => "output",
            Self::Seat(_) => "seat",
            Self::InputDevice(_) => "device",
            Self::Process(_) => "process",
        }
    }
}

#[derive(Default)]
pub struct ObjectTables(RefCell<HashMap<DataOwner, RegistryKey>>);

impl ObjectTables {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self::default());
    }

    pub fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>().ok_or_else(|| mlua::Error::external("object data is not registered in this Lua state"))
    }

    pub fn find(&self, lua: &Lua, owner: &DataOwner) -> mlua::Result<Option<Table>> {
        self.0.borrow().get(owner).map(|key| lua.registry_value(key)).transpose()
    }

    pub fn find_or_create(&self, lua: &Lua, owner: &DataOwner) -> mlua::Result<Table> {
        if let Some(table) = self.find(lua, owner)? {
            return Ok(table);
        }
        let table = lua.create_table()?;
        self.insert(lua, owner.clone(), &table)?;
        Ok(table)
    }

    pub fn insert(&self, lua: &Lua, owner: DataOwner, table: &Table) -> mlua::Result<()> {
        let key = lua.create_registry_value(table)?;
        self.0.borrow_mut().insert(owner, key);
        Ok(())
    }

    pub fn remove(&self, lua: &Lua, owner: &DataOwner) {
        let removed = self.0.borrow_mut().remove(owner);
        if let Some(key) = removed
            && let Err(e) = lua.remove_registry_value(key)
        {
            error!("Could not release the data of a {}: {e}", owner.kind());
        }
    }

    pub fn all(&self, lua: &Lua) -> mlua::Result<Vec<(DataOwner, Table)>> {
        self.0.borrow().iter().map(|(owner, key)| Ok((owner.clone(), lua.registry_value(key)?))).collect()
    }
}

pub fn add_data_field<T: 'static, F: UserDataFields<T>>(fields: &mut F, signature: &'static str, owner_of: fn(&T) -> DataOwner) {
    fields.add_typed_field(signature, move |lua, this| data_of(lua, &owner_of(this)));
}

fn data_of(lua: &Lua, owner: &DataOwner) -> mlua::Result<Option<Table>> {
    let tables = ObjectTables::of(lua)?;
    if let Some(table) = tables.find(lua, owner)? {
        return Ok(Some(table));
    }
    if !GlobalHazel::try_with(|hazel| Ok(hazel.has_object(owner)))? {
        return Ok(None);
    }
    tables.find_or_create(lua, owner).map(Some)
}

impl Hazel {
    pub fn has_object(&self, owner: &DataOwner) -> bool {
        let compositor = &self.compositor;
        match owner {
            DataOwner::Window(window) => compositor.windows().any(|known| known == window),
            DataOwner::Layer(layer) => compositor.space.outputs().any(|output| layer_map_for_output(output).layers().any(|known| known == layer)),
            DataOwner::Output(output) => compositor.all_outputs.iter().any(|known| output == known),
            DataOwner::Seat(seat) => compositor.seats.values().any(|known| known == seat),
            DataOwner::InputDevice(id) => compositor.input_device(id).is_some(),
            DataOwner::Process(pid) => self.processes.is_running(*pid),
        }
    }

    pub fn object_outlives_reload(&self, owner: &DataOwner) -> bool {
        match owner {
            DataOwner::Process(pid) => self.processes.outlives_reload(*pid),
            other => self.has_object(other),
        }
    }

    pub fn ensure_object_data(&self, owner: &DataOwner) {
        if let Err(e) = ObjectTables::of(&self.lua.lua).and_then(|tables| tables.find_or_create(&self.lua.lua, owner)) {
            error!("The handlers of a closing {} cannot read its data: {e}", owner.kind());
        }
    }

    pub fn drop_object_data(&self, owner: &DataOwner) {
        if let Ok(tables) = ObjectTables::of(&self.lua.lua) {
            tables.remove(&self.lua.lua, owner);
        }
    }

    pub fn drop_object_data_after(&self, owner: &DataOwner, announce_the_end: impl FnOnce()) {
        self.ensure_object_data(owner);
        announce_the_end();
        self.drop_object_data(owner);
    }
}
