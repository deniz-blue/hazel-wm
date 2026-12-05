use std::collections::HashSet;

use mlua::{Function, Lua, Table, Value};

use crate::{
    lua::{collections::list::is_list, instruction_budget::run_lua_entry},
    stall_log::{self, Work},
};

const REMOTE_CHUNK_SOURCE: &str = "socket";
const SHOWN_TABLE_DEPTH: usize = 3;
const SHOWN_TABLE_ITEMS: usize = 50;

fn compile_remote_chunk(lua: &Lua, chunk: &str) -> mlua::Result<Function> {
    let name = format!("={REMOTE_CHUNK_SOURCE}");
    match lua.load(format!("return {chunk}")).set_name(&name).into_function() {
        Ok(function) => Ok(function),
        Err(_) => lua.load(chunk).set_name(&name).into_function(),
    }
}

pub fn run_remote_chunk(lua: &Lua, chunk: &str) -> Result<String, String> {
    stall_log::warn_if_slow(Work::LuaSocketChunk, || run_lua_entry(lua, REMOTE_CHUNK_SOURCE, || shown_results(lua, chunk))).map_err(|error| error.to_string())
}

fn shown_results(lua: &Lua, chunk: &str) -> mlua::Result<String> {
    let function = compile_remote_chunk(lua, chunk)?;
    let results = call_packing_results(lua, &function)?;
    let shown = results.iter().map(|value| show_value(lua, value, true)).collect::<mlua::Result<Vec<_>>>()?;
    Ok(shown.join("\t"))
}

// mlua 0.11 reads a call's results without growing the Lua stack, so many string or table results abort Lua's stack check.
fn call_packing_results(lua: &Lua, function: &Function) -> mlua::Result<Vec<Value>> {
    let pack_results: Function =
        lua.load("local chunk = ... return (function(...) return { n = select('#', ...), ... } end)(chunk())").set_name("=socket results").into_function()?;
    let packed: Table = pack_results.call(function)?;
    let count: usize = packed.raw_get("n")?;
    (1..=count).map(|index| packed.raw_get(index)).collect()
}

fn shows_contents(lua: &Lua, table: &Table) -> bool {
    table.metatable().is_none() || is_list(lua, table)
}

fn show_value(lua: &Lua, value: &Value, at_top: bool) -> mlua::Result<String> {
    match value {
        Value::String(text) if at_top => Ok(text.to_string_lossy()),
        Value::String(text) => Ok(format!("{:?}", text.to_string_lossy())),
        Value::Table(table) if shows_contents(lua, table) => {
            let mut shown = String::new();
            show_table(lua, table, 0, &mut HashSet::new(), &mut shown)?;
            Ok(shown)
        }
        other => lua.globals().get::<Function>("tostring")?.call::<String>(other),
    }
}

fn is_identifier(key: &str) -> bool {
    let mut characters = key.chars();
    characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn show_table(lua: &Lua, table: &Table, depth: usize, seen: &mut HashSet<usize>, shown: &mut String) -> mlua::Result<()> {
    if !seen.insert(table.to_pointer() as usize) {
        shown.push_str("{ <cycle> }");
        return Ok(());
    }
    if depth >= SHOWN_TABLE_DEPTH {
        shown.push_str("{ ... }");
        return Ok(());
    }
    let length = table.raw_len();
    let mut items = vec![];
    for index in 1..=length.min(SHOWN_TABLE_ITEMS) {
        items.push(show_nested(lua, &table.raw_get(index)?, depth, seen)?);
    }
    let mut named = vec![];
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair?;
        if let Value::Integer(index) = key
            && index >= 1
            && (index as usize) <= length
        {
            continue;
        }
        let key = match &key {
            Value::String(text) if is_identifier(&text.to_string_lossy()) => text.to_string_lossy(),
            other => format!("[{}]", show_nested(lua, other, depth, seen)?),
        };
        named.push((key, value));
    }
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let hidden = (length.saturating_sub(SHOWN_TABLE_ITEMS)) + named.len().saturating_sub(SHOWN_TABLE_ITEMS.saturating_sub(items.len()));
    for (key, value) in named.into_iter().take(SHOWN_TABLE_ITEMS.saturating_sub(items.len())) {
        items.push(format!("{key} = {}", show_nested(lua, &value, depth, seen)?));
    }
    if hidden > 0 {
        items.push(format!("... {hidden} more"));
    }
    seen.remove(&(table.to_pointer() as usize));
    if items.is_empty() {
        shown.push_str("{}");
    } else {
        shown.push_str("{ ");
        shown.push_str(&items.join(", "));
        shown.push_str(" }");
    }
    Ok(())
}

