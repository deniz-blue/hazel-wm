use std::fmt::Write;

use crate::lua::{
    event_list::EventList,
    typedefs::signature::{FieldSignature, FunctionSignature},
};

#[derive(Default)]
pub struct ClassTypedef {
    pub name: String,
    pub description: Option<&'static str>,
    pub parent: Option<String>,
    pub fields: Vec<String>,
    pub integer_index_type: Option<String>,
    pub operators: Vec<&'static str>,
    pub constructors: Vec<&'static str>,
    pub functions: Vec<&'static str>,
    pub methods: Vec<Vec<String>>,
    pub events: Option<EventList>,
}

pub struct GlobalTypedef {
    pub name: &'static str,
    pub lua_type: &'static str,
}

pub struct AliasTypedef {
    pub name: &'static str,
    pub lua_type: String,
    pub description: Option<&'static str>,
}

fn parsed<T>(result: Result<T, String>) -> T {
    result.unwrap_or_else(|error| panic!("a Lua typedef is malformed: {error}"))
}

fn write_description(out: &mut String, description: Option<&str>) {
    if let Some(description) = description {
        let _ = writeln!(out, "--- {description}");
    }
}

fn write_function(out: &mut String, owner: &str, separator: char, signatures: &[impl AsRef<str>], self_type: Option<&str>) {
    let [first, overloads @ ..] = signatures else { return };
    let signature = parsed(FunctionSignature::parse(first.as_ref()));
    write_description(out, signature.description);
    if let Some(generics) = signature.generics {
        let _ = writeln!(out, "---@generic {generics}");
    }
    for param in &signature.params {
        let _ = writeln!(out, "---@param {} {}", param.name, param.lua_type);
    }
    if let Some(returns) = signature.returns {
        let _ = writeln!(out, "---@return {returns}");
    }
    for overload in overloads {
        let _ = writeln!(out, "---@overload {}", parsed(FunctionSignature::parse(overload.as_ref())).lua_fun_type(self_type));
    }
    let _ = writeln!(out, "function {owner}{separator}{}({}) end\n", signature.name, signature.param_names());
}

fn write_events(out: &mut String, class: &str, events: &EventList) {
    for event in events.signatures {
        let event = parsed(FunctionSignature::parse(event));
        let _ = writeln!(out, "---@param event \"{}\"", event.name);
        let _ = writeln!(out, "---@param callback {}", event.lua_fun_type(None));
        let _ = writeln!(out, "---@return fun() unlisten");
        let _ = writeln!(out, "function {class}:on(event, callback) end\n");
    }
    if events.takes_any_name {
        let _ = writeln!(out, "---@param event string");
        let _ = writeln!(out, "---@param callback fun(...: any)");
        let _ = writeln!(out, "---@return fun() unlisten");
        let _ = writeln!(out, "function {class}:on(event, callback) end\n");
    }
}

impl ClassTypedef {
    const fn has_table(&self) -> bool {
        !self.methods.is_empty() || self.events.is_some() || self.is_global()
    }

    const fn is_global(&self) -> bool {
        !self.constructors.is_empty() || !self.functions.is_empty()
    }

    pub fn write(&self, out: &mut String) {
        write_description(out, self.description);
        match &self.parent {
            Some(parent) => {
                let _ = writeln!(out, "---@class {} : {parent}", self.name);
            }
            None => {
                let _ = writeln!(out, "---@class {}", self.name);
            }
        }
        for field in &self.fields {
            let field = parsed(FieldSignature::parse(field));
            match field.description {
                Some(description) => {
                    let _ = writeln!(out, "---@field {} {} {description}", field.name, field.lua_type);
                }
                None => {
                    let _ = writeln!(out, "---@field {} {}", field.name, field.lua_type);
                }
            }
        }
        if let Some(item_type) = &self.integer_index_type {
            let _ = writeln!(out, "---@field [integer] {item_type}");
        }
        for operator in &self.operators {
            let operator = parsed(FunctionSignature::parse(operator));
            let operands: Vec<_> = operator.params.iter().map(|param| param.lua_type).collect();
            let operands = if operands.is_empty() { String::new() } else { format!("({})", operands.join(", ")) };
            let _ = writeln!(out, "---@operator {}{operands}: {}", operator.name, operator.returns.unwrap_or("nil"));
        }
        for constructor in &self.constructors {
            let _ = writeln!(out, "---@overload {}", parsed(FunctionSignature::parse(constructor)).lua_fun_type(None));
        }
        if !self.has_table() {
            out.push('\n');
            return;
        }
        let table = self.name.split('<').next().unwrap_or(&self.name);
        let scope = if self.is_global() { "" } else { "local " };
        let _ = writeln!(out, "{scope}{table} = {{}}\n");
        for function in &self.functions {
            write_function(out, table, '.', &[function], None);
        }
        for method in &self.methods {
            write_function(out, table, ':', method, Some(&self.name));
        }
        if let Some(events) = &self.events {
            write_events(out, table, events);
        }
    }
}

impl GlobalTypedef {
    pub fn write(&self, out: &mut String) {
        let _ = writeln!(out, "---@type {}\n{} = nil\n", self.lua_type, self.name);
    }
}

impl AliasTypedef {
    pub fn write(&self, out: &mut String) {
        write_description(out, self.description);
        let _ = writeln!(out, "---@alias {} {}", self.name, self.lua_type);
    }
}
