use std::sync::atomic::{AtomicU64, Ordering};

use mlua::{AppDataRef, IntoLuaMulti, Lua, Table, UserData};
use smithay::{
    desktop::{LayerSurface as DesktopLayerSurface, layer_map_for_output},
    utils::{Logical, Point, Size},
    wayland::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer as LayerDepth},
};

use crate::{
    core::{
        GlobalHazel, Hazel,
        handlers::layer_shell::{LayerOutput, layer_has_content},
        layer_properties::{LayerProperties, edge_name},
    },
    lua::{
        api::{
            geometry::{LuaPoint, LuaSize},
            insets::LuaInsets,
            metamethods::{add_equality_by_value, add_text_metamethods},
            output::Output as LuaOutput,
            readonly_list::add_readonly_list_methods,
            unknown_fields::add_unknown_field_errors,
        },
        event_handler::{ListenersById, LuaEventHandler},
        event_list::EventList,
        ext::clone_from_userdata,
        object_data::{DataOwner, add_data_field},
        typedefs::{
            TableShape,
            typed_registration::{TypedFields, TypedMethods},
        },
    },
    with_hazel,
};

const LAYER_LIST_EVENTS: EventList = EventList::only(&["new_layer(layer: Layer)"]);

pub const LAYER_ANCHOR: TableShape =
    TableShape { name: "LayerAnchor", description: None, fields: &["top: boolean", "bottom: boolean", "left: boolean", "right: boolean"] };

pub struct LayerList {
    pub events: LuaEventHandler,
}

impl Default for LayerList {
    fn default() -> Self {
        Self { events: LuaEventHandler::new("wm.layers") }
    }
}

impl UserData for LayerList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_events(LAYER_LIST_EVENTS, |lua, this, event_name, handler| {
            if event_name != "new_layer" {
                return Err(mlua::Error::external(format!(
                    "wm.layers has only the \"new_layer\" event, got {event_name:?}; the others are on each layer: layer:on(name, fn)"
                )));
            }
            this.events.add_function(lua, event_name, handler)
        });

        add_readonly_list_methods(methods, "Layer", |_| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.space.outputs().flat_map(|o| layer_map_for_output(o).layers().cloned().map(Layer).collect::<Vec<_>>()).collect())
            })
        });

        methods.add_typed_method("id(id: integer): Layer?", |_, _, id: u64| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.space.outputs().find_map(|output| layer_map_for_output(output).layers().cloned().map(Layer).find(|layer| layer.id() == id)))
            })
        });

        methods.add_typed_method("namespace(name: string): Layer[]", |_, _, ns: String| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .space
                    .outputs()
                    .flat_map(|o| {
                        let map = layer_map_for_output(o);
                        map.layers().filter(|l| l.namespace() == ns).cloned().map(Layer).collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>())
            })
        });

        methods.add_typed_method("depth(depth: LayerDepth): Layer[]", |_, _, depth: String| {
            GlobalHazel::try_with(|hazel| {
                let target = match depth.as_str() {
                    "background" => Some(LayerDepth::Background),
                    "bottom" => Some(LayerDepth::Bottom),
                    "top" => Some(LayerDepth::Top),
                    "overlay" => Some(LayerDepth::Overlay),
                    other => {
                        return Err(mlua::Error::external(format!("a layer depth is \"background\", \"bottom\", \"top\" or \"overlay\", got {other:?}")));
                    }
                };
                Ok(hazel
                    .compositor
                    .space
                    .outputs()
                    .flat_map(|o| {
                        let map = layer_map_for_output(o);
                        map.layers().filter(move |ls| Some(ls.layer()) == target).cloned().map(Layer).collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>())
            })
        });

        methods.add_typed_method("on_output(name: string): Layer[]", |_, _, name: String| {
            GlobalHazel::try_with(|hazel| {
                let out = hazel.compositor.space.outputs().find(|o| o.name() == name).cloned();
                let Some(out) = out else {
                    return Ok(vec![]);
                };
                let map = layer_map_for_output(&out);
                Ok(map.layers().cloned().map(Layer).collect::<Vec<_>>())
            })
        });

        methods.add_typed_method("under(point: Point): Layer?", |_, _, point: LuaPoint| {
            GlobalHazel::try_with(|hazel| {
                for output in hazel.compositor.space.outputs() {
                    let geo = hazel.compositor.space.output_geometry(output);
                    let Some(geo) = geo else {
                        continue;
                    };
                    let local = point.0 - geo.loc.to_f64();
                    if local.x < 0.0 || local.y < 0.0 || local.x > f64::from(geo.size.w) || local.y > f64::from(geo.size.h) {
                        continue;
                    }
                    let map = layer_map_for_output(output);
                    for depth in &[LayerDepth::Overlay, LayerDepth::Top, LayerDepth::Bottom, LayerDepth::Background] {
                        if let Some(surface) = map.layer_under(*depth, local) {
                            return Ok(Some(Layer(surface.clone())));
                        }
                    }
                }
                Ok(None)
            })
        });
    }
}

pub const LAYER_EVENTS: EventList = EventList::only(&["first_content(layer: Layer)", "changed(layer: Layer)", "closed(layer: Layer)"]);

pub struct LayerListeners(pub ListenersById);

impl LayerListeners {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self(ListenersById::new("layer", LAYER_EVENTS)));
    }

    fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>().ok_or_else(|| mlua::Error::external("layer listeners are not registered in this Lua state"))
    }
}

struct LayerId(u64);

impl LayerId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Layer(pub DesktopLayerSurface);

