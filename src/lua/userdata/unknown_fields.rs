use mlua::{AnyUserData, Lua, MetaMethod, ObjectLike, UserData, UserDataMethods, Value};

fn key_text(key: &Value) -> String {
    match key {
        Value::String(text) => format!("{:?}", text.to_string_lossy()),
        other => other.to_string().unwrap_or_else(|_| other.type_name().to_owned()),
    }
}

pub fn unknown_field_error(type_name: &str, key: &Value) -> mlua::Error {
    mlua::Error::external(format!("{type_name} has no field {}", key_text(key)))
}

fn written_field(type_name: &str, key: &Value) -> String {
    let text = key.to_string().unwrap_or_default();
    match key {
        Value::Integer(_) | Value::Number(_) => format!("{type_name}[{text}]"),
        _ => format!("{type_name}.{text}"),
    }
}

pub type FieldSetter = fn(&Lua, &AnyUserData, &Value) -> mlua::Result<()>;

pub fn add_unknown_field_errors<T, M>(methods: &mut M, type_name: &'static str)
where
    T: UserData,
    M: UserDataMethods<T>,
{
    add_unknown_field_errors_except_setters(methods, type_name, &[]);
}

/// A setter that mlua registers as a field is called through a mutable callback, so assigning the same field from a handler it fires is an error.
/// A setter given here is an ordinary function and can be called again from inside itself.
pub fn add_unknown_field_errors_except_setters<T, M>(methods: &mut M, type_name: &'static str, setters: &'static [(&'static str, FieldSetter)])
where
    T: UserData,
    M: UserDataMethods<T>,
{
    methods.add_meta_function(MetaMethod::Index, move |_, (_, key): (AnyUserData, Value)| -> mlua::Result<()> { Err(unknown_field_error(type_name, &key)) });
    add_field_write_errors(methods, type_name.to_owned(), setters);
}

pub fn add_field_write_errors<T, M>(methods: &mut M, type_name: String, setters: &'static [(&'static str, FieldSetter)])
where
    T: UserData,
    M: UserDataMethods<T>,
{
    methods.add_meta_function(MetaMethod::NewIndex, move |lua, (data, key, value): (AnyUserData, Value, Value)| -> mlua::Result<()> {
        if let Value::String(name) = &key
            && let Some((_, setter)) = setters.iter().find(|(setter_name, _)| *name == **setter_name)
        {
            return setter(lua, &data, &value);
        }
        if data.get::<Value>(key.clone()).is_ok() {
            return Err(mlua::Error::external(format!("{} is read-only", written_field(&type_name, &key))));
        }
        Err(unknown_field_error(&type_name, &key))
    });
}

#[cfg(test)]
mod tests {
    use mlua::{Lua, UserDataFields};

    use super::*;

    struct Thing;

    impl UserData for Thing {
        fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
            fields.add_field_method_get("name", |_, _| Ok("thing"));
            fields.add_field_method_get("size", |_, _| Ok(3));
            fields.add_field_method_set("size", |_, _, _: i64| Ok(()));
        }

        fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
            add_unknown_field_errors(methods, "Thing");
            methods.add_method("poke", |_, _, ()| Ok(true));
        }
    }

    fn error_of(lua: &Lua, chunk: &str) -> String {
        lua.load(chunk).exec().unwrap_err().to_string()
    }

    #[test]
    fn known_fields_and_methods_still_work() {
        let lua = Lua::new();
        lua.globals().set("thing", Thing).unwrap();
        let (name, poked): (String, bool) = lua.load("thing.size = 4; return thing.name, thing:poke()").eval().unwrap();
        assert_eq!((name.as_str(), poked), ("thing", true));
    }

    #[test]
    fn reading_or_setting_an_unknown_field_names_the_type_and_field() {
        let lua = Lua::new();
        lua.globals().set("thing", Thing).unwrap();
        assert!(error_of(&lua, "local _ = thing.colour").contains("Thing has no field \"colour\""));
        assert!(error_of(&lua, "thing.colour = 1").contains("Thing has no field \"colour\""));
        assert!(error_of(&lua, "thing.name = 'x'").contains("Thing.name is read-only"));
        assert!(error_of(&lua, "thing.poke = 1").contains("Thing.poke is read-only"));
    }
}
