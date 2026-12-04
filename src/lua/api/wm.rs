use std::{path::PathBuf, rc::Rc};

use mlua::{Table, UserData};

use crate::{
    core::{
        GlobalHazel,
        blur::LARGEST_BLUR_RADIUS,
        drawing::drawable::DrawableParent,
        processes::{import_environment, is_valid_name},
        screenshot::ScreenshotRequest,
    },
    lua::{
        api::{
            backdrop_color::add_backdrop_color_field,
            clipboard::ClipboardCallbacks,
            drawables::{DrawableList, replace_drawables},
            field_setter::add_field_setter,
            geometry::lua_number,
            input::Input,
            layers::LayerList,
            metamethods::add_text_metamethods,
            option_tables::single_boolean_option,
            output::{Output as LuaOutput, OutputList},
            process_observers::ProcessObservers,
            session_lock::SessionLock,
            timers::LuaTimers,
            unknown_fields::add_unknown_field_errors,
            window::WindowList,
        },
        compositor_dir::config_dir,
        event_handler::LuaEventHandler,
        event_list::EventList,
        instruction_budget::InstructionBudget,
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

pub const DATA_REGISTRY_KEY: &str = "hazel.data";

const WM_EVENTS: EventList = EventList::and_any_name(&[
    "ready(wm: Wm)",
    "unload(wm: Wm)",
    "session_locked(wm: Wm)",
    "session_unlocked(wm: Wm)",
    "tick(wm: Wm)",
    "overrun(info: OverrunInfo, wm: Wm)",
]);

pub struct Wm {
    pub events: LuaEventHandler,
    pub input: Rc<Input>,
    pub clipboard: Rc<ClipboardCallbacks>,
    session_lock: Rc<SessionLock>,
    pub windows: Rc<WindowList>,
    pub layers: Rc<LayerList>,
    pub outputs: Rc<OutputList>,
    pub timers: Rc<LuaTimers>,
    pub processes: Rc<ProcessObservers>,
    is_reload: bool,
    compositor_dir: PathBuf,
}

impl Wm {
    pub fn new(is_reload: bool, compositor_dir: PathBuf) -> Self {
        Self {
            events: LuaEventHandler::new("wm"),
            input: Rc::default(),
            clipboard: Rc::default(),
            session_lock: Rc::default(),
            windows: Rc::default(),
            layers: Rc::default(),
            outputs: Rc::default(),
            timers: Rc::default(),
            processes: Rc::default(),
            is_reload,
            compositor_dir,
        }
    }
}

impl Default for Wm {
    fn default() -> Self {
        Self::new(false, PathBuf::new())
    }
}

fn instruction_budget(lua: &mlua::Lua) -> mlua::Result<Rc<InstructionBudget>> {
    lua.app_data_ref::<Rc<InstructionBudget>>().map(|budget| budget.clone()).ok_or_else(|| mlua::Error::external("this Lua state has no instruction budget"))
}

fn environment_assignments(variables: &Table) -> mlua::Result<Vec<(String, String)>> {
    variables
        .pairs::<String, String>()
        .map(|pair| {
            let (name, value) = pair?;
            if is_valid_name(&name) { Ok((name, value)) } else { Err(mlua::Error::external(format!("{name:?} is not an environment variable name"))) }
        })
        .collect()
}

impl UserData for Wm {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("name: string", |_, _| Ok("Hazel"));
        fields.add_typed_field("input: Input", |_, this| Ok(this.input.clone()));
        fields.add_typed_field("session_lock: SessionLock", |_, this| Ok(this.session_lock.clone()));
        fields.add_typed_field("windows: WindowList", |_, this| Ok(this.windows.clone()));
        fields.add_typed_field("layers: LayerList", |_, this| Ok(this.layers.clone()));
        fields.add_typed_field("outputs: OutputList", |_, this| Ok(this.outputs.clone()));
        fields.add_typed_field("drawables: DrawableList", |_, _| Ok(DrawableList(DrawableParent::Desktop)));
        add_field_setter(fields, "drawables", |_, _, value: mlua::Value| replace_drawables(&DrawableParent::Desktop, value));
        add_backdrop_color_field(
            fields,
            "backdrop_color: AnimatedOr<Color|string> # what shows where nothing is drawn, on every output; the default is #1a1a1a",
            |compositor| &mut compositor.backdrop,
        );
        fields.add_typed_field(
            "blur_radius: number # how far the blur behind surfaces that ask for one reaches, in logical pixels; 0 turns blur off, the default is 24",
            |_, _| GlobalHazel::try_with(|hazel| Ok(lua_number(hazel.compositor.blur.radius))),
        );
        add_field_setter(fields, "blur_radius", |_, _, radius: f64| {
            if !(0.0..=LARGEST_BLUR_RADIUS).contains(&radius) {
                return Err(mlua::Error::external(format!("wm.blur_radius must be between 0 and {LARGEST_BLUR_RADIUS}, got {radius}")));
            }
            GlobalHazel::try_with(|hazel| {
                hazel.compositor.blur.radius = radius;
                Ok(())
            })
        });
        fields.add_typed_field("is_reload: boolean", |_, this| Ok(this.is_reload));
        fields.add_typed_field("compositor_dir: string", |_, this| Ok(this.compositor_dir.to_string_lossy().into_owned()));
        fields.add_typed_field("config_dir: string", |_, _| config_dir().map(|dir| dir.to_string_lossy().into_owned()).map_err(mlua::Error::external));
        fields
            .add_typed_field("wayland_display: string", |_, _| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.socket_name.to_string_lossy().into_owned())));
        fields.add_typed_field("is_session_locked: boolean", |_, _| GlobalHazel::try_with(|hazel| Ok(hazel.compositor.session_lock.is_active())));
        fields.add_typed_field("data: table # kept through reloads", |lua, _| lua.named_registry_value::<Table>(DATA_REGISTRY_KEY));
        fields.add_typed_field("instruction_budget: integer", |lua, _| Ok(instruction_budget(lua)?.limit()));
        add_field_setter(fields, "instruction_budget", |lua, _, limit: u64| instruction_budget(lua)?.set_limit(limit).map_err(mlua::Error::external));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Wm");
        add_text_metamethods(methods, |_, _| Ok("Wm".to_owned()));
        methods.add_events(WM_EVENTS, |lua, this, event_name, handler| this.events.add_function(lua, event_name, handler));
        methods.add_typed_method("emit(event: string, ...: any)", |lua, this, (event_name, args): (String, mlua::MultiValue)| {
            this.events.emit_with(lua, &event_name, args)
        });

        methods.add_typed_method(
            "screenshot(path: string, output: Output?, options: { cursor: boolean? }?)",
            |_, _this, (path, output, options): (String, Option<LuaOutput>, Option<mlua::Table>)| {
                let with_cursor = single_boolean_option(options, "wm:screenshot", "cursor")?;
                GlobalHazel::try_with(|hazel| {
                    let output = output.map(|handle| handle.0);
                    hazel.compositor.screenshot_requests.push(ScreenshotRequest { path: path.into(), output, with_cursor });
                    Ok(())
                })
            },
        );

        methods.add_typed_method("reload()", |_, _this, ()| {
            GlobalHazel::try_with(|hazel| {
                hazel.reload_requested = true;
                Ok(())
            })
        });

        methods.add_typed_method("import_environment(variables: table<string, string>): string[] errors", |_, _this, variables: Table| {
            let variables = environment_assignments(&variables)?;
            Ok(import_environment(&variables))
        });

        methods.add_typed_method("quit()", |_, _this, ()| {
            GlobalHazel::try_with(|hazel| {
                let _: () = hazel.loop_signal.stop();
                Ok(())
            })
        });
    }
}
