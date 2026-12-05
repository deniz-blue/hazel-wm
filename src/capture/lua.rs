use mlua::UserDataMethods;

use crate::{
    capture::screenshot::ScreenshotRequest,
    compositor::GlobalHazel,
    lua::{option_tables::single_boolean_option, typedefs::typed_registration::TypedMethods, wm::Wm},
    output::lua::Output as LuaOutput,
};

pub fn add_screenshot_method<M: UserDataMethods<Wm>>(methods: &mut M) {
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
}
