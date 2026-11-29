use crate::lua::api::field_setter::add_field_setter;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::sync::atomic::{AtomicU64, Ordering};

use mlua::{Function, UserData, Value as LuaValue};
use smithay::{
    desktop,
    reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode,
};

use crate::{
    lua::api::list::add_list_methods,
    core::{
        GlobalHazel,
        animation::value::ValueKind,
        drawing::drawable::DrawableParent,
        shell_window::ShellWindow,
        window_mapping::is_mapped,
    },
    lua::{
        api::{
            anim_values::animated_from_lua,
            utils::{LuaPoint, LuaSize},
            wm_drawables::{DrawableList, replace_drawables},
            wm_input_seats::Seat as LuaSeat,
            wm_window_box::WindowBox,
            wm_window_events::WindowListeners,
            wm_window_states::WindowStates,
        },
        event_handler::LuaEventHandler,
    },
    lua_eq, lua_fromlua_userdataonly, lua_typedef, with_hazel,
};

struct WindowId(u64);

impl WindowId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Default)]
pub struct WindowList {
    pub events: LuaEventHandler,
}

impl UserData for WindowList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "WindowList");
        methods.add_method("on", |lua, this, (event_name, handler): (String, Function)| {
            if event_name != "new_window" {
                return Err(mlua::Error::external(format!(
                    "wm.windows has only the \"new_window\" event, got {event_name:?}; the others are on each window: window:on(name, fn)"
                )));
            }
            this.events.add_function(lua, event_name, handler)
        });

        add_list_methods(methods, "WindowList", |_| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.all_windows().into_iter().map(Window).collect()))
        });

        methods.add_method("under", |_, _, point: LuaPoint<f64, _>| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.window_under(point.0).map(Window))
            })
        });
    }
}

lua_typedef!(WindowList => WindowList {
    extends "List<Window>";
    use new_window => Window;
    fn under(point: Point) -> Option<Window>;
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window(pub desktop::Window);

fn decoration_name(mode: Option<DecorationMode>) -> &'static str {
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
        other => Err(mlua::Error::external(format!(
            "decoration must be \"server\", \"client\" or \"none\", got {other:?}"
        ))),
    }
}

impl Window {
    pub fn close(&self) {
        self.0.request_close();
    }

    pub fn id(&self) -> u64 {
        self.0.user_data().get_or_insert(WindowId::next).0
    }

    fn request_size(&self, value: LuaValue) -> mlua::Result<()> {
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
        fields.add_field_method_get("box", |_, this| Ok(WindowBox(this.0.clone())));
        fields.add_field_method_get("size", |_, this| {
            Ok(is_mapped(&this.0).then(|| LuaSize(this.0.geometry().size)))
        });
        fields.add_field_method_get("min_size", |_, this| Ok(LuaSize(this.0.size_limits().0)));
        fields.add_field_method_get("max_size", |_, this| Ok(LuaSize(this.0.size_limits().1)));

        fields.add_field_method_get("decoration", |_, this| Ok(decoration_name(this.0.decoration_mode())));
        add_field_setter(fields, "decoration", |_, this, name: String| {
            this.0.set_decoration_mode(decoration_mode(&name)?);
            Ok(())
        });

        fields.add_field_method_get("title", |_, this| Ok(this.0.shell_title()));
        fields.add_field_method_get("app_id", |_, this| Ok(this.0.shell_app_id()));
        fields.add_field_method_get("kind", |_, _| Ok("window"));
        fields.add_field_method_get("id", |_, this| Ok(this.id()));
        fields.add_field_method_get("parent", |_, this| {
            with_hazel!(hazel => hazel.compositor.parent_of_window(&this.0).map(Window))
        });
        fields.add_field_method_get("has_content", |_, this| Ok(is_mapped(&this.0)));
        fields.add_field_method_get("focused_seats", |_, this| {
            with_hazel!(hazel => hazel
                .compositor
                .seats_focusing_window(&this.0)
                .into_iter()
                .map(LuaSeat)
                .collect::<Vec<_>>())
        });
        fields.add_field_method_get("states", |_, this| Ok(WindowStates(this.0.clone())));
        fields.add_field_method_get("drawables", |_, this| Ok(DrawableList(DrawableParent::Window(this.0.clone()))));
        add_field_setter(fields, "drawables", |_, this, value: LuaValue| replace_drawables(DrawableParent::Window(this.0.clone()), value));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Window");
        methods.add_method("close", |_, this, _: ()| {
            this.close();
            Ok(())
        });
        methods.add_method("request_size", |_, this, value: LuaValue| this.request_size(value));
        methods.add_method("on", |lua, this, (event_name, handler): (String, Function)| {
            WindowListeners::of(lua)?.0.listen(lua, this.id(), event_name, handler)
        });

        lua_eq!(methods);
    }
}

lua_fromlua_userdataonly!(Window);

lua_typedef!(Window => Window {
    let size: Option<Size>;
    let min_size: Size;
    let max_size: Size;
    let decoration: WindowDecoration;
    let title: Option<string>;
    let app_id: Option<string>;
    let kind: string;
    let id: integer;
    let parent: Option<Window>;
    let has_content: boolean;
    let focused_seats: Array<Seat>;
    let states: WindowStates;
    let drawables: DrawableList;
    event first_content(window: Window);
    event closed(window: Window);
    event title_changed(window: Window);
    event app_id_changed(window: Window);
    event parent_changed(window: Window);
    event bell(window: Window);
    event maximize_request(window: Window);
    event unmaximize_request(window: Window);
    event unfullscreen_request(window: Window);
    event minimize_request(window: Window);
    event unminimize_request(window: Window);
    event decoration_request(window: Window);
    event resized(window: Window);
    event focus(seat: Seat, focused: boolean, window: Window);
    event move_request(request: WindowDragRequest, window: Window);
    event resize_request(request: WindowDragRequest, window: Window);
    event fullscreen_request(output: Option<Output>, window: Window);
    event activation_request(token_age_ms: Option<integer>, window: Window);
    fn close() -> nil;
    fn request_size(size: Option<AnimatedOr<Size>>) -> nil;
});
