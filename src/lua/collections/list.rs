use mlua::{Function, Lua, MetaMethod, Table, Value};

use crate::lua::{typedefs::luals::ClassTypedef, userdata::metamethods::concatenated_texts};

pub const LIST_CONSTRUCTORS: &[&str] = &["(items: T[]?): List<T>"];
const LIST_METATABLE_KEY: &str = "hazel.list_metatable";

pub fn list_method_signatures(item_type: &str, callback_item_type: &str) -> Vec<Vec<String>> {
    [
        format!("to_list(): List<{item_type}> # A new List of the items; changing it changes nothing else."),
        format!("find(fn: fun(item: {callback_item_type}): boolean): {item_type}? # The first item `fn` returns true for."),
        format!("filter(fn: fun(item: {callback_item_type}): boolean): List<{item_type}> # A new List of the items `fn` returns true for."),
        format!("map<U>(fn: fun(item: {callback_item_type}): U): List<U> # A new List of what `fn` returns for each item."),
    ]
    .map(|signature| vec![signature])
    .to_vec()
}

pub fn list_class() -> ClassTypedef {
    ClassTypedef {
        name: "List<T>".to_owned(),
        parent: Some("ReadonlyList<T>".to_owned()),
        // lua-language-server leaves T unfilled in a callback parameter of a generic class.
        methods: list_method_signatures("T", "any"),
        operators: vec!["len(): integer", "concat(other: any): string"],
        constructors: LIST_CONSTRUCTORS.to_vec(),
        integer_index_type: Some("T".to_owned()),
        ..Default::default()
    }
}

pub fn find_item(items: impl IntoIterator<Item = mlua::Result<Value>>, predicate: &Function) -> mlua::Result<Value> {
    for item in items {
        let item = item?;
        if predicate.call::<bool>(&item)? {
            return Ok(item);
        }
    }
    Ok(Value::Nil)
}

pub fn list_of(lua: &Lua, items: impl IntoIterator<Item = mlua::Result<Value>>) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for item in items {
        table.raw_push(item?)?;
    }
    as_list(lua, table)
}

pub fn list_of_matches(lua: &Lua, items: impl IntoIterator<Item = mlua::Result<Value>>, predicate: &Function) -> mlua::Result<Table> {
    let matches = items.into_iter().filter_map(|item| item.and_then(|item| Ok(predicate.call::<bool>(&item)?.then_some(item))).transpose());
    list_of(lua, matches)
}

pub fn list_of_results(lua: &Lua, items: impl IntoIterator<Item = mlua::Result<Value>>, transform: &Function) -> mlua::Result<Table> {
    let results = items.into_iter().map(|item| transform.call::<Value>(item?)).filter(|result| !matches!(result, Ok(Value::Nil)));
    list_of(lua, results)
}

pub fn as_list(lua: &Lua, table: Table) -> mlua::Result<Table> {
    table.set_metatable(Some(list_metatable(lua)?))?;
    Ok(table)
}

pub fn is_list(lua: &Lua, table: &Table) -> bool {
    let known = lua.named_registry_value::<Option<Table>>(LIST_METATABLE_KEY).ok().flatten();
    known.is_some_and(|known| table.metatable() == Some(known))
}

pub fn create_list_constructor(lua: &Lua) -> mlua::Result<Function> {
    lua.create_function(|lua, items: Option<Table>| {
        let table = match items {
            Some(table) => table,
            None => lua.create_table()?,
        };
        as_list(lua, table)
    })
}

fn list_metatable(lua: &Lua) -> mlua::Result<Table> {
    if let Some(metatable) = lua.named_registry_value::<Option<Table>>(LIST_METATABLE_KEY)? {
        return Ok(metatable);
    }
    let metatable = lua.create_table()?;
    metatable.set("__name", "List")?;
    metatable.set(MetaMethod::Index.name(), list_method_table(lua)?)?;
    metatable.set(MetaMethod::ToString.name(), lua.create_function(|_, list: Table| Ok(format!("List({})", list.raw_len())))?)?;
    metatable.set(MetaMethod::Concat.name(), lua.create_function(|lua, (left, right): (Value, Value)| concatenated_texts(lua, left, right))?)?;
    lua.set_named_registry_value(LIST_METATABLE_KEY, &metatable)?;
    Ok(metatable)
}

