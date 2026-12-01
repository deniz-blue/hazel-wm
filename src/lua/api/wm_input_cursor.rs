use crate::lua::api::wm_input_seats::seat_name_or_none;
use crate::lua::api::metamethods::add_text_metamethods;
use mlua::{AppDataRef, Lua, UserData, Value as LuaValue};
use smithay::input::pointer::PointerHandle;

use crate::{
    core::{
        GlobalHazel, Hazel,
        animation::value::{Value, ValueKind},
        drawing::drawable::DrawableParent,
        input::{
            cursor::{CursorSettings, CursorShape, app_shape_name, default_cursor_size},
            pointer::PointerState,
        },
    },
    lua::{
        api::{
            anim::LuaAnimated,
            anim_values::animated_from_lua,
            field_setter::add_field_setter,
            unknown_fields::add_unknown_field_errors,
            wm_drawables::{DrawableList, replace_drawables},
        },
        event_handler::ListenersById,
        event_list::EventList,
        typedefs::typed_registration::{TypedFields, TypedMethods},
    },
};

pub const CURSOR_EVENTS: EventList = EventList::only(&["app_shape_changed(cursor: Cursor)"]);

pub struct CursorListeners(pub ListenersById);

impl CursorListeners {
    pub fn register(lua: &Lua) {
        lua.set_app_data(Self(ListenersById::new("cursor", CURSOR_EVENTS)));
    }

    pub fn of(lua: &Lua) -> mlua::Result<AppDataRef<'_, Self>> {
        lua.app_data_ref::<Self>()
            .ok_or_else(|| mlua::Error::external("cursor listeners are not registered in this Lua state"))
    }
}

#[derive(Clone)]
pub struct Cursor(pub PointerHandle<Hazel>);

impl Cursor {
    fn with_state<T>(&self, f: impl FnOnce(&mut PointerState, f64) -> mlua::Result<T>) -> mlua::Result<T> {
        GlobalHazel::try_with(|hazel| {
            let now_ms = hazel.compositor.frame_clock.now_ms();
            let state = hazel.compositor.pointers.entry(self.0.clone()).or_insert_with(PointerState::new);
            f(state, now_ms)
        })
    }

    fn with_settings<T>(&self, f: impl FnOnce(&mut CursorSettings, f64) -> mlua::Result<T>) -> mlua::Result<T> {
        self.with_state(|state, now_ms| f(&mut state.cursor, now_ms))
    }

    fn set_size(&self, value: &LuaValue) -> mlua::Result<()> {
        if value.is_nil() {
            return self.with_settings(|settings, _| {
                settings.size.clear();
                Ok(())
            });
        }
        let size = animated_from_lua(value, Some(ValueKind::Number))?;
        let target = size.target().as_number();
        if !(target.is_finite() && target > 0.0) {
            return Err(mlua::Error::external(format!("cursor.size is more than 0, got {target}")));
        }
        self.with_settings(|settings, now_ms| {
            settings.size.assign(size, Value::number(default_cursor_size()), now_ms);
            Ok(())
        })
    }

    fn drawable_parent(&self) -> DrawableParent {
        DrawableParent::Cursor(self.0.clone())
    }
}

impl UserData for Cursor {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("shape: CursorShapeName? # nil shows the shape the app asked for", |_, this| this.with_settings(|settings, _| Ok(settings.shape.map(CursorShape::name))));
        add_field_setter(fields, "shape", |_, this, name: Option<String>| {
            let shape = name.map(|name| CursorShape::from_name(&name)).transpose().map_err(mlua::Error::external)?;
            this.with_settings(|settings, _| {
                settings.shape = shape;
                Ok(())
            })
        });
        fields.add_typed_field("app_shape: CursorShapeName|\"surface\"", |_, this| this.with_state(|state, _| Ok(app_shape_name(&state.app_cursor_image))));
        fields.add_typed_field("size: AnimatedOr<number>?", |_, this| this.with_settings(|settings, _| Ok(settings.size.animation().map(LuaAnimated))));
        add_field_setter(fields, "size", |_, this, value: LuaValue| this.set_size(&value));
        fields.add_typed_field("theme: string?", |_, this| this.with_settings(|settings, _| Ok(settings.theme.clone())));
        add_field_setter(fields, "theme", |_, this, theme: Option<String>| {
            if theme.as_deref().is_some_and(|theme| theme.trim().is_empty()) {
                return Err(mlua::Error::external("cursor.theme is a theme name or nil, got an empty string"));
            }
            this.with_settings(|settings, _| {
                settings.theme = theme;
                Ok(())
            })
        });
        fields.add_typed_field("drawables: DrawableList", |_, this| Ok(DrawableList(this.drawable_parent())));
        add_field_setter(fields, "drawables", |_, this, value: LuaValue| replace_drawables(&this.drawable_parent(), value));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Cursor");
        add_text_metamethods(methods, |_, this| Ok(format!("Cursor({})", seat_name_or_none(|compositor| compositor.seat_of_pointer(&this.0)))));
        methods.add_events(CURSOR_EVENTS, |lua, this, event_name, handler| {
            let id = this.with_state(|state, _| Ok(state.id))?;
            CursorListeners::of(lua)?.0.listen(lua, id, event_name, handler)
        });
    }
}

impl Hazel {
    pub fn emit_pending_cursor_shape_changes(&mut self) {
        let changed = std::mem::take(&mut self.compositor.pending_cursor_shape_changes);
        let lua = &self.lua.lua;
        let Ok(listeners) = CursorListeners::of(lua) else { return };
        for pointer in changed {
            let Some(id) = self.compositor.pointers.get(&pointer).map(|state| state.id) else { continue };
            let _ = listeners.0.emit(lua, id, "app_shape_changed", (), Cursor(pointer));
        }
    }

    pub fn take_cursor_settings(&mut self) -> Vec<(PointerHandle<Hazel>, CursorSettings)> {
        self.compositor
            .pointers
            .iter_mut()
            .map(|(pointer, state)| (pointer.clone(), std::mem::take(&mut state.cursor)))
            .collect()
    }

    pub fn restore_cursor_settings(&mut self, saved: Vec<(PointerHandle<Hazel>, CursorSettings)>) {
        for (pointer, settings) in saved {
            if let Some(state) = self.compositor.pointers.get_mut(&pointer) {
                state.cursor = settings;
            }
        }
    }
}
