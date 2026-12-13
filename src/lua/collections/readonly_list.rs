use mlua::{Function, IntoLua, Lua, MetaMethod, UserData, UserDataMethods, Value};

use crate::lua::{
    collections::list::{find_item, list_method_signatures, list_of, list_of_matches, list_of_results},
    typedefs::{luals::ClassTypedef, typed_registration::describe_parent},
    userdata::{
        metamethods::add_text_metamethods,
        unknown_fields::{add_field_write_errors, unknown_field_error},
    },
};

pub fn readonly_list_base_class() -> ClassTypedef {
    ClassTypedef {
        name: "ReadonlyList<T>".to_owned(),
        methods: list_method_signatures("T", "T"),
        operators: vec!["len(): integer"],
        integer_index_type: Some("T?".to_owned()),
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

fn item_values<I: IntoLua>(lua: &Lua, items: Vec<I>) -> impl Iterator<Item = mlua::Result<Value>> {
    items.into_iter().map(|item| item.into_lua(lua))
}

pub fn add_readonly_list_methods<T, M, I>(methods: &mut M, item_type: &'static str, items: fn(&T) -> mlua::Result<Vec<I>>)
where
    T: UserData + 'static,
    M: UserDataMethods<T>,
    I: IntoLua + 'static,
{
    describe_parent(|| format!("ReadonlyList<{item_type}>"));
    let list_name = format!("{item_type}List");
    add_field_write_errors(methods, list_name.clone(), &[]);
    methods.add_meta_method(MetaMethod::Index, move |lua, this, key: Value| match integer_key(lua, &key)? {
        Some(index) => item_at(items(this)?, index).into_lua(lua),
        None => Err(unknown_field_error(&list_name, &key)),
    });
    methods.add_method("to_list", move |lua, this, ()| list_of(lua, item_values(lua, items(this)?)));
    methods.add_method("find", move |lua, this, predicate: Function| find_item(item_values(lua, items(this)?), &predicate));
    methods.add_method("filter", move |lua, this, predicate: Function| list_of_matches(lua, item_values(lua, items(this)?), &predicate));
    methods.add_method("map", move |lua, this, transform: Function| list_of_results(lua, item_values(lua, items(this)?), &transform));
    methods.add_meta_method(MetaMethod::Len, move |_, this, ()| Ok(items(this)?.len()));
    add_text_metamethods(methods, move |_, this| Ok(format!("{item_type}List({})", items(this)?.len())));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use mlua::{Lua, UserDataMethods};

    use super::*;
    use crate::lua::collections::list::create_list_constructor;

    struct Numbers(Vec<i64>);

    impl UserData for Numbers {
        fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
            add_readonly_list_methods(methods, "integer", |numbers: &Numbers| Ok(numbers.0.clone()));
        }
    }

    fn with_numbers() -> Lua {
        let lua = Lua::new();
        lua.globals().set("numbers", Numbers(vec![10, 20, 30])).unwrap();
        lua
    }

    #[test]
    fn a_list_is_indexed_and_measured_from_one() {
        let (first, last, whole_float, length): (i64, i64, i64, i64) =
            with_numbers().load("return numbers[1], numbers[3], numbers[2.0], #numbers").eval().unwrap();
        assert_eq!((first, last, whole_float, length), (10, 30, 20, 3));
    }

    #[test]
    fn to_list_hands_out_a_list_of_its_own() {
        let (copy_length, list_length): (i64, i64) =
            with_numbers().load("local copy = numbers:to_list() table.insert(copy, 40) return #copy:to_list(), #numbers").eval().unwrap();
        assert_eq!((copy_length, list_length), (4, 3));
    }

    #[test]
    fn find_filter_and_map_work_on_a_list_that_is_not_a_table() {
        let (found, missing, kept, mapped): (i64, Option<i64>, String, String) = with_numbers()
            .load(
                "return numbers:find(function(n) return n > 15 end),
                        numbers:find(function(n) return n > 30 end),
                        table.concat(numbers:filter(function(n) return n ~= 20 end), ' '),
                        table.concat(numbers:map(function(n) return n + 1 end), ' ')",
            )
            .eval()
            .unwrap();
        assert_eq!((found, missing, kept.as_str(), mapped.as_str()), (20, None, "10 30", "11 21 31"));
    }

    thread_local! {
        static READS: Cell<u32> = const { Cell::new(0) };
    }

    struct Counted;

    impl UserData for Counted {
        fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
            add_readonly_list_methods(methods, "integer", |_: &Counted| {
                READS.set(READS.get() + 1);
                Ok(vec![1, 2, 3])
            });
        }
    }

    #[test]
    fn a_search_reads_the_items_once() {
        let lua = Lua::new();
        lua.globals().set("List", create_list_constructor(&lua).unwrap()).unwrap();
        lua.globals().set("counted", Counted).unwrap();
        for call in ["to_list()", "find(function() end)", "filter(function() return true end)", "map(function(n) return n end)"] {
            READS.set(0);
            lua.load(format!("counted:{call}")).exec().unwrap();
            assert_eq!(READS.get(), 1, "{call}");
        }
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
        assert!(error_of("numbers.find = 5").contains("integerList.find is read-only"));
        assert!(error_of("numbers.colour = 5").contains("integerList has no field \"colour\""));
        assert!(error_of("local _ = numbers.colour").contains("integerList has no field \"colour\""));
        assert!(error_of("local _ = numbers[1.5]").contains("integerList has no field 1.5"));
    }

    #[test]
    fn a_list_reads_as_its_kind_and_count() {
        let (text, joined): (String, String) = with_numbers().load(r#"return tostring(numbers), "have " .. numbers"#).eval().unwrap();
        assert_eq!((text.as_str(), joined.as_str()), ("integerList(3)", "have integerList(3)"));
    }
}
