pub mod events;
pub mod requests;
pub mod states;
pub mod window_box;

use std::sync::atomic::{AtomicU64, Ordering};

use mlua::{UserData, Value as LuaValue};
use smithay::{desktop, reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode};

use crate::{
    core::{
        GlobalHazel,
        animation::{animated::Animated, value::ValueKind},
        drawing::drawable::DrawableParent,
        window::{mapping::is_mapped, shell_window::ShellWindow},
    },
    lua::{
        api::{
            anim_values::animated_from_lua,
            drawables::{DrawableList, replace_drawables},
            field_setter::add_field_setter,
            geometry::{LuaPoint, LuaSize},
            input::seats::Seat as LuaSeat,
            metamethods::{add_equality_by_value, add_text_metamethods},
            readonly_list::add_readonly_list_methods,
            unknown_fields::add_unknown_field_errors,
            window::{
                events::{WINDOW_EVENTS, WindowListeners},
                states::WindowStates,
                window_box::WindowBox,
            },
        },
        event_handler::LuaEventHandler,
        event_list::EventList,
        ext::clone_from_userdata,
        object_data::{DataOwner, add_data_field},
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
    with_hazel,
};

const WINDOW_LIST_EVENTS: EventList = EventList::only(&["new_window(window: Window)"]);

struct WindowId(u64);

impl WindowId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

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
        methods.add_events(WINDOW_LIST_EVENTS, |lua, this, event_name, handler| {
            if event_name != "new_window" {
                return Err(mlua::Error::external(format!(
                    "wm.windows has only the \"new_window\" event, got {event_name:?}; the others are on each window: window:on(name, fn)"
                )));
            }
            this.events.add_function(lua, event_name, handler)
        });

        add_readonly_list_methods(methods, "Window", |_| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.all_windows().into_iter().map(Window).collect())));

        methods.add_typed_method("id(id: integer): Window?", |_, _, id: u64| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.windows().cloned().map(Window).find(|window| window.id() == id)))
        });

        methods.add_typed_method("under(point: Point): Window?", |_, _, point: LuaPoint| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.window_under(point.0).map(Window)))
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window(pub desktop::Window);

impl Window {
    pub fn text_with_kind(&self, kind: &str) -> String {
        let app_id = self.0.shell_app_id();
        let title = self.0.shell_title().map(|title| format!("{title:?}"));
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
        self.0.request_close();
    }

    pub fn id(&self) -> u64 {
        self.0.user_data().get_or_insert(WindowId::next).0
    }

    fn request_size(&self, arguments: mlua::MultiValue) -> mlua::Result<()> {
        let Some(value) = arguments.into_iter().next() else {
            return with_hazel!(hazel => {
                let size = hazel.compositor.window_draw_size_animation(&self.0).target();
                hazel.compositor.set_window_client_size(&self.0, Animated::fixed(size));
            });
        };
        match value {
            LuaValue::Nil => with_hazel!(hazel => hazel.compositor.stop_window_client_size(&self.0)),
            value => {
                let size = animated_from_lua(&value, Some(ValueKind::Size))?;
                with_hazel!(hazel => hazel.compositor.set_window_client_size(&self.0, size))
            }
        }
    }
}

impl UserData for Window {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        add_data_field(fields, "data: table # kept through reloads; nil once the window is gone", |this: &Self| DataOwner::Window(this.0.clone()));
        fields
            .add_typed_field("box: WindowBox # the drawn geometry; reading a field gives an Animated, a plain value assigned reads back settled", |_, this| {
                Ok(WindowBox(this.0.clone()))
            });
        fields.add_typed_field("size: Size?", |_, this| Ok(is_mapped(&this.0).then(|| LuaSize::of(this.0.geometry().size))));
        fields.add_typed_field("min_size: Size", |_, this| Ok(LuaSize::of(this.0.size_limits().0)));
        fields.add_typed_field("max_size: Size", |_, this| Ok(LuaSize::of(this.0.size_limits().1)));

        fields.add_typed_field("decoration: WindowDecoration", |_, this| Ok(decoration_name(this.0.decoration_mode())));
        add_field_setter(fields, "decoration", |_, this, name: String| {
            this.0.set_decoration_mode(decoration_mode(&name)?);
            Ok(())
        });

        fields.add_typed_field("title: string?", |_, this| Ok(this.0.shell_title()));
        fields.add_typed_field("app_id: string?", |_, this| Ok(this.0.shell_app_id()));
        fields.add_typed_field("kind: \"window\"", |_, _| Ok("window"));
        fields.add_typed_field("id: integer", |_, this| Ok(this.id()));
        fields.add_typed_field("parent: Window?", |_, this| with_hazel!(hazel => hazel.compositor.parent_of_window(&this.0).map(Window)));
        fields.add_typed_field("has_content: boolean", |_, this| Ok(is_mapped(&this.0)));
        fields.add_typed_field("focused_seats: Seat[]", |_, this| {
            with_hazel!(hazel => hazel
                .compositor
                .seats_focusing_window(&this.0)
                .into_iter()
                .map(LuaSeat)
                .collect::<Vec<_>>())
        });
        fields.add_typed_field("states: WindowStates", |_, this| Ok(WindowStates(this.0.clone())));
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
        methods.add_events(WINDOW_EVENTS, |lua, this, event_name, handler| WindowListeners::of(lua)?.0.listen(lua, this.id(), event_name, handler));

        add_equality_by_value(methods);
    }
}

impl mlua::FromLua for Window {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        clone_from_userdata(value, "Window")
    }
}
