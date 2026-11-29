use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::{cell::RefCell, rc::Rc};

use mlua::{AnyUserData, FromLua, IntoLua, Lua, Table, UserData, UserDataMethods, Value};

use crate::{
    core::{
        GlobalHazel,
        drawing::{
            drawable::{Drawable, DrawableImage, DrawableParent, DrawableRect, DrawableText},
            store::SharedDrawable,
            window_picture::DrawableWindow,
        },
    },
    lua::api::{
        drawable_fields::{
            DrawableField, HEIGHT_FIELD, IMAGE_FIELDS, PLACEMENT_FIELDS, RECT_FIELDS, TEXT_FIELDS, WINDOW_FIELDS, drawable_from_table, get_field,
            image_path, load_image, pictured_window, set_field,
        },
        list::add_list_methods,
        geometry::LuaRect,
    },
    lua::typedefs::{
        descriptions::{Description, describe},
        luals::ClassTypedef,
        signature::signature_name,
        typed_registration::{GlobalTable, TypedMethods, describe_parent},
    },
};

const DRAWN_RECT: &str = "drawn_rect(): Rect?";

pub struct DrawableKind {
    pub class: &'static str,
    pub kind: &'static str,
    pub has_height: bool,
    pub own_fields: &'static [DrawableField],
    pub required_in_spec: Option<&'static str>,
}

impl DrawableKind {
    fn fields(&self) -> impl Iterator<Item = &'static DrawableField> {
        self.has_height.then_some(&HEIGHT_FIELD).into_iter().chain(self.own_fields)
    }
}

fn set_drawable_field(shared: &SharedDrawable, name: &str, value: &Value) -> mlua::Result<()> {
    if name == "kind" {
        return Err(mlua::Error::external(format!(
            "{}.kind is read-only; make a new one with Drawable.rect, Drawable.text, Drawable.image or Drawable.window",
            shared.borrow().type_name()
        )));
    }
    GlobalHazel::try_with(|hazel| {
        let mut next = shared.borrow().clone();
        let compositor = &mut hazel.compositor;
        set_field(&mut next, name, value, compositor.frame_clock.now_ms(), &mut compositor.drawing.images)?;
        next.check().map_err(mlua::Error::external)?;
        compositor.drawing.check_change_fits_lists(shared, &next).map_err(mlua::Error::external)?;
        *shared.borrow_mut() = next;
        Ok(())
    })
}

pub trait DrawableHandle: UserData + Sized + 'static {
    const KIND: DrawableKind;
    fn shared(&self) -> &SharedDrawable;
}

fn add_drawable_methods<T: DrawableHandle, M: UserDataMethods<T>>(methods: &mut M) {
    describe_parent(|| "Drawable".to_owned());
    describe(|| Description::Field(format!("kind: {:?}", T::KIND.kind)));
    for field in T::KIND.fields() {
        describe(|| Description::Field(format!("{}: {}", field.name, field.lua_type)));
    }
    methods.add_meta_function(mlua::MetaMethod::Eq, |_, (left, right): (AnyUserData, AnyUserData)| {
        Ok(match (AnyDrawable::from_userdata(&left), AnyDrawable::from_userdata(&right)) {
            (Some(left), Some(right)) => Rc::ptr_eq(&left.0, &right.0),
            _ => false,
        })
    });
    methods.add_meta_method(mlua::MetaMethod::Index, |lua, this, name: String| get_field(lua, &this.shared().borrow(), &name));
    methods.add_meta_method(mlua::MetaMethod::NewIndex, |_, this, (name, value): (String, Value)| set_drawable_field(this.shared(), &name, &value));
    methods.add_meta_method(mlua::MetaMethod::ToString, |_, this, ()| Ok(this.shared().borrow().type_name()));
    methods.add_method(signature_name(DRAWN_RECT), |_, this, ()| Ok(this.shared().borrow().placement().drawn_area().map(LuaRect)));
}

macro_rules! drawable_handles {
    ($($handle:ident => $kind:expr),* $(,)?) => {
        $(
            #[derive(Clone)]
            pub struct $handle(pub SharedDrawable);

            impl DrawableHandle for $handle {
                const KIND: DrawableKind = $kind;

                fn shared(&self) -> &SharedDrawable {
                    &self.0
                }
            }

            impl UserData for $handle {
                fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
                    add_drawable_methods(methods);
                }
            }
        )*
    };
}

