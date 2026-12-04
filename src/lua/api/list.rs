use mlua::{IntoLua, Lua, MetaMethod, UserData, UserDataMethods, Value};

use crate::lua::{
    api::{
        metamethods::add_text_metamethods,
        unknown_fields::{add_field_write_errors, unknown_field_error},
    },
    typedefs::{luals::ClassTypedef, signature::signature_name, typed_registration::describe_parent},
};

const LIST_GET: &str = "get(index: integer): T # The item at `index`, counting from 1; nil out of range.";
const LIST_ALL: &str = "all(): T[] # A new plain array of the items; changing it changes nothing else.";
const LIST_COUNT: &str = "count(): integer";

pub fn list_methods_of(item_type: &str) -> Vec<Vec<String>> {
    [LIST_GET, LIST_ALL, LIST_COUNT].map(|signature| vec![signature.replace("): T", &format!("): {item_type}"))]).to_vec()
}

pub fn list_base_class() -> ClassTypedef {
    ClassTypedef {
        name: "ReadonlyList<T>".to_owned(),
        methods: [LIST_GET, LIST_ALL, LIST_COUNT].map(|signature| vec![signature.to_owned()]).to_vec(),
        operators: vec!["len(): integer"],
        integer_index_type: Some("T".to_owned()),
        ..Default::default()
    }
}

fn item_at<I>(items: Vec<I>, index: i64) -> Option<I> {
    let position = usize::try_from(index).ok()?.checked_sub(1)?;
    items.into_iter().nth(position)
}

fn integer_key(lua: &Lua, key: &Value) -> mlua::Result<Option<i64>> {
    match key {
        Value::Integer(_) | Value::Number(_) => lua.coerce_integer(key.clone()),
        _ => Ok(None),
    }
}

pub fn add_list_methods<T, M, I>(methods: &mut M, item_type: &'static str, items: fn(&T) -> mlua::Result<Vec<I>>)
where
    T: UserData + 'static,
    M: UserDataMethods<T>,
    I: IntoLua + 'static,
{
    describe_parent(|| format!("ReadonlyList<{item_type}>"));
    methods.add_method(signature_name(LIST_GET), move |_, this, index: i64| Ok(item_at(items(this)?, index)));
    let list_name = format!("{item_type}List");
    add_field_write_errors(methods, list_name.clone());
    methods.add_meta_method(MetaMethod::Index, move |lua, this, key: Value| match integer_key(lua, &key)? {
        Some(index) => item_at(items(this)?, index).into_lua(lua),
        None => Err(unknown_field_error(&list_name, &key)),
    });
    methods.add_method(signature_name(LIST_ALL), move |_, this, ()| items(this));
    methods.add_method(signature_name(LIST_COUNT), move |_, this, ()| Ok(items(this)?.len()));
    methods.add_meta_method(MetaMethod::Len, move |_, this, ()| Ok(items(this)?.len()));
    add_text_metamethods(methods, move |_, this| Ok(format!("{item_type}List({})", items(this)?.len())));
}

#[cfg(test)]
mod tests {
    use mlua::{Lua, UserDataMethods};

    use super::*;

    struct Numbers(Vec<i64>);

    impl UserData for Numbers {
        fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
            add_list_methods(methods, "integer", |numbers: &Numbers| Ok(numbers.0.clone()));
        }
    }

    #[test]
    fn a_list_counts_from_one_and_hands_out_copies() {
        let lua = Lua::new();
        lua.globals().set("numbers", Numbers(vec![10, 20, 30])).unwrap();
        let (first, last, before, after, count, copy_length, list_count): (i64, i64, Option<i64>, Option<i64>, i64, i64, i64) = lua
            .load(
                "local copy = numbers:all()
                 table.insert(copy, 40)
                 return numbers:get(1), numbers:get(3), numbers:get(0), numbers:get(4), numbers:count(), #copy, #numbers",
            )
            .eval()
            .unwrap();
        assert_eq!((first, last, before, after, count, copy_length, list_count), (10, 30, None, None, 3, 4, 3));
    }

    fn with_numbers() -> Lua {
        let lua = Lua::new();
        lua.globals().set("numbers", Numbers(vec![10, 20, 30])).unwrap();
        lua
    }

    #[test]
    fn indexing_a_list_reads_what_get_reads() {
        let (first, last, whole_float, count): (i64, i64, i64, i64) =
            with_numbers().load("return numbers[1], numbers[3], numbers[2.0], numbers:count()").eval().unwrap();
        assert_eq!((first, last, whole_float, count), (10, 30, 20, 3));
    }

    #[test]
    fn an_index_out_of_range_reads_nil() {
        let all_nil: bool = with_numbers().load("return numbers[0] == nil and numbers[-1] == nil and numbers[4] == nil").eval().unwrap();
        assert!(all_nil);
    }

    #[test]
    fn ipairs_goes_over_a_list() {
        let seen: String = with_numbers()
            .load("local seen = {} for index, number in ipairs(numbers) do seen[#seen + 1] = index .. '=' .. number end return table.concat(seen, ' ')")
            .eval()
            .unwrap();
        assert_eq!(seen, "1=10 2=20 3=30");
    }

    #[test]
    fn a_list_cannot_be_assigned_to() {
        let lua = with_numbers();
        let error_of = |chunk: &str| lua.load(chunk).exec().unwrap_err().to_string();
        assert!(error_of("numbers[1] = 5").contains("integerList[1] is read-only"));
        assert!(error_of("numbers[4] = 5").contains("integerList[4] is read-only"));
        assert!(error_of("table.insert(numbers, 5)").contains("integerList[4] is read-only"));
        assert!(error_of("numbers.get = 5").contains("integerList.get is read-only"));
        assert!(error_of("numbers.colour = 5").contains("integerList has no field \"colour\""));
        assert!(error_of("local _ = numbers.colour").contains("integerList has no field \"colour\""));
        assert!(error_of("local _ = numbers[1.5]").contains("integerList has no field 1.5"));
    }

    #[test]
    fn a_list_reads_as_its_kind_and_count() {
        let lua = Lua::new();
        lua.globals().set("numbers", Numbers(vec![10, 20, 30])).unwrap();
        let (text, joined): (String, String) = lua.load(r#"return tostring(numbers), "have " .. numbers"#).eval().unwrap();
        assert_eq!((text.as_str(), joined.as_str()), ("integerList(3)", "have integerList(3)"));
    }
}
