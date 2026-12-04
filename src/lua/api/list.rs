use mlua::{IntoLua, MetaMethod, UserData, UserDataMethods};

use crate::lua::{
    api::metamethods::add_text_metamethods,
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
        ..Default::default()
    }
}

pub fn add_list_methods<T, M, I>(methods: &mut M, item_type: &'static str, items: fn(&T) -> mlua::Result<Vec<I>>)
where
    T: UserData + 'static,
    M: UserDataMethods<T>,
    I: IntoLua + 'static,
{
    describe_parent(|| format!("ReadonlyList<{item_type}>"));
    methods.add_method(signature_name(LIST_GET), move |_, this, index: i64| {
        let Some(position) = usize::try_from(index).ok().and_then(|index| index.checked_sub(1)) else {
            return Ok(None);
        };
        Ok(items(this)?.into_iter().nth(position))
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

    #[test]
    fn a_list_reads_as_its_kind_and_count() {
        let lua = Lua::new();
        lua.globals().set("numbers", Numbers(vec![10, 20, 30])).unwrap();
        let (text, joined): (String, String) = lua.load(r#"return tostring(numbers), "have " .. numbers"#).eval().unwrap();
        assert_eq!((text.as_str(), joined.as_str()), ("integerList(3)", "have integerList(3)"));
    }
}