drawable_handles!(
    LuaDrawableRect => DrawableKind { class: "DrawableRect", kind: "rect", has_height: true, own_fields: &RECT_FIELDS, required_in_spec: None },
    LuaDrawableText => DrawableKind { class: "DrawableText", kind: "text", has_height: false, own_fields: &TEXT_FIELDS, required_in_spec: None },
    LuaDrawableImage => DrawableKind { class: "DrawableImage", kind: "image", has_height: true, own_fields: &IMAGE_FIELDS, required_in_spec: Some("path") },
    LuaDrawableWindow => DrawableKind { class: "DrawableWindow", kind: "window", has_height: true, own_fields: &WINDOW_FIELDS, required_in_spec: Some("window") },
);

const DRAWABLE_KINDS: [DrawableKind; 4] = [LuaDrawableRect::KIND, LuaDrawableText::KIND, LuaDrawableImage::KIND, LuaDrawableWindow::KIND];

#[derive(Clone)]
pub struct AnyDrawable(pub SharedDrawable);

impl AnyDrawable {
    fn from_userdata(data: &AnyUserData) -> Option<Self> {
        let shared = if let Ok(handle) = data.borrow::<LuaDrawableRect>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableText>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableImage>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableWindow>() {
            handle.0.clone()
        } else {
            return None;
        };
        Some(Self(shared))
    }
}

impl FromLua for AnyDrawable {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match &value {
            Value::UserData(data) => Self::from_userdata(data),
            _ => None,
        }
        .ok_or_else(|| mlua::Error::external(format!("expected a Drawable, got a {}", value.type_name())))
    }
}

impl IntoLua for AnyDrawable {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let wrap: fn(SharedDrawable, &Lua) -> mlua::Result<Value> = match &*self.0.borrow() {
            Drawable::Rect(_) => |shared, lua| LuaDrawableRect(shared).into_lua(lua),
            Drawable::Text(_) => |shared, lua| LuaDrawableText(shared).into_lua(lua),
            Drawable::Image(_) => |shared, lua| LuaDrawableImage(shared).into_lua(lua),
            Drawable::Window(_) => |shared, lua| LuaDrawableWindow(shared).into_lua(lua),
        };
        wrap(self.0, lua)
    }
}

fn shared_drawable(drawable: Drawable) -> SharedDrawable {
    Rc::new(RefCell::new(drawable))
}

fn drawable_with_spec(empty: Drawable, spec: Option<Table>) -> mlua::Result<SharedDrawable> {
    let drawable = match spec {
        Some(spec) => GlobalHazel::try_with(|hazel| {
            let compositor = &mut hazel.compositor;
            drawable_from_table(empty, &spec, compositor.frame_clock.now_ms(), &mut compositor.drawing.images)
        })?,
        None => empty,
    };
    Ok(shared_drawable(drawable))
}

fn new_window_picture(spec: Option<Table>) -> mlua::Result<LuaDrawableWindow> {
    let spec = spec.ok_or_else(|| mlua::Error::external("Drawable.window takes a table with at least a window"))?;
    let window = pictured_window(&spec.get::<Value>("window")?)?
        .ok_or_else(|| mlua::Error::external("Drawable.window needs a window to show"))?;
    drawable_with_spec(Drawable::Window(DrawableWindow::new(Some(window))), Some(spec)).map(LuaDrawableWindow)
}

fn new_image(spec: Option<Table>) -> mlua::Result<LuaDrawableImage> {
    let spec = spec.ok_or_else(|| mlua::Error::external("Drawable.image takes a table with at least a path"))?;
    let path = image_path(&spec.get::<Value>("path")?)?;
    let image = GlobalHazel::try_with(|hazel| load_image(&path, &mut hazel.compositor.drawing.images))?;
    drawable_with_spec(Drawable::Image(DrawableImage::new(path, image)), Some(spec)).map(LuaDrawableImage)
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    let constructors = GlobalTable::new(lua, "Drawable")?;
    constructors.add_function("rect(spec: DrawableRectSpec?): DrawableRect", |_, spec: Option<Table>| {
        drawable_with_spec(Drawable::Rect(DrawableRect::default()), spec).map(LuaDrawableRect)
    })?;
    constructors.add_function("text(spec: DrawableTextSpec?): DrawableText", |_, spec: Option<Table>| {
        drawable_with_spec(Drawable::Text(DrawableText::default()), spec).map(LuaDrawableText)
    })?;
    constructors.add_function("image(spec: DrawableImageSpec): DrawableImage", |_, spec: Option<Table>| new_image(spec))?;
    constructors.add_function("window(spec: DrawableWindowSpec): DrawableWindow", |_, spec: Option<Table>| new_window_picture(spec))?;
    constructors.install()
}