fn list_method_table(lua: &Lua) -> mlua::Result<Table> {
    let methods = lua.create_table()?;
    methods.set("to_list", lua.create_function(|lua, list: Table| list_of(lua, list.sequence_values()))?)?;
    methods.set("find", lua.create_function(|_, (list, predicate): (Table, Function)| find_item(list.sequence_values(), &predicate))?)?;
    methods.set("filter", lua.create_function(|lua, (list, predicate): (Table, Function)| list_of_matches(lua, list.sequence_values(), &predicate))?)?;
    methods.set("map", lua.create_function(|lua, (list, transform): (Table, Function)| list_of_results(lua, list.sequence_values(), &transform))?)?;
    Ok(methods)
}

#[cfg(test)]
mod tests {
    use mlua::Lua;

    use super::*;

    fn lua_with_list() -> Lua {
        let lua = Lua::new();
        lua.globals().set("List", create_list_constructor(&lua).unwrap()).unwrap();
        lua
    }

    fn assert_holds(chunk: &str) {
        let held: bool = lua_with_list().load(chunk).eval().unwrap();
        assert!(held, "{chunk}");
    }

    #[test]
    fn the_constructor_makes_a_list_of_the_given_table_or_a_new_one() {
        assert_holds("local items = { 1, 2 } local list = List(items) return list == items and list:find(function(n) return n == 2 end) == 2");
        assert_holds("local list = List() return #list == 0 and getmetatable(list) == getmetatable(List({}))");
        assert!(lua_with_list().load("List(1)").exec().is_err());
    }

    #[test]
    fn a_list_stays_a_plain_table() {
        assert_holds(
            "local list = List({ 3, 1 })
             table.insert(list, 2)
             table.sort(list)
             local removed = table.remove(list, 1)
             list[#list + 1] = 4
             local seen = {} for _, n in ipairs(list) do seen[#seen + 1] = n end
             return type(list) == 'table' and removed == 1 and table.concat(seen, ' ') == '2 3 4' and #list == 3 and list.colour == nil",
        );
    }

    #[test]
    fn find_gives_the_first_match_or_nil() {
        assert_holds("return List({ 1, 12, 15 }):find(function(n) return n > 10 end) == 12");
        assert_holds("return List({ 1 }):find(function(n) return n > 10 end) == nil");
    }

    #[test]
    fn filter_gives_a_new_list_of_the_matches() {
        assert_holds(
            "local list = List({ 1, 12, 3, 15 })
             local big = list:filter(function(n) return n > 10 end)
             return #list == 4 and #big == 2 and big[1] == 12 and big[2] == 15 and #big:filter(function() return nil end) == 0",
        );
    }

    #[test]
    fn map_gives_a_new_list_of_the_results_in_order_without_the_nils() {
        assert_holds(
            "local list = List({ 1, 2, 3 })
             local doubled = list:map(function(n) return n * 2 end)
             local odd = list:map(function(n) if n % 2 == 1 then return tostring(n) end end)
             local answers = list:map(function(n) return n > 1 end)
             return table.concat(doubled, ' ') == '2 4 6' and table.concat(odd, ' ') == '1 3' and #answers == 3 and answers[1] == false and list[1] == 1",
        );
    }

    #[test]
    fn to_list_gives_a_copy() {
        assert_holds("local list = List({ 1 }) local copy = list:to_list() table.insert(copy, 2) return copy ~= list and #copy == 2 and #list == 1");
    }

    #[test]
    fn an_error_in_a_callback_reaches_the_caller() {
        let error = lua_with_list().load("List({ 1 }):filter(function() error('boom') end)").exec().unwrap_err().to_string();
        assert!(error.contains("boom"), "{error}");
    }

    #[test]
    fn a_list_reads_as_its_count_and_joins_with_strings() {
        assert_holds("local list = List({ 1, 2 }) return tostring(list) == 'List(2)' and 'have ' .. list == 'have List(2)'");
    }
}
