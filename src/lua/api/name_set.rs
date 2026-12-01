use mlua::{AnyUserData, FromLua, IntoLua, Lua, MetaMethod, ObjectLike, UserData, UserDataFields, UserDataMethods, Value};

use crate::lua::{
    api::{
        metamethods::{add_text_metamethods, joined_texts},
        unknown_fields::unknown_field_error,
    },
    typedefs::{
        descriptions::{Description, describe},
        luals::ClassTypedef,
        signature::signature_name,
        typed_registration::describe_parent,
    },
};

const SET_HAS: &str = "has(name: T): boolean # false for a name this kind of set never holds.";
const SET_LIST: &str = "list(): T[] # A new plain array of the names held.";
pub const SET_CONSTRUCTORS: &[&str] = &["(...: string): Set<string>"];

pub fn set_methods_of(name_type: &str) -> Vec<Vec<String>> {
    [SET_HAS, SET_LIST].map(|signature| vec![signature.replace(": T", &format!(": {name_type}"))]).to_vec()
}

pub fn set_base_class() -> ClassTypedef {
    ClassTypedef {
        name: "Set<T>".to_owned(),
        methods: [SET_HAS, SET_LIST].map(|signature| vec![signature.to_owned()]).to_vec(),
        constructors: SET_CONSTRUCTORS.to_vec(),
        ..Default::default()
    }
}

fn sorted_names_of(set: &AnyUserData) -> Option<Vec<String>> {
    let held: Vec<Value> = set.call_method("list", ()).ok()?;
    let mut names = held.iter().map(Value::to_string).collect::<mlua::Result<Vec<_>>>().ok()?;
    names.sort();
    Some(names)
}

pub fn add_set_methods<T, M, V>(methods: &mut M, element_type: &'static str, held: fn(&T) -> Vec<V>)
where
    T: UserData + 'static,
    M: UserDataMethods<T>,
    V: FromLua + IntoLua + PartialEq + 'static,
{
    describe_parent(|| format!("Set<{element_type}>"));
    methods.add_method(signature_name(SET_HAS), move |lua, this, value: Value| {
        Ok(V::from_lua(value, lua).is_ok_and(|value| held(this).contains(&value)))
    });
    methods.add_method(signature_name(SET_LIST), move |_, this, ()| Ok(held(this)));
    methods.add_meta_function(MetaMethod::Eq, |_, (left, right): (AnyUserData, AnyUserData)| {
        Ok(match (sorted_names_of(&left), sorted_names_of(&right)) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        })
    });
    add_text_metamethods(methods, move |lua, this| {
        let held = held(this).into_iter().map(|value| value.into_lua(lua)).collect::<mlua::Result<Vec<_>>>()?;
        Ok(format!("{{{}}}", joined_texts(lua, held)?))
    });
}

pub fn add_set_fields<T, F>(fields: &mut F, all_names: impl IntoIterator<Item = &'static str>, has: fn(&T, &str) -> bool)
where
    T: UserData + 'static,
    F: UserDataFields<T>,
{
    for name in all_names {
        describe(|| Description::Field(format!("{name}: boolean")));
        fields.add_field_method_get(name, move |_, this| Ok(has(this, name)));
    }
}

pub struct NameSet(Vec<String>);

impl NameSet {
    pub fn new(names: impl IntoIterator<Item = String>) -> Self {
        let mut held = Vec::new();
        for name in names {
            if !held.contains(&name) {
                held.push(name);
            }
        }
        Self(held)
    }

    pub fn create_constructor(lua: &Lua) -> mlua::Result<mlua::Function> {
        lua.create_function(|_, names: mlua::Variadic<String>| Ok(Self::new(names)))
    }
}

impl UserData for NameSet {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        add_set_methods(methods, "string", |this| this.0.clone());
        methods.add_meta_method(MetaMethod::Index, |_, this, key: Value| match &key {
            Value::String(name) => Ok(this.0.iter().any(|held| *held == name.to_string_lossy())),
            _ => Err(unknown_field_error("Set", &key)),
        });
        methods.add_meta_method(MetaMethod::NewIndex, |_, _, (key, _): (Value, Value)| -> mlua::Result<()> {
            Err(mlua::Error::external(format!("Set is read-only; make a new one with Set(...) instead of setting {}", key.to_string().unwrap_or_default())))
        });
    }
}

#[cfg(test)]
mod tests {
    use mlua::Lua;

    use super::*;
    use crate::lua::api::wm_input_keyboard::Modifiers;

    fn lua_with_constructors() -> Lua {
        let lua = Lua::new();
        lua.globals().set("Set", NameSet::create_constructor(&lua).unwrap()).unwrap();
        lua.globals().set("Modifiers", Modifiers::create_constructor(&lua).unwrap()).unwrap();
        lua
    }

    fn eval<R: mlua::FromLuaMulti>(lua: &Lua, chunk: &str) -> R {
        lua.load(chunk).eval().unwrap()
    }

    #[test]
    fn sets_with_the_same_names_are_equal_whatever_their_kind_or_order() {
        let lua = lua_with_constructors();
        assert!(eval::<bool>(&lua, r#"return Modifiers("super", "shift") == Set("shift", "super")"#));
        assert!(eval::<bool>(&lua, r"return Modifiers() == Set()"));
        assert!(!eval::<bool>(&lua, r#"return Modifiers("super") == Modifiers("super", "shift")"#));
        assert!(!eval::<bool>(&lua, r#"return Set("a") == Set("b")"#));
    }

    #[test]
    fn names_read_as_fields_and_through_has() {
        let lua = lua_with_constructors();
        let (field, has, missing): (bool, bool, bool) = eval(&lua, r#"local m = Modifiers("ctrl") return m.ctrl, m:has("ctrl"), m:has("nothing")"#);
        assert_eq!((field, has, missing), (true, true, false));
        let (held, not_held, listed): (bool, bool, String) = eval(&lua, r#"local s = Set("a", "b", "a") return s.a, s.c, table.concat(s:list(), ",")"#);
        assert_eq!((held, not_held, listed.as_str()), (true, false, "a,b"));
    }

    #[test]
    fn modifiers_refuses_names_it_does_not_have() {
        let lua = lua_with_constructors();
        let error = lua.load(r#"return Modifiers("super", "caps_lock")"#).exec().unwrap_err().to_string();
        assert!(error.contains("Modifiers takes shift, ctrl, alt, super and altgr, got \"caps_lock\""), "{error}");
        let error = lua.load(r#"return Modifiers("ctrl").colour"#).exec().unwrap_err().to_string();
        assert!(error.contains("Modifiers has no field \"colour\""), "{error}");
    }

    #[test]
    fn modifiers_list_in_one_order() {
        let lua = lua_with_constructors();
        let listed: String = eval(&lua, r#"return table.concat(Modifiers("altgr", "shift", "super"):list(), ",")"#);
        assert_eq!(listed, "shift,super,altgr");
    }

    #[test]
    fn a_set_reads_as_its_names_in_braces_and_joins_with_strings_and_numbers() {
        let lua = lua_with_constructors();
        let texts: (String, String, String, String) =
            eval(&lua, r#"return "Pressed: " .. Modifiers("shift", "ctrl"), tostring(Set()), Set("a") .. 1, 2 .. Set("b") .. Set("c")"#);
        assert_eq!(texts, ("Pressed: {shift, ctrl}".to_owned(), "{}".to_owned(), "{a}1".to_owned(), "2{b}{c}".to_owned()));
    }
}
