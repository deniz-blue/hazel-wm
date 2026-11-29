use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::sync::atomic::{AtomicU64, Ordering};

use mlua::{AppDataRef, Function, IntoLuaMulti, Lua, Table, UserData};
use smithay::{
    desktop::{LayerSurface as DesktopLayerSurface, layer_map_for_output},
    utils::Logical,
    wayland::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer as LayerDepth},
};

use crate::{
    lua::api::list::add_list_methods,
    core::{
        GlobalHazel, Hazel,
        handlers::layer_shell::{LayerOutput, layer_has_content},
        layer_properties::{LayerProperties, edge_name},
    },
    lua_eq, lua_fromlua_userdataonly,
    lua::{
        api::{
            utils::{LuaPoint, LuaSize},
            wm_outputs::Output as LuaOutput,
        },
        event_handler::{ListenersById, LuaEventHandler},
    },
    lua_typedef, with_hazel,
};

#[derive(Default)]
pub struct LayerList {
    pub events: LuaEventHandler,
}

impl UserData for LayerList {
    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "LayerList");
        methods.add_method("on", |lua, this, (event_name, handler): (String, Function)| {
            if event_name != "new_layer" {
                return Err(mlua::Error::external(format!(
                    "wm.layers has only the \"new_layer\" event, got {event_name:?}; the others are on each layer: layer:on(name, fn)"
                )));
            }
            this.events.add_function(lua, event_name, handler)
        });

        add_list_methods(methods, "LayerList", |_| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel
                    .compositor
                    .space
                    .outputs()
                    .flat_map(|o| layer_map_for_output(o).layers().cloned().map(Layer).collect::<Vec<_>>())
                    .collect())
            })
        });

        methods.add_method("namespace", |_, _, ns: String| {
            GlobalHazel::try_with(|hazel| {
                Ok(hazel.compositor.space.outputs().flat_map(|o| {
                    let map = layer_map_for_output(o);
                    map.layers().filter(|l| l.namespace() == ns).cloned().map(Layer).collect::<Vec<_>>()
                }).collect::<Vec<_>>())
            })
        });

        methods.add_method("depth", |_, _, depth: String| {
            GlobalHazel::try_with(|hazel| {
                let target = match depth.as_str() {
                    "background" => Some(LayerDepth::Background),
                    "bottom" => Some(LayerDepth::Bottom),
                    "top" => Some(LayerDepth::Top),
                    "overlay" => Some(LayerDepth::Overlay),
                    other => {
                        return Err(mlua::Error::external(format!(
                            "a layer depth is \"background\", \"bottom\", \"top\" or \"overlay\", got {other:?}"
                        )));
                    }
                };
                Ok(hazel.compositor.space.outputs().flat_map(|o| {
                    let map = layer_map_for_output(o);
                    map.layers().filter(move |ls| Some(ls.layer()) == target).cloned().map(Layer).collect::<Vec<_>>()
                }).collect::<Vec<_>>())
            })
        });

        methods.add_method("on_output", |_, _, name: String| {
            GlobalHazel::try_with(|hazel| {
                let out = hazel.compositor.space.outputs().find(|o| o.name() == name).cloned();
                let Some(out) = out else { return Ok(Vec::new()); };
                let map = layer_map_for_output(&out);
                Ok(map.layers().cloned().map(Layer).collect::<Vec<_>>())
            })
        });

        methods.add_method("under", |_, _, point: LuaPoint<f64, _>| {
            GlobalHazel::try_with(|hazel| {
                for output in hazel.compositor.space.outputs() {
                    let geo = hazel.compositor.space.output_geometry(output);
                    let Some(geo) = geo else { continue; };
                    let local = point.0 - geo.loc.to_f64();
                    if local.x < 0.0 || local.y < 0.0
                        || local.x > geo.size.w as f64
                        || local.y > geo.size.h as f64
                    {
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

pub const LAYER_EVENT_NAMES: &[&str] = &["first_content", "changed", "closed"];

pub struct LayerListeners(pub ListenersById);

impl LayerListeners {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self(ListenersById::new("layer", LAYER_EVENT_NAMES)));
    }

    pub fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>()
            .ok_or_else(|| mlua::Error::external("layer listeners are not registered in this Lua state"))
    }
}

struct LayerId(u64);

impl LayerId {
    fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, PartialEq)]
pub struct Layer(pub DesktopLayerSurface);

lua_fromlua_userdataonly!(Layer);

impl Layer {
    pub fn id(&self) -> u64 {
        self.0.user_data().get_or_insert(LayerId::next).0
    }

    pub fn depth_name(&self) -> &'static str {
        match self.0.layer() {
            LayerDepth::Background => "background",
            LayerDepth::Bottom => "bottom",
            LayerDepth::Top => "top",
            LayerDepth::Overlay => "overlay",
        }
    }

    pub fn position(&self) -> mlua::Result<LuaPoint<i32, Logical>> {
        with_hazel!(hazel => {
            for output in hazel.compositor.space.outputs() {
                let map = layer_map_for_output(output);
                if let Some(geo) = map.layer_geometry(&self.0) {
                    return LuaPoint(geo.loc);
                }
            }
            LuaPoint(Default::default())
        })
    }

    pub fn size(&self) -> mlua::Result<LuaSize<i32, Logical>> {
        with_hazel!(hazel => {
            for output in hazel.compositor.space.outputs() {
                let map = layer_map_for_output(output);
                if let Some(geo) = map.layer_geometry(&self.0) {
                    return LuaSize(geo.size);
                }
            }
            LuaSize(Default::default())
        })
    }

    pub fn output(&self) -> Option<LuaOutput> {
        let output = self.0.user_data().get::<LayerOutput>()?.0.upgrade()?;
        Some(LuaOutput::new(&output))
    }

    pub fn keyboard_interactivity(&self) -> &'static str {
        match self.0.cached_state().keyboard_interactivity {
            KeyboardInteractivity::None => "none",
            KeyboardInteractivity::Exclusive => "exclusive",
            KeyboardInteractivity::OnDemand => "on_demand",
        }
    }

    pub fn anchor(&self, lua: &Lua) -> mlua::Result<Table> {
        let anchor = LayerProperties::of(&self.0).anchor;
        let table = lua.create_table()?;
        table.set("top", anchor.contains(Anchor::TOP))?;
        table.set("bottom", anchor.contains(Anchor::BOTTOM))?;
        table.set("left", anchor.contains(Anchor::LEFT))?;
        table.set("right", anchor.contains(Anchor::RIGHT))?;
        Ok(table)
    }

    pub fn margin(&self, lua: &Lua) -> mlua::Result<Table> {
        let properties = LayerProperties::of(&self.0);
        let table = lua.create_table()?;
        table.set("top", properties.margin_top)?;
        table.set("right", properties.margin_right)?;
        table.set("bottom", properties.margin_bottom)?;
        table.set("left", properties.margin_left)?;
        Ok(table)
    }

    pub fn close(&self) {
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
        self.emit_layer_event(layer, "closed", ());
        if let Ok(listeners) = LayerListeners::of(&self.lua.lua) {
            listeners.0.forget(Layer(layer.clone()).id());
        }
    }
}

