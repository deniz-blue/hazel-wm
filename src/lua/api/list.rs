use mlua::{IntoLua, MetaMethod, UserData, UserDataMethods};

pub fn add_list_methods<T, M, I>(methods: &mut M, type_name: &'static str, items: fn(&T) -> mlua::Result<Vec<I>>)
where
    T: UserData + 'static,
    M: UserDataMethods<T>,
    I: IntoLua + 'static,
{
    methods.add_method("get", move |_, this, index: i64| {
        let Some(position) = usize::try_from(index).ok().and_then(|index| index.checked_sub(1)) else {
            return Ok(None);
        };
        Ok(items(this)?.into_iter().nth(position))
    });
    methods.add_method("all", move |_, this, ()| items(this));
    methods.add_method("count", move |_, this, ()| Ok(items(this)?.len()));
    methods.add_meta_method(MetaMethod::Len, move |_, _, ()| -> mlua::Result<()> {
        Err(mlua::Error::external(format!("{type_name} is not a table and has no # length; use :count(), or :all() for a plain table")))
    });
}

pub const LIST_TYPEDEFS: &[&str] = &[
    "--- @class List<T>",
    "local List = {}",
    "",
    "--- The item at `index`, counting from 1; nil out of range.",
    "--- @param index integer",
    "--- @return T?",
    "function List:get(index) end",
    "",
    "--- A new plain array of the items; changing it changes nothing else.",
    "--- @return T[]",
    "function List:all() end",
    "",
    "--- @return integer",
    "function List:count() end",
    "",
];

#[cfg(test)]
mod tests {
    use mlua::{Lua, UserDataMethods};

    use super::*;

    struct Numbers(Vec<i64>);

    impl UserData for Numbers {
        fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
            add_list_methods(methods, "Numbers", |numbers: &Numbers| Ok(numbers.0.clone()));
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
                 return numbers:get(1), numbers:get(3), numbers:get(0), numbers:get(4), numbers:count(), #copy, numbers:count()",
            )
            .eval()
            .unwrap();
        assert_eq!((first, last, before, after, count, copy_length, list_count), (10, 30, None, None, 3, 4, 3));
    }
}