fn show_nested(lua: &Lua, value: &Value, depth: usize, seen: &mut HashSet<usize>) -> mlua::Result<String> {
    match value {
        Value::Table(table) if shows_contents(lua, table) => {
            let mut shown = String::new();
            show_table(lua, table, depth + 1, seen, &mut shown)?;
            Ok(shown)
        }
        other => show_value(lua, other, false),
    }
}

#[cfg(test)]
mod tests {
    use mlua::{LuaOptions, StdLib};

    use super::*;
    use crate::lua::{collections::list::create_list_constructor, event_handler::LuaEventHandler, instruction_budget::InstructionBudget};

    fn lua() -> Lua {
        let lua = Lua::new_with(StdLib::ALL_SAFE, LuaOptions::new().catch_rust_panics(false)).unwrap();
        InstructionBudget::install(&lua, LuaEventHandler::new("wm")).unwrap();
        lua
    }

    #[test]
    fn an_expression_is_returned_and_statements_run() {
        let lua = lua();
        assert_eq!(run_remote_chunk(&lua, "1 + 1").unwrap(), "2");
        assert_eq!(run_remote_chunk(&lua, "x = 5").unwrap(), "");
        assert_eq!(run_remote_chunk(&lua, "x, 'a b', nil").unwrap(), "5\ta b\tnil");
        assert_eq!(run_remote_chunk(&lua, "local y = x * 2\nreturn y").unwrap(), "10");
    }

    #[test]
    fn tables_are_shown_with_their_contents() {
        let lua = lua();
        assert_eq!(
            run_remote_chunk(&lua, "{ 1, 'two', { z = true }, name = 'n', ['a b'] = 3 }").unwrap(),
            r#"{ 1, "two", { z = true }, ["a b"] = 3, name = "n" }"#
        );
        assert_eq!(run_remote_chunk(&lua, "{}").unwrap(), "{}");
        let cyclic = run_remote_chunk(&lua, "local t = {} t.self = t return t").unwrap();
        assert_eq!(cyclic, "{ self = { <cycle> } }");
        assert_eq!(run_remote_chunk(&lua, "{{{{1}}}}").unwrap(), "{ { { { ... } } } }");
        assert!(run_remote_chunk(&lua, "local t = {} for i = 1, 80 do t[i] = i end return t").unwrap().ends_with("50, ... 30 more }"));
    }

    #[test]
    fn a_list_is_shown_with_its_contents() {
        let lua = lua();
        lua.globals().set("List", create_list_constructor(&lua).unwrap()).unwrap();
        assert_eq!(run_remote_chunk(&lua, "List({ 'a', List({ 2 }) })").unwrap(), r#"{ "a", { 2 } }"#);
    }

    #[test]
    fn a_chunk_may_return_many_strings_and_tables() {
        let lua = lua();
        let shown = run_remote_chunk(&lua, "local words = {} for i = 1, 300 do words[i] = 'w' .. i end return table.unpack(words)").unwrap();
        assert_eq!(shown.split('\t').count(), 300);
        assert!(shown.ends_with("w299\tw300"), "{shown}");
        let tables = run_remote_chunk(&lua, "local all = {} for i = 1, 40 do all[i] = { i } end return table.unpack(all)").unwrap();
        assert!(tables.starts_with("{ 1 }\t{ 2 }") && tables.ends_with("{ 40 }"), "{tables}");
    }

    #[test]
    fn errors_come_back_with_a_traceback_and_the_state_keeps_working() {
        let lua = lua();
        let error = run_remote_chunk(&lua, "local function f() error('boom') end f()").unwrap_err();
        assert!(error.contains("socket:1: boom") && error.contains("stack traceback"), "{error}");
        assert!(run_remote_chunk(&lua, "this is not lua").unwrap_err().contains("syntax error"));
        let overrun = run_remote_chunk(&lua, "while true do end").unwrap_err();
        assert!(overrun.contains("socket ran over its instruction budget"), "{overrun}");
        assert_eq!(run_remote_chunk(&lua, "'still here'").unwrap(), "still here");
    }
}