impl UserData for Layer {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("namespace", |_, this| Ok(this.0.namespace().to_owned()));
        fields.add_field_method_get("kind", |_, _| Ok("layer"));
        fields.add_field_method_get("depth", |_, this| Ok(this.depth_name()));
        fields.add_field_method_get("output", |_, this| Ok(this.output()));
        fields.add_field_method_get("position", |_, this| this.position());
        fields.add_field_method_get("size", |_, this| this.size());
        fields.add_field_method_get("requested_size", |_, this| {
            let properties = LayerProperties::of(&this.0);
            Ok(LuaSize::<i32, Logical>((properties.requested_width, properties.requested_height).into()))
        });
        fields.add_field_method_get("anchor", |lua, this| this.anchor(lua));
        fields.add_field_method_get("margin", |lua, this| this.margin(lua));
        fields.add_field_method_get("exclusive_zone", |_, this| Ok(LayerProperties::of(&this.0).exclusive_zone));
        fields.add_field_method_get("exclusive_edge", |_, this| {
            Ok(LayerProperties::of(&this.0).exclusive_edge.and_then(edge_name))
        });
        fields.add_field_method_get("keyboard_interactivity", |_, this| Ok(this.keyboard_interactivity()));
        fields.add_field_method_get("has_content", |_, this| Ok(layer_has_content(&this.0)));
    }

    fn add_methods<M: mlua::prelude::LuaUserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Layer");
        methods.add_method("close", |_, this, _: ()| {
            this.close();
            Ok(())
        });
        methods.add_method("on", |lua, this, (event_name, handler): (String, Function)| {
            LayerListeners::of(lua)?.0.listen(lua, this.id(), event_name, handler)
        });

        lua_eq!(methods);
    }
}

lua_typedef!(LayerList => LayerList {
    extends "List<Layer>";
    use new_layer => Layer;
    fn namespace(name: string) -> Array<Layer>;
    fn depth(depth: LayerDepth) -> Array<Layer>;
    fn on_output(name: string) -> Array<Layer>;
    fn under(point: Point) -> Option<Layer>;
});

lua_typedef!(Layer => Layer {
    let namespace: string;
    let kind: string;
    let depth: LayerDepth;
    let output: Option<Output>;
    let position: Point;
    let size: Size;
    let requested_size: Size;
    let anchor: LayerAnchor;
    let margin: LayerMargin;
    let exclusive_zone: integer;
    let exclusive_edge: Option<string>;
    let keyboard_interactivity: string;
    let has_content: boolean;
    event first_content(layer: Layer);
    event changed(layer: Layer);
    event closed(layer: Layer);
    fn close() -> nil;
});
