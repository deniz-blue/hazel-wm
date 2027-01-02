mod area;
pub mod modes;
pub mod properties;

use std::time::Duration;

use mlua::{MetaMethod, UserData, Value};
use smithay::output::{Mode, WeakOutput};

use crate::{
    compositor::GlobalHazel,
    drawing::{
        drawable::DrawableParent,
        lua::drawables::{DrawableList, replace_drawables},
    },
    geometry::{LuaPoint, LuaRect, LuaSize},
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
    output::{
        check_output_scale, is_output_ignored, is_output_powered,
        lua::{
            area::add_area_fields,
            modes::{LuaOutputMode, mode_list, parse_transform, transform_name},
            properties::properties_table,
        },
        unplugging::disconnect_delay,
    },
};

const OUTPUT_LIST_EVENTS: EventList = EventList::only(&["added(output: Output)", "changed(output: Output)", "removed(output: Output)"]);

pub struct OutputList {
    pub events: LuaEventHandler,
}

impl Default for OutputList {
    fn default() -> Self {
        Self { events: LuaEventHandler::new("wm.outputs") }
    }
}

impl UserData for OutputList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_checked_events(methods, "wm.outputs", OUTPUT_LIST_EVENTS, |outputs: &Self| &outputs.events);

        add_readonly_list_methods(methods, "Output", |_| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.outputs_with_ignored_last().iter().map(|o| Output(o.downgrade())).collect()))
        });

        methods.add_typed_method("under(point: Point): Output[]", |_, _, point: LuaPoint| {
            GlobalHazel::try_with(|hazel| {
                let outputs: Vec<_> = hazel.compositor.outputs_whose_area_contains(point.0).into_iter().map(Output::new).collect();
                Ok(outputs)
            })
        });

        methods.add_typed_method("add_virtual(name: string, size: Size): Output", |_, _, (name, size): (String, LuaSize)| {
            GlobalHazel::try_with(|hazel| hazel.add_virtual_output(&name, size.rounded()).map(|output| Output::new(&output)))
        });

        methods.add_typed_method("name(name: string): Output?", |_, _, name: String| {
            GlobalHazel::try_with(|hazel| {
                let output = hazel.compositor.all_outputs.iter().find(|output| output.name() == name).map(|output| Output(output.downgrade()));

                Ok(output)
            })
        });

        methods.add_meta_method(MetaMethod::Pairs, |lua, _, (): ()| {
            let vec: Vec<_> =
                GlobalHazel::try_with(|hazel| Ok(hazel.compositor.outputs_with_ignored_last().iter().map(smithay::output::Output::downgrade).collect()))?;
            let mut iter = vec.into_iter();
            let iterator_fn = lua.create_function_mut(move |lua, (): ()| match iter.next() {
                Some(weak_output) => {
                    let handle = Output(weak_output.clone());
                    Ok((Some(lua.create_string(weak_output.upgrade().map_or_else(|| "Unknown".into(), |o| o.name()))?), Some(handle)))
                }
                None => Ok((None, None)),
            })?;

            Ok((iterator_fn, Value::Nil, Value::Nil))
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output(pub WeakOutput);

impl Output {
    pub fn new(output: &smithay::output::Output) -> Self {
        Self(output.downgrade())
    }
    fn name(&self) -> Option<String> {
        self.0.upgrade().map(|o| o.name())
    }

    pub fn description(&self) -> Option<String> {
        self.0.upgrade().map(|o| o.description())
    }

    fn describe(output: &smithay::output::Output, mode: smithay::output::Mode) -> LuaOutputMode {
        LuaOutputMode { mode, is_current: output.current_mode() == Some(mode), is_preferred: output.preferred_mode() == Some(mode) }
    }

    fn current_mode(&self) -> Option<LuaOutputMode> {
        let output = self.0.upgrade()?;
        output.current_mode().map(|mode| Self::describe(&output, mode))
    }

    fn modes(&self) -> Vec<LuaOutputMode> {
        let Some(output) = self.0.upgrade() else {
            return vec![];
        };
        output.modes().into_iter().map(|mode| Self::describe(&output, mode)).collect()
    }

    fn set_mode(&self, mode: Mode) -> mlua::Result<()> {
        let Some(output) = self.0.upgrade() else {
            return Ok(());
        };
        GlobalHazel::try_with(|hazel| hazel.set_output_mode(&output, mode).map_err(mlua::Error::external))
    }

    fn set_transform(&self, name: &str) -> mlua::Result<()> {
        let transform = parse_transform(name)?;
        if let Some(output) = self.0.upgrade() {
            GlobalHazel::try_with(|hazel| {
                hazel.set_output_transform(&output, transform);
                Ok(())
            })?;
        }
        Ok(())
    }

    fn usable_area(&self) -> mlua::Result<Option<LuaRect>> {
        let Some(output) = self.0.upgrade() else {
            return Ok(None);
        };
        GlobalHazel::with(|hazel| hazel.compositor.usable_area(&output).map(|area| LuaRect(area.to_f64())))
    }

    fn scale(&self) -> Option<f64> {
        self.0.upgrade().map(|o| o.current_scale().fractional_scale())
    }

    fn set_scale(&self, scale: f64) -> Result<(), mlua::Error> {
        check_output_scale(scale).map_err(mlua::Error::external)?;
        if let Some(output) = self.0.upgrade() {
            GlobalHazel::try_with(|hazel| {
                hazel.set_output_scale(&output, scale);
                Ok(())
            })?;
        }
        Ok(())
    }

    fn disconnect_delay_milliseconds(&self) -> Option<u64> {
        self.0.upgrade().map(|output| u64::try_from(disconnect_delay(&output).as_millis()).unwrap_or(u64::MAX))
    }

    fn set_disconnect_delay(&self, milliseconds: f64) -> mlua::Result<()> {
        let delay = Duration::try_from_secs_f64(milliseconds / 1000.0)
            .map_err(|_| mlua::Error::external(format!("disconnect_delay must be 0 or more milliseconds, got {milliseconds}")))?;
        self.switch(|hazel, output| hazel.set_disconnect_delay(output, delay))
    }

    fn switch(&self, set: impl FnOnce(&mut crate::compositor::Hazel, &smithay::output::Output)) -> mlua::Result<()> {
        let Some(output) = self.0.upgrade() else {
            return Ok(());
        };
        GlobalHazel::with(|hazel| set(hazel, &output))
    }
}

impl mlua::FromLua for Output {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        clone_from_userdata(value, "Output")
    }
}

impl UserData for Output {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        add_data_field(fields, "data: table # kept through reloads; nil once the output is gone", |this: &Self| DataOwner::Output(this.0.clone()));
        add_area_fields(fields);
        fields.add_typed_field("modes: OutputMode[]", |lua, this| mode_list(lua, this.modes()));
        fields.add_typed_field("name: string # nil once the output is gone", |_, this| Ok(this.0.upgrade().map(|o| o.name())));
        fields.add_typed_field("scale: number # nil once the output is gone", |_, this| Ok(this.scale()));
        add_field_setter(fields, "scale", |_, this, scale: f64| this.set_scale(scale));
        fields.add_typed_field("mode: OutputMode?", |_, this| Ok(this.current_mode()));
        add_field_setter(fields, "mode", |_, this, mode: LuaOutputMode| this.set_mode(mode.mode));
        fields.add_typed_field("transform: OutputTransform # nil once the output is gone", |_, this| {
            Ok(this.0.upgrade().map(|output| transform_name(output.current_transform())))
        });
        add_field_setter(fields, "transform", |_, this, name: String| this.set_transform(&name));
        fields.add_typed_field("ignored: boolean # out of the layout, as if unplugged, but still listed; nil once the output is gone", |_, this| {
            Ok(this.0.upgrade().map(|output| is_output_ignored(&output)))
        });
        add_field_setter(fields, "ignored", |_, this, ignored: bool| this.switch(|hazel, output| hazel.set_output_ignored(output, ignored)));
        fields.add_typed_field("powered: boolean # false switches the monitor off, keeping its place in the layout; nil once the output is gone", |_, this| {
            Ok(this.0.upgrade().map(|output| is_output_powered(&output)))
        });
        add_field_setter(fields, "powered", |_, this, powered: bool| this.switch(|hazel, output| hazel.set_output_powered(output, powered)));
        fields.add_typed_field(
            "disconnect_delay: number # milliseconds its monitor may be gone before the output is removed, 0 for at once; nil once the output is gone",
            |_, this| Ok(this.disconnect_delay_milliseconds()),
        );
        add_field_setter(fields, "disconnect_delay", |_, this, milliseconds: f64| this.set_disconnect_delay(milliseconds));
        fields.add_typed_field("drawables: DrawableList", |_, this| Ok(DrawableList(DrawableParent::Output(this.0.clone()))));
        add_field_setter(fields, "drawables", |_, this, value: mlua::Value| replace_drawables(&DrawableParent::Output(this.0.clone()), value));
        fields.add_typed_field("description: string # nil once the output is gone", |_, this| Ok(this.0.upgrade().map(|o| o.description())));
        fields.add_typed_field(
            "properties: { make: string?, model: string?, serial_number: string?, manufacture_year: integer?, size: Size?, subpixel: string?, refresh_range: { min: integer, max: integer }?, hdr: { pq: boolean, hlg: boolean, max_luminance: number?, max_frame_average_luminance: number?, min_luminance: number? }? } # what the monitor says about itself; nil once the output is gone",
            |lua, this| this.0.upgrade().map(|output| properties_table(lua, &output)).transpose(),
        );
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Output");
        add_text_metamethods(methods, |_, this| Ok(format!("Output({})", this.name().unwrap_or_else(|| "gone".to_owned()))));
        methods.add_typed_method("usable_area(): Rect # nil once the output is gone", |_, this, (): ()| this.usable_area());
        methods.add_typed_method("remove()", |_, this, (): ()| {
            let Some(output) = this.0.upgrade() else {
                return Ok(());
            };
            GlobalHazel::try_with(|hazel| hazel.remove_virtual_output(&output).map_err(mlua::Error::external))
        });

        add_equality_by_value(methods);
    }
}

