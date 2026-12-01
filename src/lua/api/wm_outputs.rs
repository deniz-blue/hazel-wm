use crate::lua::api::metamethods::add_text_metamethods;
use crate::lua::api::field_setter::add_field_setter;
use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::collections::HashMap;

use mlua::{IntoLua, MetaMethod, UserData, Value};
use smithay::output::{Mode, WeakOutput};

use crate::{
    lua::api::list::add_list_methods,
    core::{
        GlobalHazel,
        drawing::drawable::DrawableParent,
        animation::{animated::Animated, value::{Value as AnimatableValue, ValueKind}},
        output_position::output_position_animation_of,
        outputs::{check_output_scale, is_output_ignored, is_output_powered},
    },
    lua::{
        api::{
            anim::LuaAnimated,
            anim_values::animated_from_lua,
            geometry::{LuaPoint, LuaRect, LuaSize},
            wm_drawables::{DrawableList, replace_drawables},
            wm_output_modes::{LuaOutputMode, mode_list, parse_transform, transform_name},
        },
        event_handler::{LuaEventHandler, add_checked_events},
        event_list::EventList,
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
    lua::{api::metamethods::add_equality_by_value, ext::clone_from_userdata},
};

const OUTPUT_LIST_EVENTS: EventList = EventList::only(&["added(output: Output)", "changed(output: Output)", "removed(output: Output)"]);

#[derive(Default)]
pub struct OutputList {
    pub events: LuaEventHandler,
}

impl UserData for OutputList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "OutputList");
        add_checked_events(methods, "wm.outputs", OUTPUT_LIST_EVENTS, |outputs: &OutputList| &outputs.events);

        add_list_methods(methods, "Output", |_| {
            GlobalHazel::try_with(|hazel| Ok(hazel.compositor.outputs_with_ignored_last().iter().map(|o| Output(o.downgrade())).collect()))
        });

        methods.add_typed_method("under(point: Point): Output[]", |_, _, point: LuaPoint| {
            GlobalHazel::try_with(|hazel| {
                let outputs: Vec<_> = hazel
                    .compositor
                    .space
                    .output_under(point.0)
                    .map(|o| Output(o.downgrade()))
                    .collect();
                Ok(outputs)
            })
        });

        methods.add_typed_method("add_virtual(name: string, size: Size): Output", |_, _, (name, size): (String, LuaSize)| {
            GlobalHazel::try_with(|hazel| hazel.add_virtual_output(&name, size.rounded()).map(|output| Output::new(&output)))
        });

        methods.add_typed_method("name(name: string): Output?", |_, _, name: String| {
            GlobalHazel::try_with(|hazel| {
                let output = hazel
                    .compositor
                    .all_outputs
                    .iter()
                    .find(|output| output.name() == name)
                    .map(|output| Output(output.downgrade()));

                Ok(output)
            })
        });


        methods.add_meta_method(MetaMethod::Pairs, |lua, _, (): ()| {
            let vec: Vec<_> = GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .outputs_with_ignored_last()
                    .iter()
                    .map(smithay::output::Output::downgrade)
                    .collect())
            })?;
            let mut iter = vec.into_iter();
            let iterator_fn = lua.create_function_mut(move |lua, (): ()| match iter.next() {
                Some(weak_output) => {
                    let handle = Output(weak_output.clone());
                    Ok((
                        Some(
                            lua.create_string(
                                weak_output
                                    .upgrade().map_or_else(|| "Unknown".into(), |o| o.name()),
                            )?,
                        ),
                        Some(handle),
                    ))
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
    pub fn name(&self) -> Option<String> {
        self.0.upgrade().map(|o| o.name())
    }

    pub fn description(&self) -> Option<String> {
        self.0.upgrade().map(|o| o.description())
    }

    fn describe(output: &smithay::output::Output, mode: smithay::output::Mode) -> LuaOutputMode {
        LuaOutputMode {
            mode,
            is_current: output.current_mode() == Some(mode),
            is_preferred: output.preferred_mode() == Some(mode),
        }
    }

    pub fn current_mode(&self) -> Option<LuaOutputMode> {
        let output = self.0.upgrade()?;
        output.current_mode().map(|mode| Self::describe(&output, mode))
    }

    pub fn modes(&self) -> Vec<LuaOutputMode> {
        let Some(output) = self.0.upgrade() else {
            return Vec::new();
        };
        output.modes().into_iter().map(|mode| Self::describe(&output, mode)).collect()
    }

    pub fn set_mode(&self, mode: Mode) -> mlua::Result<()> {
        let Some(output) = self.0.upgrade() else {
            return Ok(());
        };
        GlobalHazel::try_with(|hazel| hazel.set_output_mode(&output, mode).map_err(mlua::Error::external))
    }

    pub fn set_transform(&self, name: &str) -> mlua::Result<()> {
        let transform = parse_transform(name)?;
        if let Some(output) = self.0.upgrade() {
            GlobalHazel::try_with(|hazel| {
                hazel.set_output_transform(&output, transform);
                Ok(())
            })?;
        }
        Ok(())
    }

    pub fn position(&self) -> Option<LuaAnimated> {
        let output = self.0.upgrade()?;
        Some(LuaAnimated::settled_or(output_position_animation_of(&output), AnimatableValue::point(output.current_location().to_f64())))
    }

    pub fn usable_area(&self) -> mlua::Result<Option<LuaRect>> {
        let Some(output) = self.0.upgrade() else {
            return Ok(None);
        };
        GlobalHazel::with(|hazel| hazel.compositor.usable_area(&output).map(|area| LuaRect(area.to_f64())))
    }

    pub fn area(&self) -> mlua::Result<Option<LuaRect>> {
        let Some(output) = self.0.upgrade() else {
            return Ok(None);
        };
        GlobalHazel::with(|hazel| hazel.compositor.space.output_geometry(&output).map(|area| LuaRect(area.to_f64())))
    }

    pub fn scale(&self) -> Option<f64> {
        self.0.upgrade().map(|o| o.current_scale().fractional_scale())
    }

    pub fn set_scale(&self, scale: f64) -> Result<(), mlua::Error> {
        check_output_scale(scale).map_err(mlua::Error::external)?;
        if let Some(output) = self.0.upgrade() {
            GlobalHazel::try_with(|hazel| {
                hazel.set_output_scale(&output, scale);
                Ok(())
            })?;
        }
        Ok(())
    }

    fn switch(&self, set: impl FnOnce(&mut crate::core::Hazel, &smithay::output::Output)) -> mlua::Result<()> {
        let Some(output) = self.0.upgrade() else {
            return Ok(());
        };
        GlobalHazel::with(|hazel| set(hazel, &output))
    }

    pub fn set_position(&self, position: Animated) -> mlua::Result<()> {
        let Some(output) = self.0.upgrade() else {
            return Ok(());
        };
        GlobalHazel::try_with(|hazel| {
            hazel.animate_output_position(&output, position);
            Ok(())
        })
    }
}

impl mlua::FromLua for Output {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        clone_from_userdata(value, "Output")
    }
}

impl UserData for Output {
    fn add_fields<F: mlua::prelude::LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("area: Rect # nil once the output is gone", |_, this| this.area());
        fields.add_typed_field("modes: OutputMode[]", |lua, this| mode_list(lua, this.modes()));
        fields.add_typed_field("size: Size # nil once the output is gone", |_, this| {
            Ok(this.current_mode().map(|mode| LuaSize::of(mode.mode.size)))
        });
        fields.add_typed_field("name: string # nil once the output is gone", |_, this| Ok(this.0.upgrade().map(|o| o.name())));
        fields.add_typed_field("position: AnimatedOr<Point> # nil once the output is gone", |_, this| Ok(this.position()));
        add_field_setter(fields, "position", |_, this, value: mlua::Value| this.set_position(animated_from_lua(&value, Some(ValueKind::Point))?));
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
        fields.add_typed_field("drawables: DrawableList", |_, this| Ok(DrawableList(DrawableParent::Output(this.0.clone()))));
        add_field_setter(fields, "drawables", |_, this, value: mlua::Value| replace_drawables(&DrawableParent::Output(this.0.clone()), value));
        fields.add_typed_field("description: string # nil once the output is gone", |_, this| {
            Ok(this.0.upgrade().map(|o| o.description()))
        });
        fields.add_typed_field("properties: { make: string, model: string, size: Size, subpixel: string } # nil once the output is gone", |lua, this| {
            this.0
                .upgrade()
                .map(|o| -> Result<_, mlua::Error> {
                    let phys = o.physical_properties();
                    HashMap::from([
                        ("make".to_string(), phys.make.into_lua(lua)?),
                        ("model".to_string(), phys.model.into_lua(lua)?),
                        ("size".to_string(), LuaSize::of(phys.size).into_lua(lua)?),
                        (
                            "subpixel".to_string(),
                            format!("{:?}", phys.subpixel).into_lua(lua)?,
                        ),
                    ])
                    .into_lua(lua)
                })
                .transpose()
        });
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
    use smithay::output::{PhysicalProperties, Subpixel};

    use super::*;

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
        assert!(handle.position().is_none());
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
        assert!(handle.set_position(Animated::fixed(AnimatableValue::point(smithay::utils::Point::from((1.0, 2.0))))).is_ok());
    }
}
