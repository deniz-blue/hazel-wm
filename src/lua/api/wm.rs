use crate::lua::api::field_setter::add_field_setter;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use crate::lua::api::utils::boolean_option;
use std::rc::Rc;

use mlua::{Table, UserData};

use crate::{
    core::{
        GlobalHazel,
        compositor::ScreenshotRequest,
        drawing::drawable::DrawableParent,
        processes::{import_environment, is_valid_name},
    },
    impl_lua_event_source,
    lua::{
        api::{
            wm_clipboard::WmClipboard,
            wm_input::Input,
            wm_layers::LayerList,
            wm_outputs::{Output as LuaOutput, OutputList},
            wm_processes::WmProcesses,
            wm_session_lock::SessionLock,
            wm_drawables::{DrawableList, replace_drawables},
            wm_timers::WmTimers,
            wm_windows::WindowList,
        },
        event_handler::LuaEventHandler,
        instruction_budget::InstructionBudget,
    },
    lua_typedef,
};

pub const STORE_REGISTRY_KEY: &str = "hazel.store";

#[derive(Default)]
pub struct Wm {
    pub events: LuaEventHandler,
    pub input: Rc<Input>,
    pub clipboard: Rc<WmClipboard>,
    pub session_lock: Rc<SessionLock>,
    pub windows: Rc<WindowList>,
    pub layers: Rc<LayerList>,
    pub outputs: Rc<OutputList>,
    pub timers: Rc<WmTimers>,
    pub processes: Rc<WmProcesses>,
    pub is_reload: bool,
}

impl_lua_event_source!(Wm);

impl Wm {
    pub fn new(is_reload: bool) -> Self {
        Self {
            is_reload,
            ..Default::default()
        }
    }

}

fn instruction_budget(lua: &mlua::Lua) -> mlua::Result<Rc<InstructionBudget>> {
    lua.app_data_ref::<Rc<InstructionBudget>>()
        .map(|budget| budget.clone())
        .ok_or_else(|| mlua::Error::external("this Lua state has no instruction budget"))
}

fn environment_assignments(variables: &Table) -> mlua::Result<Vec<(String, String)>> {
    variables
        .pairs::<String, String>()
        .map(|pair| {
            let (name, value) = pair?;
            if is_valid_name(&name) {
                Ok((name, value))
            } else {
                Err(mlua::Error::external(format!("{name:?} is not an environment variable name")))
            }
        })
        .collect()
}

impl UserData for Wm {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("name", |_, _| Ok("Hazel"));
        fields.add_field_method_get("input", |_, this| Ok(this.input.clone()));
        fields.add_field_method_get("session_lock", |_, this| Ok(this.session_lock.clone()));
        fields.add_field_method_get("windows", |_, this| Ok(this.windows.clone()));
        fields.add_field_method_get("layers", |_, this| Ok(this.layers.clone()));
        fields.add_field_method_get("outputs", |_, this| Ok(this.outputs.clone()));
        fields.add_field_method_get("drawables", |_, _| Ok(DrawableList(DrawableParent::Desktop)));
        add_field_setter(fields, "drawables", |_, _, value: mlua::Value| replace_drawables(DrawableParent::Desktop, value));
        fields.add_field_method_get("is_reload", |_, this| Ok(this.is_reload));
        fields.add_field_method_get("wayland_display", |_, _| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.socket_name.to_string_lossy().into_owned()))
        });
        fields.add_field_method_get("is_session_locked", |_, _| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.session_lock.is_active()))
        });
        fields.add_field_method_get("store", |lua, _| {
            lua.named_registry_value::<Table>(STORE_REGISTRY_KEY)
        });
        fields.add_field_method_get("instruction_budget", |lua, _| Ok(instruction_budget(lua)?.limit()));
        add_field_setter(fields, "instruction_budget", |lua, _, limit: u64| instruction_budget(lua)?.set_limit(limit).map_err(mlua::Error::external));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Wm");
        methods.add_method("on", |lua, this, (event_name, handler): (String, mlua::Function)| {
            this.events.add_function(lua, event_name, handler)
        });
        methods.add_method("emit", |lua, this, (event_name, args): (String, mlua::MultiValue)| {
            this.events.emit_with(lua, event_name, args)
        });

        methods.add_method("screenshot", |_, _this, (path, output, options): (String, Option<LuaOutput>, Option<mlua::Table>)| {
            let with_cursor = boolean_option(options, "wm:screenshot", "cursor")?;
            GlobalHazel::try_with(|hazel| {
                let output = output.map(|handle| handle.0);
                hazel.compositor.screenshot_requests.push(ScreenshotRequest { path: path.into(), output, with_cursor });
                Ok(())
            })
        });



        methods.add_method("reload", |_, _this, ()| {
            GlobalHazel::try_with(|hazel| {
                hazel.reload_requested = true;
                Ok(())
            })
        });

        methods.add_method("import_environment", |_, _this, variables: Table| {
            let variables = environment_assignments(&variables)?;
            Ok(import_environment(&variables))
        });

        methods.add_method("quit", |_, _this, ()| {
            GlobalHazel::try_with(|hazel| {
                let _: () = hazel.loop_signal.stop();
                Ok(())
            })
        });
    }
}

lua_typedef!(Wm => Wm {
    extern wm;
    let name: string;
    let input: Input;
    let session_lock: SessionLock;
    let windows: WindowList;
    let layers: LayerList;
    let outputs: OutputList;
    let drawables: DrawableList;
    let is_reload: boolean;
    let wayland_display: string;
    let is_session_locked: boolean;
    let store: table;
    let instruction_budget: integer;
    event ready(wm: Wm);
    event unload(wm: Wm);
    event session_locked(wm: Wm);
    event session_unlocked(wm: Wm);
    event tick(wm: Wm);
    event overrun(info: OverrunInfo, wm: Wm);
    fn reload() -> nil;
    fn screenshot(path: string, output: Option<Output>, options: Option<ScreenshotOptions>) -> nil;
    fn import_environment(variables: table) -> Array<string>;
    fn quit() -> nil;
});

pub fn dump_custom_event_typedefs() {
    println!("--- @param event string");
    println!("--- @param callback fun(...: any)");
    println!("--- @return fun() unlisten");
    println!("function Wm:on(event, callback) end\n");
    println!("--- @param event string");
    println!("--- @param ... any");
    println!("function Wm:emit(event, ...) end\n");
}
