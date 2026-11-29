use std::fmt::Display;

use mlua::{AnyUserData, MetaMethod, UserData, UserDataMethods, Value};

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

pub fn add_concat_as_text<T, M: UserDataMethods<T>>(methods: &mut M) {
    methods.add_typed_operator(MetaMethod::Concat, "concat(other: any): string", |lua, (left, right): (Value, Value)| {
        let tostring: mlua::Function = lua.globals().get("tostring")?;
        let left: String = tostring.call(left)?;
        let right: String = tostring.call(right)?;
        Ok(format!("{left}{right}"))
    });
}

pub fn add_display_as_text<T: Display, M: UserDataMethods<T>>(methods: &mut M) {
    methods.add_meta_method(MetaMethod::ToString, |_, this, ()| Ok(this.to_string()));
    add_concat_as_text(methods);
}