#[cfg(test)]
mod tests {
    use smithay::{
        output::{PhysicalProperties, Subpixel},
        utils::{Rectangle, Size},
    };

    use super::*;
    use crate::animation::{animated::Animated, value::Value as AnimatableValue};

    fn removed_output() -> Output {
        let output = smithay::output::Output::new(
            "gone".into(),
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() },
        );
        Output::new(&output)
    }

    #[test]
    fn a_removed_output_answers_nothing() {
        let handle = removed_output();
        assert_eq!(handle.name(), None);
        assert_eq!(handle.description(), None);
        assert!(handle.current_mode().is_none());
        assert!(handle.modes().is_empty());
        assert!(handle.size().is_none());
        assert_eq!(handle.scale(), None);
        assert!(matches!(handle.usable_area(), Ok(None)));
        assert!(matches!(handle.area(), Ok(None)));
    }

    #[test]
    fn changing_a_removed_output_does_nothing_and_fails_nothing() {
        let handle = removed_output();
        assert!(handle.set_mode(Mode { size: (800, 600).into(), refresh: 60000 }).is_ok());
        assert!(handle.set_transform("90").is_ok());
        assert!(handle.set_scale(2.0).is_ok());
        let area = Rectangle::from_size(Size::from((800.0, 600.0)));
        assert!(handle.set_area(Animated::fixed(AnimatableValue::rect(area))).is_ok());
    }
}
