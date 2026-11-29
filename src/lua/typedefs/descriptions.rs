use std::cell::RefCell;

use crate::lua::event_list::EventList;

#[derive(Clone, Debug)]
pub enum Description {
    Field(String),
    Method(Vec<&'static str>),
    Operator(Vec<&'static str>),
    Events(EventList),
    Parent(String),
    Global { name: &'static str, lua_type: &'static str },
    GlobalFunction { table: &'static str, signature: &'static str },
    Constructor { class: &'static str, signatures: &'static [&'static str] },
}

thread_local! {
    static RECORDED: RefCell<Option<Vec<Description>>> = const { RefCell::new(None) };
}

pub fn describe(description: impl FnOnce() -> Description) {
    RECORDED.with_borrow_mut(|recorded| {
        if let Some(recorded) = recorded {
            recorded.push(description());
        }
    });
}

pub fn record_descriptions<R>(register: impl FnOnce() -> R) -> (R, Vec<Description>) {
    let outer = RECORDED.replace(Some(Vec::new()));
    let result = register();
    let recorded = RECORDED.replace(outer).unwrap_or_default();
    (result, recorded)
}