pub fn drawable_base_class() -> ClassTypedef {
    let kinds: Vec<_> = DRAWABLE_KINDS.iter().map(|kind| format!("{:?}", kind.kind)).collect();
    let mut fields = vec![format!("kind: {}", kinds.join("|"))];
    fields.extend(PLACEMENT_FIELDS.iter().map(|field| format!("{}: {}", field.name, field.lua_type)));
    ClassTypedef { name: "Drawable".to_owned(), fields, methods: vec![vec![DRAWN_RECT.to_owned()]], ..Default::default() }
}

fn optional(lua_type: &str) -> String {
    if lua_type.ends_with('?') { lua_type.to_owned() } else { format!("{lua_type}?") }
}

pub fn drawable_spec_classes() -> Vec<ClassTypedef> {
    DRAWABLE_KINDS
        .iter()
        .map(|kind| {
            let fields = PLACEMENT_FIELDS
                .iter()
                .chain(kind.fields())
                .map(|field| {
                    let lua_type = if kind.required_in_spec == Some(field.name) { field.lua_type.trim_end_matches('?').to_owned() } else { optional(field.lua_type) };
                    format!("{}: {lua_type}", field.name)
                })
                .collect();
            ClassTypedef { name: format!("{}Spec", kind.class), fields, ..Default::default() }
        })
        .collect()
}

pub struct DrawableList(pub DrawableParent);

fn check_parent_alive(parent: &DrawableParent) -> mlua::Result<()> {
    match parent {
        DrawableParent::Output(output) if output.upgrade().is_none() => Err(mlua::Error::external("the output is gone")),
        _ => Ok(()),
    }
}

fn drawables_in(value: Value) -> mlua::Result<Vec<SharedDrawable>> {
    match value {
        Value::Nil => Ok(Vec::new()),
        Value::Table(table) => table
            .sequence_values::<Value>()
            .enumerate()
            .map(|(index, item)| {
                let not_a_drawable = || mlua::Error::external(format!("item {} of the table is not a Drawable", index + 1));
                match item.map_err(|_| not_a_drawable())? {
                    Value::UserData(data) => AnyDrawable::from_userdata(&data).map(|drawable| drawable.0).ok_or_else(not_a_drawable),
                    _ => Err(not_a_drawable()),
                }
            })
            .collect(),
        Value::UserData(data) if data.is::<DrawableList>() => {
            let list = data.borrow::<DrawableList>()?;
            GlobalHazel::with(|hazel| hazel.compositor.drawing.drawables_of(&list.0))
        }
        other => Err(mlua::Error::external(format!("drawables takes a table of Drawables or another DrawableList, got a {}", other.type_name()))),
    }
}

pub fn replace_drawables(parent: DrawableParent, value: Value) -> mlua::Result<()> {
    check_parent_alive(&parent)?;
    let drawables = drawables_in(value)?;
    GlobalHazel::try_with(|hazel| hazel.compositor.drawing.replace(&parent, drawables).map_err(mlua::Error::external))
}

impl UserData for DrawableList {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "DrawableList");
        add_list_methods(methods, "DrawableList", "Drawable", |this: &DrawableList| {
            GlobalHazel::with(|hazel| hazel.compositor.drawing.drawables_of(&this.0).into_iter().map(AnyDrawable).collect())
        });
        methods.add_typed_method("add(drawable: Drawable)", |_, this, drawable: AnyDrawable| {
            check_parent_alive(&this.0)?;
            GlobalHazel::try_with(|hazel| hazel.compositor.drawing.add(&this.0, drawable.0.clone()).map_err(mlua::Error::external))
        });
        methods.add_typed_method("remove(drawable: Drawable): boolean", |_, this, drawable: AnyDrawable| {
            GlobalHazel::with(|hazel| hazel.compositor.drawing.remove(&this.0, &drawable.0))
        });
        methods.add_typed_method("clear()", |_, this, ()| GlobalHazel::with(|hazel| hazel.compositor.drawing.clear(&this.0)));
    }
}
