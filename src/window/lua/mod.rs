pub mod events;
pub mod requests;
pub mod states;
pub mod window_box;

use mlua::{UserData, Value as LuaValue};
use smithay::{desktop, reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode};

use crate::{
    animation::{animated::Animated, lua::values::animated_from_lua, value::ValueKind},
    compositor::{GlobalHazel, Hazel},
    drawing::{
        drawable::DrawableParent,
        lua::drawables::{DrawableList, replace_drawables},
    },
    geometry::{LuaPoint, LuaSize},
    input::lua::seats::Seat as LuaSeat,
    lua::{
        collections::readonly_list::add_readonly_list_methods,
        conversions::clone_from_userdata,
        event_handler::{LuaEventHandler, add_checked_events},
        event_list::EventList,
        object_data::{DataOwner, add_data_field},
        typedefs::typed_registration::{TypedFields, TypedMethods},
        userdata::{
            field_setter::add_field_setter,
            metamethods::{add_equality_by_value, add_text_metamethods},
            unknown_fields::add_unknown_field_errors,
        },
    },
    window::{
        lua::{
            events::{WINDOW_EVENTS, WindowListeners},
            states::WindowStates,
            window_box::WindowBox,
        },
        mapping::is_mapped,
        shell_window::ShellWindow,
        weak_window_ref::WeakWindowRef,
    },
};

const WINDOW_LIST_EVENTS: EventList = EventList::only(&["new_window(window: Window)"]).with_hint("the others are on each window: window:on(name, fn)");

pub struct WindowList {
    pub events: LuaEventHandler,
}

impl Default for WindowList {
    fn default() -> Self {
        Self { events: LuaEventHandler::new("wm.windows") }
    }
}

impl UserData for WindowList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_checked_events(methods, "wm.windows", WINDOW_LIST_EVENTS, |list: &Self| &list.events);

        add_readonly_list_methods(methods, "Window", |_| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.all_windows().iter().map(Window::new).collect())));

        methods.add_typed_method("id(id: integer): Window?", |_, _, id: u64| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.windows().map(Window::new).find(|window| window.id() == id)))
        });

        methods.add_typed_method("under(point: Point): Window?", |_, _, point: LuaPoint| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.window_under(point.0).map(|window| Window::new(&window))))
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window(pub WeakWindowRef);

impl Window {
    pub fn new(window: &desktop::Window) -> Self {
        Self(WeakWindowRef::new(window))
    }

    pub fn upgrade(&self) -> Option<desktop::Window> {
        self.0.upgrade()
    }

    pub fn query_unless_gone<R>(&self, query: impl FnOnce(&mut Hazel, &desktop::Window) -> R) -> mlua::Result<Option<R>> {
        let Some(window) = self.upgrade() else { return Ok(None) };
        GlobalHazel::with(|hazel| Some(query(hazel, &window)))
    }

    pub fn change_unless_gone(&self, change: impl FnOnce(&mut Hazel, &desktop::Window)) -> mlua::Result<()> {
        self.query_unless_gone(change).map(drop)
    }

    pub fn text_with_kind(&self, kind: &str) -> String {
        let Some(window) = self.upgrade() else { return format!("{kind}(gone)") };
        let app_id = window.last_known_app_id();
        let title = window.last_known_title().map(|title| format!("{title:?}"));
        let names: Vec<String> = app_id.into_iter().chain(title).collect();
        format!("{kind}({})", names.join(" "))
    }
}

const fn decoration_name(mode: Option<DecorationMode>) -> &'static str {
    match mode {
        Some(DecorationMode::ServerSide) => "server",
        Some(DecorationMode::ClientSide) => "client",
        _ => "none",
    }
}

fn decoration_mode(name: &str) -> mlua::Result<Option<DecorationMode>> {
    match name {
        "server" => Ok(Some(DecorationMode::ServerSide)),
        "client" => Ok(Some(DecorationMode::ClientSide)),
        "none" => Ok(None),
        other => Err(mlua::Error::external(format!("decoration must be \"server\", \"client\" or \"none\", got {other:?}"))),
    }
}

impl Window {
    pub fn close(&self) {
        if let Some(window) = self.upgrade() {
            window.request_close();
        }
    }

