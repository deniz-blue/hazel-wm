use std::fmt::Display;

use mlua::{AnyUserData, Lua, MetaMethod, UserData, UserDataMethods, Value};

use crate::lua::typedefs::typed_registration::TypedMethods;

pub fn add_equality_by_value<T, M>(methods: &mut M)
where
    T: UserData + PartialEq + 'static,
    M: UserDataMethods<T>,
{
    methods.add_meta_function(MetaMethod::Eq, |_, (left, right): (AnyUserData, AnyUserData)| {
        Ok(match (left.borrow::<T>(), right.borrow::<T>()) {
            (Ok(left), Ok(right)) => *left == *right,
            _ => false,
        })
    });
}

pub fn add_text_metamethods<T, M>(methods: &mut M, text: impl Fn(&Lua, &T) -> mlua::Result<String> + 'static)
where
    T: 'static,
    M: UserDataMethods<T>,
{
    methods.add_meta_method(MetaMethod::ToString, move |lua, this, ()| text(lua, this));
    methods.add_typed_operator(MetaMethod::Concat, "concat(other: any): string", |lua, (left, right): (Value, Value)| concatenated_texts(lua, left, right));
}

pub fn concatenated_texts(lua: &Lua, left: Value, right: Value) -> mlua::Result<String> {
    let tostring: mlua::Function = lua.globals().get("tostring")?;
    let left: String = tostring.call(left)?;
    let right: String = tostring.call(right)?;
    Ok(format!("{left}{right}"))
}

pub fn add_display_as_text<T: Display + 'static, M: UserDataMethods<T>>(methods: &mut M) {
    add_text_metamethods(methods, |_, this: &T| Ok(this.to_string()));
}

pub fn joined_texts(lua: &Lua, values: impl IntoIterator<Item = Value>) -> mlua::Result<String> {
    let tostring: mlua::Function = lua.globals().get("tostring")?;
    let texts = values.into_iter().map(|value| tostring.call::<String>(value)).collect::<mlua::Result<Vec<_>>>()?;
    Ok(texts.join(", "))
}