impl mlua::FromLua for Layer {
    fn from_lua(value: mlua::Value, _: &mlua::Lua) -> mlua::Result<Self> {
        clone_from_userdata(value, "Layer")
    }
}

impl Layer {
    fn id(&self) -> u64 {
        self.0.user_data().get_or_insert(LayerId::next).0
    }

    fn depth_name(&self) -> &'static str {
        match self.0.layer() {
            LayerDepth::Background => "background",
            LayerDepth::Bottom => "bottom",
            LayerDepth::Top => "top",
            LayerDepth::Overlay => "overlay",
        }
    }

    fn position(&self) -> mlua::Result<LuaPoint> {
        with_hazel!(hazel => {
            for output in hazel.compositor.space.outputs() {
                let map = layer_map_for_output(output);
                if let Some(geo) = map.layer_geometry(&self.0) {
                    return LuaPoint::of(geo.loc);
                }
            }
            LuaPoint(Point::default())
        })
    }

    fn size(&self) -> mlua::Result<LuaSize> {
        with_hazel!(hazel => {
            for output in hazel.compositor.space.outputs() {
                let map = layer_map_for_output(output);
                if let Some(geo) = map.layer_geometry(&self.0) {
                    return LuaSize::of(geo.size);
                }
            }
            LuaSize(Size::default())
        })
    }

    fn output(&self) -> Option<LuaOutput> {
        let output = self.0.user_data().get::<LayerOutput>()?.0.upgrade()?;
        Some(LuaOutput::new(&output))
    }

    fn keyboard_interactivity(&self) -> &'static str {
        match self.0.cached_state().keyboard_interactivity {
            KeyboardInteractivity::None => "none",
            KeyboardInteractivity::Exclusive => "exclusive",
            KeyboardInteractivity::OnDemand => "on_demand",
        }
    }

    fn anchor(&self, lua: &Lua) -> mlua::Result<Table> {
        let anchor = LayerProperties::of(&self.0).anchor;
        let table = lua.create_table()?;
        table.set("top", anchor.contains(Anchor::TOP))?;
        table.set("bottom", anchor.contains(Anchor::BOTTOM))?;
        table.set("left", anchor.contains(Anchor::LEFT))?;
        table.set("right", anchor.contains(Anchor::RIGHT))?;
        Ok(table)
    }

    fn margin(&self) -> LuaInsets {
        let properties = LayerProperties::of(&self.0);
        LuaInsets::from_sides([properties.margin_top, properties.margin_right, properties.margin_bottom, properties.margin_left].map(f64::from))
    }

    fn close(&self) {
        self.0.layer_surface().send_close();
    }
}

impl Hazel {
    pub fn emit_layer_event(&self, layer: &DesktopLayerSurface, event_name: &str, args: impl IntoLuaMulti) {
        let lua = &self.lua.lua;
        if let Ok(listeners) = LayerListeners::of(lua) {
            let source = Layer(layer.clone());
            let _ = listeners.0.emit(lua, source.id(), event_name, args, source);
        }
    }

    pub fn close_layer_in_lua(&self, layer: &DesktopLayerSurface) {
        self.drop_object_data_after(&DataOwner::Layer(layer.clone()), || self.emit_layer_event(layer, "closed", ()));
        if let Ok(listeners) = LayerListeners::of(&self.lua.lua) {
            listeners.0.forget(Layer(layer.clone()).id());
        }
    }
}

impl UserData for Layer {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        add_data_field(fields, "data: table # kept through reloads; nil once the layer is gone", |this: &Self| DataOwner::Layer(this.0.clone()));
        fields.add_typed_field("id: integer", |_, this| Ok(this.id()));
        fields.add_typed_field("namespace: string", |_, this| Ok(this.0.namespace().to_owned()));
        fields.add_typed_field("kind: \"layer\"", |_, _| Ok("layer"));
        fields.add_typed_field("depth: LayerDepth", |_, this| Ok(this.depth_name()));
        fields.add_typed_field("output: Output?", |_, this| Ok(this.output()));
        fields.add_typed_field("position: Point", |_, this| this.position());
        fields.add_typed_field("size: Size", |_, this| this.size());
        fields.add_typed_field("requested_size: Size", |_, this| {
            let properties = LayerProperties::of(&this.0);
            Ok(LuaSize::of(Size::<i32, Logical>::from((properties.requested_width, properties.requested_height))))
        });
        fields.add_typed_field("anchor: LayerAnchor", |lua, this| this.anchor(lua));
        fields.add_typed_field("margin: Insets", |_, this| Ok(this.margin()));
        fields.add_typed_field("exclusive_zone: integer", |_, this| Ok(LayerProperties::of(&this.0).exclusive_zone));
        fields.add_typed_field("exclusive_edge: (\"top\"|\"bottom\"|\"left\"|\"right\")?", |_, this| {
            Ok(LayerProperties::of(&this.0).exclusive_edge.and_then(edge_name))
        });
        fields.add_typed_field("keyboard_interactivity: \"none\"|\"exclusive\"|\"on_demand\"", |_, this| Ok(this.keyboard_interactivity()));
        fields.add_typed_field("has_content: boolean", |_, this| Ok(layer_has_content(&this.0)));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Layer");
        add_text_metamethods(methods, |_, this| Ok(format!("Layer({})", this.0.namespace())));
        methods.add_typed_method("close()", |_, this, (): ()| {
            this.close();
            Ok(())
        });
        methods.add_events(LAYER_EVENTS, |lua, this, event_name, handler| LayerListeners::of(lua)?.0.listen(lua, this.id(), event_name, handler));

        add_equality_by_value(methods);
    }
}