    pub fn id(&self) -> u64 {
        self.0.id()
    }

    fn request_size(&self, arguments: mlua::MultiValue) -> mlua::Result<()> {
        let Some(value) = arguments.into_iter().next() else {
            return self.change_unless_gone(|hazel, window| {
                let size = hazel.compositor.window_draw_size_animation(window).target();
                hazel.compositor.set_window_client_size(window, Animated::fixed(size));
            });
        };
        match value {
            LuaValue::Nil => self.change_unless_gone(|hazel, window| hazel.compositor.stop_window_client_size(window)),
            value => {
                let size = animated_from_lua(&value, Some(ValueKind::Size))?;
                self.change_unless_gone(|hazel, window| hazel.compositor.set_window_client_size(window, size))
            }
        }
    }
}

impl UserData for Window {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        add_data_field(fields, "data: table # kept through reloads; nil once the window is gone", |this: &Self| DataOwner::Window(this.0.clone()));
        fields.add_typed_field(
            "box: WindowBox # the drawn geometry; reading a field gives an Animated, a plain value assigned reads back settled; every field reads nil once the window is gone",
            |_, this| Ok(WindowBox(this.clone())),
        );
        fields.add_typed_field("size: Size?", |_, this| Ok(this.upgrade().filter(is_mapped).map(|window| LuaSize::of(window.geometry().size))));
        fields.add_typed_field("min_size: Size # nil once the window is gone", |_, this| Ok(this.upgrade().map(|window| LuaSize::of(window.size_limits().0))));
        fields.add_typed_field("max_size: Size # nil once the window is gone", |_, this| Ok(this.upgrade().map(|window| LuaSize::of(window.size_limits().1))));

        fields.add_typed_field("decoration: WindowDecoration # nil once the window is gone", |_, this| {
            Ok(this.upgrade().map(|window| decoration_name(window.decoration_mode())))
        });
        add_field_setter(fields, "decoration", |_, this, name: String| {
            let mode = decoration_mode(&name)?;
            if let Some(window) = this.upgrade() {
                window.set_decoration_mode(mode);
            }
            Ok(())
        });

        fields.add_typed_field("title: string?", |_, this| Ok(this.upgrade().and_then(|window| window.last_known_title())));
        fields.add_typed_field("app_id: string?", |_, this| Ok(this.upgrade().and_then(|window| window.last_known_app_id())));
        fields.add_typed_field("kind: \"window\"", |_, _| Ok("window"));
        fields.add_typed_field("id: integer", |_, this| Ok(this.id()));
        fields.add_typed_field("parent: Window?", |_, this| {
            let parent = this.query_unless_gone(|hazel, window| hazel.compositor.parent_of_window(window).map(|parent| Self::new(&parent)))?;
            Ok(parent.flatten())
        });
        fields.add_typed_field("has_content: boolean", |_, this| Ok(this.upgrade().is_some_and(|window| is_mapped(&window))));
        fields.add_typed_field("focused_seats: Seat[]", |_, this| {
            let seats = this.query_unless_gone(|hazel, window| hazel.compositor.seats_focusing_window(window).into_iter().map(LuaSeat).collect::<Vec<_>>())?;
            Ok(seats.unwrap_or_default())
        });
        fields.add_typed_field("states: WindowStates", |_, this| Ok(WindowStates(this.clone())));
        fields.add_typed_field("drawables: DrawableList", |_, this| Ok(DrawableList(DrawableParent::Window(this.0.clone()))));
        add_field_setter(fields, "drawables", |_, this, value: LuaValue| replace_drawables(&DrawableParent::Window(this.0.clone()), value));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Window");
        add_text_metamethods(methods, |_, this| Ok(this.text_with_kind("Window")));
        methods.add_typed_method("close()", |_, this, (): ()| {
            this.close();
            Ok(())
        });
        methods.add_typed_method("request_size(size: AnimatedOr<Size>?)", |_, this, arguments: mlua::MultiValue| this.request_size(arguments));
        methods.add_events(WINDOW_EVENTS, |lua, this, event_name, handler| WindowListeners::of(lua)?.listen(lua, this.id(), event_name, handler));

        add_equality_by_value(methods);
    }
}

impl mlua::FromLua for Window {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        clone_from_userdata(value, "Window")
    }
}
