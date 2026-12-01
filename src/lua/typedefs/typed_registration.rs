use mlua::{FromLuaMulti, Function, IntoLua, IntoLuaMulti, Lua, MaybeSend, MetaMethod, MultiValue, Table, UserDataFields, UserDataMethods};

use crate::lua::{
    event_list::EventList,
    typedefs::{
        descriptions::{Description, describe},
        signature::signature_name,
    },
};

pub trait Signatures {
    fn into_signatures(self) -> Vec<&'static str>;
}

impl Signatures for &'static str {
    fn into_signatures(self) -> Vec<&'static str> {
        vec![self]
    }
}

impl<const N: usize> Signatures for [&'static str; N] {
    fn into_signatures(self) -> Vec<&'static str> {
        self.to_vec()
    }
}

fn name_of(signatures: &[&'static str]) -> &'static str {
    signatures.first().map_or("", |signature| signature_name(signature))
}

pub trait TypedMethods<T>: UserDataMethods<T> {
    fn add_typed_method<M, A, R>(&mut self, signatures: impl Signatures, method: M)
    where
        M: Fn(&Lua, &T, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        let signatures = signatures.into_signatures();
        let name = name_of(&signatures);
        describe(|| Description::Method(signatures));
        self.add_method(name, method);
    }

    fn add_typed_method_mut<M, A, R>(&mut self, signatures: impl Signatures, method: M)
    where
        M: FnMut(&Lua, &mut T, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        let signatures = signatures.into_signatures();
        let name = name_of(&signatures);
        describe(|| Description::Method(signatures));
        self.add_method_mut(name, method);
    }

    fn add_typed_operator<F, A, R>(&mut self, operator: MetaMethod, signatures: impl Signatures, function: F)
    where
        F: Fn(&Lua, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        let signatures = signatures.into_signatures();
        describe(|| Description::Operator(signatures));
        self.add_meta_function(operator, function);
    }

    fn add_events<M>(&mut self, events: EventList, on: M)
    where
        M: Fn(&Lua, &T, String, Function) -> mlua::Result<Function> + MaybeSend + 'static,
    {
        describe(|| Description::Events(events));
        self.add_method("on", move |lua, this, (event_name, handler): (String, Function)| on(lua, this, event_name, handler));
    }
}

impl<T, M: UserDataMethods<T> + ?Sized> TypedMethods<T> for M {}

pub trait TypedFields<T>: UserDataFields<T> {
    fn add_typed_field<M, R>(&mut self, signature: &'static str, getter: M)
    where
        M: Fn(&Lua, &T) -> mlua::Result<R> + MaybeSend + 'static,
        R: IntoLua,
    {
        describe(|| Description::Field(signature.to_owned()));
        self.add_field_method_get(signature_name(signature), getter);
    }
}

impl<T, F: UserDataFields<T> + ?Sized> TypedFields<T> for F {}

pub fn describe_parent(parent: impl FnOnce() -> String) {
    describe(|| Description::Parent(parent()));
}

pub fn set_typed_global(lua: &Lua, signature: &'static str, value: impl IntoLua) -> mlua::Result<()> {
    let name = signature_name(signature);
    let lua_type = signature[name.len()..].trim_start().trim_start_matches(':').trim();
    describe(|| Description::Global { name, lua_type });
    lua.globals().set(name, value)
}

pub struct GlobalClass<'lua> {
    lua: &'lua Lua,
    name: &'static str,
    table: Table,
}

impl<'lua> GlobalClass<'lua> {
    pub fn new(lua: &'lua Lua, name: &'static str) -> mlua::Result<Self> {
        Ok(Self { lua, name, table: lua.create_table()? })
    }

    pub fn set_constructor(&self, signatures: &'static [&'static str], constructor: Function) -> mlua::Result<()> {
        let name = self.name;
        describe(|| Description::Constructor { class: name, signatures });
        let call = self.lua.create_function(move |_, (_, args): (Table, MultiValue)| constructor.call::<MultiValue>(args))?;
        let metatable = self.lua.create_table()?;
        metatable.set("__call", call)?;
        self.table.set_metatable(Some(metatable))
    }

    pub fn add_function<F, A, R>(&self, signature: &'static str, function: F) -> mlua::Result<()>
    where
        F: Fn(&Lua, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        describe(|| Description::GlobalFunction { table: self.name, signature });
        self.table.set(signature_name(signature), self.lua.create_function(function)?)
    }

    pub fn install(self) -> mlua::Result<()> {
        self.lua.globals().set(self.name, self.table)
    }
}

pub fn set_constructor(lua: &Lua, class: &'static str, signatures: &'static [&'static str], constructor: Function) -> mlua::Result<()> {
    let global = GlobalClass::new(lua, class)?;
    global.set_constructor(signatures, constructor)?;
    global.install()
}
