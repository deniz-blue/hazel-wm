use std::{cell::RefCell, collections::HashMap};

use mlua::{Function, Lua, RegistryKey, UserData};
use smithay::input::Seat;
use tracing::error;

use crate::{
    clipboard::{self, ClipboardChange, FinishedRead},
    compositor::{GlobalHazel, Hazel},
    input::lua::seats::Seat as LuaSeat,
    lua::{
        callback_errors::report_callback_error,
        event_handler::LuaEventHandler,
        event_list::EventList,
        instruction_budget::run_lua_entry,
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{metamethods::add_text_metamethods, unknown_fields::add_unknown_field_errors},
    },
    stall_log::{self, Work},
};

const SEAT_CLIPBOARD_EVENTS: EventList = EventList::only(&["changed(offer: ClipboardOffer?)"]);

#[derive(Default)]
pub struct ClipboardCallbacks {
    listeners_by_seat: RefCell<HashMap<String, LuaEventHandler>>,
    pending_reads: RefCell<HashMap<u64, RegistryKey>>,
}

impl ClipboardCallbacks {
    fn listeners_of(&self, seat: &str) -> LuaEventHandler {
        self.listeners_by_seat.borrow_mut().entry(seat.to_owned()).or_insert_with(|| LuaEventHandler::new("seat clipboard")).clone()
    }

    pub fn deliver_changes(&self, lua: &Lua, changes: Vec<ClipboardChange>) {
        for change in changes {
            let Some(listeners) = self.listeners_by_seat.borrow().get(&change.seat).cloned() else { continue };
            let offer = change.offer.map(ClipboardOffer);
            if let Err(e) = listeners.emit_with(lua, "changed", offer) {
                error!("Clipboard change could not reach Lua: {e}");
            }
        }
    }

    pub fn deliver_reads(&self, lua: &Lua, reads: Vec<FinishedRead>) {
        for read in reads {
            let Some(key) = self.pending_reads.borrow_mut().remove(&read.request) else {
                continue;
            };
            let callback = lua.registry_value::<Function>(&key);
            let _ = lua.remove_registry_value(key);
            let Ok(callback) = callback else { continue };
            let called = stall_log::warn_if_slow(Work::LuaClipboardCallback, || match read.result {
                Ok(bytes) => lua.create_string(&bytes).and_then(|data| run_lua_entry(lua, "clipboard", || callback.call::<()>((data, mlua::Nil)))),
                Err(reason) => run_lua_entry(lua, "clipboard", || callback.call::<()>((mlua::Nil, reason))),
            });
            if let Err(e) = called {
                report_callback_error(lua, "Error in clipboard read callback", &e);
            }
        }
    }

    fn start_read(&self, lua: &Lua, offer: u64, mime_type: &str, limit: usize, callback: Function) -> mlua::Result<()> {
        let key = lua.create_registry_value(callback)?;
        GlobalHazel::try_with(|hazel| {
            let request = hazel.compositor.clipboard.next_id();
            self.pending_reads.borrow_mut().insert(request, key);
            hazel.start_clipboard_read(request, offer, mime_type, limit);
            Ok(())
        })
    }
}

fn seat_named(name: &str) -> Option<LuaSeat> {
    GlobalHazel::try_with(|hazel| Ok(hazel.compositor.seats.get(name).cloned().map(LuaSeat))).ok().flatten()
}

fn contents_from_table(table: &mlua::Table) -> mlua::Result<Vec<(String, Vec<u8>)>> {
    let mut entries = table
        .pairs::<String, mlua::String>()
        .map(|pair| pair.map(|(mime_type, data)| (mime_type, data.as_bytes().to_vec())))
        .collect::<mlua::Result<Vec<_>>>()?;
    if entries.iter().any(|(mime_type, _)| mime_type.is_empty()) {
        return Err(mlua::Error::external("a mime type must not be empty"));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

pub struct SeatClipboard(pub Seat<Hazel>);

impl UserData for SeatClipboard {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("current: ClipboardOffer?", |_, this| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.clipboard.current(this.0.name()).cloned().map(ClipboardOffer)))
        });
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "SeatClipboard");
        add_text_metamethods(methods, |_, this| Ok(format!("SeatClipboard({})", this.0.name())));

        methods.add_typed_method("set(contents: table<string, string>) # mime type to data", |_, this, contents: mlua::Table| {
            let entries = contents_from_table(&contents)?;
            GlobalHazel::try_with(|hazel| {
                hazel.set_clipboard_contents(&this.0, entries);
                Ok(())
            })
        });

        methods.add_events(SEAT_CLIPBOARD_EVENTS, |lua, this, event_name, handler| {
            if event_name != "changed" {
                return Err(mlua::Error::external(format!("a seat's clipboard has only the \"changed\" event, got {event_name:?}")));
            }
            let clipboard = GlobalHazel::try_with(|hazel| Ok(hazel.wm().clipboard.clone()))?;
            clipboard.listeners_of(this.0.name()).add_function(lua, event_name, handler)
        });
    }
}

#[derive(Clone)]
pub struct ClipboardOffer(pub clipboard::ClipboardOffer);

impl UserData for ClipboardOffer {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("mime_types: string[]", |_, this| Ok(this.0.mime_types.clone()));
        fields.add_typed_field("origin: \"wayland\"|\"lua\"", |_, this| Ok(this.0.origin.name()));
        fields.add_typed_field("seat: Seat?", |_, this| Ok(seat_named(&this.0.seat)));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "ClipboardOffer");
        add_text_metamethods(methods, |_, this| Ok(format!("ClipboardOffer({})", this.0.mime_types.join(", "))));

        methods.add_typed_method("is_current(): boolean", |_, this, ()| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.clipboard.current(&this.0.seat).is_some_and(|current| current.id == this.0.id)))
        });

        methods.add_typed_method(
            "read(mime_type: string, max_bytes: integer, callback: fun(data: string?, error: string?))",
            |lua, this, (mime_type, max_bytes, callback): (String, usize, Function)| {
                let clipboard = GlobalHazel::try_with(|hazel| Ok(hazel.wm().clipboard.clone()))?;
                clipboard.start_read(lua, this.0.id, &mime_type, max_bytes, callback)
            },
        );
    }
}

impl Hazel {
    pub fn deliver_clipboard_events(&mut self) {
        let changes = self.compositor.clipboard.take_changes();
        let reads = self.compositor.clipboard.take_finished_reads();
        let clipboard = self.wm().clipboard.clone();
        clipboard.deliver_changes(&self.lua.lua, changes);
        clipboard.deliver_reads(&self.lua.lua, reads);
    }
}
