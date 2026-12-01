use std::collections::BTreeSet;

use crate::lua::{
    api::wm_drawables::register as register_drawables,
    runtime::HazelLua,
    typedefs::{
        catalogue::{Typedef, UserdataClass, base_classes, catalogue, userdata_class_typedef},
        global_descriptions,
        luals::ClassTypedef,
        lua_typedefs,
        signature::{FieldSignature, FunctionSignature, signature_name},
    },
};

fn names<'a>(signatures: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    signatures.into_iter().map(|signature| signature_name(signature).to_owned()).collect()
}

fn userdata_classes() -> Vec<UserdataClass> {
    catalogue()
        .into_iter()
        .filter_map(|typedef| match typedef {
            Typedef::Userdata(class) => Some(class),
            _ => None,
        })
        .collect()
}

fn base_class_of(typedef: &ClassTypedef) -> Option<ClassTypedef> {
    let parent = typedef.parent.as_deref()?;
    let base_name = parent.split('<').next().unwrap_or(parent);
    base_classes().into_iter().find(|base| base.name.split('<').next() == Some(base_name))
}

fn described_methods(typedef: &ClassTypedef) -> BTreeSet<String> {
    let mut methods = names(typedef.methods.iter().map(|overloads| overloads[0].as_str()));
    if typedef.events.is_some() {
        methods.insert("on".to_owned());
    }
    if let Some(base) = base_class_of(typedef) {
        methods.extend(names(base.methods.iter().map(|overloads| overloads[0].as_str())));
    }
    methods
}

fn is_drawable(typedef: &ClassTypedef) -> bool {
    typedef.parent.as_deref() == Some("Drawable")
}

#[test]
fn every_registered_method_is_described_and_every_described_method_is_registered() {
    for class in userdata_classes() {
        let (registered, _) = (class.members)();
        let typedef = userdata_class_typedef(&class, Vec::new());
        let registered: BTreeSet<String> = registered.methods.into_iter().collect();
        assert_eq!(registered, described_methods(&typedef), "methods of {}", class.name);
    }
}

#[test]
fn every_registered_field_is_described_and_every_described_field_is_registered() {
    for class in userdata_classes() {
        let (registered, _) = (class.members)();
        let typedef = userdata_class_typedef(&class, Vec::new());
        let described = names(typedef.fields.iter().map(String::as_str));
        let getters: BTreeSet<String> = registered.fields.into_iter().collect();
        if !is_drawable(&typedef) {
            assert_eq!(getters, described, "fields of {}", class.name);
        }
        for setter in registered.setters {
            assert!(described.contains(&setter), "{}.{setter} can be set but is not described", class.name);
        }
    }
}

#[test]
fn every_arithmetic_metamethod_is_described_as_an_operator() {
    let arithmetic = ["__add", "__sub", "__mul", "__div", "__unm", "__mod", "__pow", "__idiv", "__concat"];
    for class in userdata_classes() {
        let (registered, _) = (class.members)();
        let typedef = userdata_class_typedef(&class, Vec::new());
        let registered: BTreeSet<String> =
            registered.meta.into_iter().filter(|meta| arithmetic.contains(&meta.as_str())).map(|meta| meta.trim_start_matches("__").to_owned()).collect();
        let described = names(typedef.operators.iter().copied());
        assert_eq!(registered, described, "operators of {}", class.name);
    }
}

#[test]
fn every_class_turns_into_text_through_tostring_and_concat() {
    for class in userdata_classes() {
        let (registered, _) = (class.members)();
        for meta in ["__tostring", "__concat"] {
            assert!(registered.meta.iter().any(|registered| registered == meta), "{} has no {meta}", class.name);
        }
    }
}

#[test]
fn every_global_set_up_for_lua_is_described() {
    let hazel_lua = HazelLua::new_uninit();
    let before: BTreeSet<String> = hazel_lua.lua.globals().pairs::<String, mlua::Value>().map(|pair| pair.unwrap().0).collect();
    hazel_lua.init_globals().unwrap();
    let after: BTreeSet<String> = hazel_lua.lua.globals().pairs::<String, mlua::Value>().map(|pair| pair.unwrap().0).collect();
    let added: BTreeSet<String> = after.difference(&before).cloned().collect();

    let described = global_descriptions();
    let mut described_names: BTreeSet<String> = described.globals.iter().map(|global| global.name.to_owned()).collect();
    described_names.extend(described.class_functions.keys().map(|class| (*class).to_owned()));
    described_names.extend(described.constructors.keys().map(|class| (*class).to_owned()));
    let expected: BTreeSet<String> = added.into_iter().filter(|name| name != "print").collect();
    assert_eq!(expected, described_names);

    for (class, functions) in &described.class_functions {
        let registered: mlua::Table = hazel_lua.lua.globals().get(*class).unwrap();
        let registered: BTreeSet<String> = registered.pairs::<String, mlua::Value>().map(|pair| pair.unwrap().0).collect();
        assert_eq!(registered, names(functions.iter().copied()), "functions of {class}");
    }
}

