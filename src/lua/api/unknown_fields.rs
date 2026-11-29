use mlua::{AnyUserData, MetaMethod, ObjectLike, UserData, UserDataMethods, Value};

fn key_text(key: &Value) -> String {
    match key {
        Value::String(text) => format!("{:?}", text.to_string_lossy()),
        other => other.to_string().unwrap_or_else(|_| other.type_name().to_owned()),
    }
}

fn list_hint(type_name: &str, key: &Value) -> &'static str {
    if type_name.ends_with("List") && matches!(key, Value::Integer(_) | Value::Number(_)) {
        "; read a list with :get(i) or :all()"
    } else {
        ""
    }
}

pub fn unknown_field_error(type_name: &str, key: &Value) -> mlua::Error {
    mlua::Error::external(format!("{type_name} has no field {}{}", key_text(key), list_hint(type_name, key)))
}

pub fn add_unknown_field_errors<T, M>(methods: &mut M, type_name: &'static str)
where
    T: UserData,
    M: UserDataMethods<T>,
{
    methods.add_meta_function(MetaMethod::Index, move |_, (_, key): (AnyUserData, Value)| -> mlua::Result<()> {
        Err(unknown_field_error(type_name, &key))
    });
    methods.add_meta_function(MetaMethod::NewIndex, move |_, (data, key, _): (AnyUserData, Value, Value)| -> mlua::Result<()> {
        if data.get::<Value>(key.clone()).is_ok() {
            return Err(mlua::Error::external(format!("{type_name}.{} is read-only", key.to_string().unwrap_or_default())));
        }
        Err(unknown_field_error(type_name, &key))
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

    #[test]
    fn a_list_read_by_index_says_how_to_read_it() {
        let error = unknown_field_error("WindowList", &Value::Integer(1)).to_string();
        assert_eq!(error, "WindowList has no field 1; read a list with :get(i) or :all()");
    }
}
