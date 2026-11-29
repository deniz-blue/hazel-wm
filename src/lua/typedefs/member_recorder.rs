use std::marker::PhantomData;

use mlua::{AnyUserData, FromLua, FromLuaMulti, IntoLua, IntoLuaMulti, Lua, MaybeSend, UserData, UserDataFields, UserDataMethods};

use crate::lua::typedefs::descriptions::{Description, record_descriptions};

#[derive(Default, Debug)]
pub struct RegisteredMembers {
    pub fields: Vec<String>,
    pub setters: Vec<String>,
    pub methods: Vec<String>,
    pub meta: Vec<String>,
}

struct MemberRecorder<T> {
    members: RegisteredMembers,
    data_type: PhantomData<T>,
}

pub fn members_of<T: UserData>() -> (RegisteredMembers, Vec<Description>) {
    let mut recorder = MemberRecorder::<T> { members: RegisteredMembers::default(), data_type: PhantomData };
    let ((), descriptions) = record_descriptions(|| {
        T::add_fields(&mut recorder);
        T::add_methods(&mut recorder);
    });
    (recorder.members, descriptions)
}

impl<T> UserDataFields<T> for MemberRecorder<T> {
    fn add_field<V: IntoLua + 'static>(&mut self, name: impl Into<String>, _: V) {
        self.members.fields.push(name.into());
    }

    fn add_field_method_get<M, R>(&mut self, name: impl Into<String>, _: M)
    where
        M: Fn(&Lua, &T) -> mlua::Result<R> + MaybeSend + 'static,
        R: IntoLua,
    {
        self.members.fields.push(name.into());
    }

    fn add_field_method_set<M, A>(&mut self, name: impl Into<String>, _: M)
    where
        M: FnMut(&Lua, &mut T, A) -> mlua::Result<()> + MaybeSend + 'static,
        A: FromLua,
    {
        self.members.setters.push(name.into());
    }

    fn add_field_function_get<F, R>(&mut self, name: impl Into<String>, _: F)
    where
        F: Fn(&Lua, AnyUserData) -> mlua::Result<R> + MaybeSend + 'static,
        R: IntoLua,
    {
        self.members.fields.push(name.into());
    }

    fn add_field_function_set<F, A>(&mut self, name: impl Into<String>, _: F)
    where
        F: FnMut(&Lua, AnyUserData, A) -> mlua::Result<()> + MaybeSend + 'static,
        A: FromLua,
    {
        self.members.setters.push(name.into());
    }

    fn add_meta_field<V: IntoLua + 'static>(&mut self, name: impl Into<String>, _: V) {
        self.members.meta.push(name.into());
    }

    fn add_meta_field_with<F, R>(&mut self, name: impl Into<String>, _: F)
    where
        F: FnOnce(&Lua) -> mlua::Result<R> + 'static,
        R: IntoLua,
    {
        self.members.meta.push(name.into());
    }
}

impl<T> UserDataMethods<T> for MemberRecorder<T> {
    fn add_method<M, A, R>(&mut self, name: impl Into<String>, _: M)
    where
        M: Fn(&Lua, &T, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.methods.push(name.into());
    }

    fn add_method_mut<M, A, R>(&mut self, name: impl Into<String>, _: M)
    where
        M: FnMut(&Lua, &mut T, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.methods.push(name.into());
    }

    fn add_function<F, A, R>(&mut self, name: impl Into<String>, _: F)
    where
        F: Fn(&Lua, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.methods.push(name.into());
    }

    fn add_function_mut<F, A, R>(&mut self, name: impl Into<String>, _: F)
    where
        F: FnMut(&Lua, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.methods.push(name.into());
    }

    fn add_meta_method<M, A, R>(&mut self, name: impl Into<String>, _: M)
    where
        M: Fn(&Lua, &T, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.meta.push(name.into());
    }

    fn add_meta_method_mut<M, A, R>(&mut self, name: impl Into<String>, _: M)
    where
        M: FnMut(&Lua, &mut T, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.meta.push(name.into());
    }

    fn add_meta_function<F, A, R>(&mut self, name: impl Into<String>, _: F)
    where
        F: Fn(&Lua, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.meta.push(name.into());
    }

    fn add_meta_function_mut<F, A, R>(&mut self, name: impl Into<String>, _: F)
    where
        F: FnMut(&Lua, A) -> mlua::Result<R> + MaybeSend + 'static,
        A: FromLuaMulti,
        R: IntoLuaMulti,
    {
        self.members.meta.push(name.into());
    }
}