#[test]
fn every_global_class_is_a_described_class() {
    let described = global_descriptions();
    let mut classes: BTreeSet<String> = userdata_classes().iter().map(|class| class.name.to_owned()).collect();
    classes.extend(base_classes().into_iter().map(|class| class.name.split('<').next().unwrap_or_default().to_owned()));
    for class in described.class_functions.keys().chain(described.constructors.keys()) {
        assert!(classes.contains(*class), "the global {class} has no class of that name");
    }
}

#[test]
fn every_described_drawable_field_can_be_read() {
    let lua = mlua::Lua::new();
    register_drawables(&lua).unwrap();
    for class in ["DrawableRect", "DrawableText"] {
        let class = userdata_classes().into_iter().find(|userdata| userdata.name == class).unwrap();
        let typedef = userdata_class_typedef(&class, Vec::new());
        let read_field: mlua::Function = lua.load(format!("local drawable = {}() return function(name) return drawable[name] end", class.name)).eval().unwrap();
        for field in names(typedef.fields.iter().map(String::as_str)) {
            if let Err(error) = read_field.call::<mlua::Value>(field.as_str()) {
                panic!("{}.{field} is described but cannot be read: {error}", class.name);
            }
        }
    }
}

fn signature_types(signature: &str) -> Vec<String> {
    let signature = FunctionSignature::parse(signature).unwrap();
    signature.params.iter().map(|param| param.lua_type).chain(signature.returns).map(str::to_owned).collect()
}

fn class_types(class: &ClassTypedef) -> Vec<String> {
    let fields = class.fields.iter().map(|field| FieldSignature::parse(field).unwrap().lua_type.to_owned());
    let events = class.events.iter().flat_map(|events| events.signatures.iter().copied());
    let methods = class.methods.iter().flatten().map(String::as_str);
    let functions = methods.chain(class.operators.iter().copied()).chain(class.constructors.iter().copied()).chain(events);
    fields.chain(functions.flat_map(signature_types)).chain(class.parent.clone()).collect()
}

fn type_names_used_and_defined() -> (Vec<String>, BTreeSet<String>) {
    let globals = global_descriptions();
    let mut used: Vec<String> = globals.globals.iter().map(|global| global.lua_type.to_owned()).collect();
    used.extend(globals.class_functions.values().flatten().flat_map(|function| signature_types(function)));
    let mut defined = BTreeSet::new();
    for typedef in catalogue() {
        let (name, types) = match typedef {
            Typedef::Alias(alias) => (alias.name.to_owned(), vec![alias.lua_type]),
            Typedef::Class(class) => (class.name.clone(), class_types(&class)),
            Typedef::Userdata(class) => (class.name.to_owned(), class_types(&userdata_class_typedef(&class, Vec::new()))),
        };
        defined.insert(name.split('<').next().unwrap_or(&name).to_owned());
        used.extend(types);
    }
    (used, defined)
}

fn capitalised_words(lua_type: &str) -> Vec<&str> {
    lua_type
        .split('"')
        .step_by(2)
        .flat_map(|unquoted| unquoted.split(|character: char| !character.is_alphanumeric() && character != '_'))
        .filter(|word| word.starts_with(|character: char| character.is_ascii_uppercase()))
        .collect()
}

#[test]
fn every_type_named_in_the_typedefs_is_defined() {
    let (used, defined) = type_names_used_and_defined();
    for lua_type in &used {
        for name in capitalised_words(lua_type) {
            assert!(name == "T" || defined.contains(name), "{name} is used but never defined, in {lua_type}");
        }
    }
}

#[test]
fn the_checked_in_typedefs_match_the_registration() {
    assert!(include_str!("../../../lua/types.lua") == lua_typedefs(), "lua/types.lua is stale; run `hazel typedefs > lua/types.lua`");
}
