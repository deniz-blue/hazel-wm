use std::{cell::RefCell, rc::Rc};

use mlua::{AnyUserData, FromLua, IntoLua, Lua, Table, UserData, UserDataMethods, Value};

use crate::{
    compositor::GlobalHazel,
    drawing::{
        container::DrawableContainer,
        drawable::{ContainerParent, Drawable, DrawableImage, DrawableParent, DrawableRect},
        drawable_text::DrawableText,
        events::DRAWABLE_EVENTS,
        generation::note_change,
        lua::{
            drawable_fields::{
                CONTAINER_FIELDS, DrawableField, IMAGE_FIELDS, PLACEMENT_FIELDS, RECT_FIELDS, SHORTHAND_FIELDS, TEXT_FIELDS, WINDOW_FIELDS,
                drawable_from_table, get_field, image_path, load_image, pictured_window, set_field,
            },
            text::{MEASURE_SIGNATURE, measure},
        },
        store::SharedDrawable,
        window_picture::DrawableWindow,
    },
    geometry::{LuaPoint, LuaRect},
    lua::{
        collections::readonly_list::add_readonly_list_methods,
        typedefs::{
            descriptions::{Description, describe},
            luals::ClassTypedef,
            typed_registration::{GlobalClass, TypedMethods, describe_parent},
        },
        userdata::metamethods::add_text_metamethods,
    },
};

struct DrawableKind {
    class: &'static str,
    kind: &'static str,
    own_fields: &'static [DrawableField],
    required_in_spec: Option<&'static str>,
}

fn set_drawable_field(shared: &SharedDrawable, name: &str, value: &Value) -> mlua::Result<()> {
    if name == "kind" {
        return Err(mlua::Error::external(format!(
            "{}.kind is read-only; make a new one with DrawableRect, DrawableText, DrawableImage, DrawableWindow or DrawableContainer",
            shared.borrow().type_name()
        )));
    }
    if name == "drawn_rect" {
        return Err(mlua::Error::external("drawn_rect is read-only; it is where the drawable was last drawn"));
    }
    if name == "drawables" && matches!(&*shared.borrow(), Drawable::Container(_)) {
        return replace_drawables(&DrawableParent::Container(ContainerParent(shared.clone())), value.clone());
    }
    GlobalHazel::try_with(|hazel| {
        let mut next = shared.borrow().clone();
        let compositor = &mut hazel.compositor;
        set_field(&mut next, name, value, compositor.frame_clock.now_ms(), &mut compositor.drawing.images)?;
        next.check().map_err(mlua::Error::external)?;
        *shared.borrow_mut() = next;
        note_change();
        Ok(())
    })
}

trait DrawableHandle: UserData + Sized + 'static {
    const KIND: DrawableKind;
    fn shared(&self) -> &SharedDrawable;
}

fn add_drawable_methods<T: DrawableHandle, M: UserDataMethods<T>>(methods: &mut M) {
    describe_parent(|| "Drawable".to_owned());
    describe(|| Description::Field(format!("kind: {:?}", T::KIND.kind)));
    for field in T::KIND.own_fields {
        describe(|| Description::Field(format!("{}: {}", field.name, field.lua_type)));
    }
    methods.add_meta_function(mlua::MetaMethod::Eq, |_, (left, right): (AnyUserData, AnyUserData)| {
        Ok(match (AnyDrawable::from_userdata(&left), AnyDrawable::from_userdata(&right)) {
            (Some(left), Some(right)) => Rc::ptr_eq(&left.0, &right.0),
            _ => false,
        })
    });
    methods.add_method("contains", |_, this, point: LuaPoint| GlobalHazel::with(|hazel| hazel.compositor.drawing.contains(this.shared(), point.0)));
    methods.add_events(DRAWABLE_EVENTS, |lua, this, event_name, handler| {
        DRAWABLE_EVENTS.check("a Drawable", &event_name)?;
        let events = this.shared().borrow().placement().events.0.clone();
        events.add_function(lua, event_name, handler)
    });
    methods.add_meta_method(mlua::MetaMethod::Index, |lua, this, name: String| match name.as_str() {
        "drawn_rect" => GlobalHazel::with(|hazel| hazel.compositor.drawing.drawn_rect(this.shared()).map(LuaRect))?.into_lua(lua),
        "drawables" if matches!(&*this.shared().borrow(), Drawable::Container(_)) => {
            DrawableList(DrawableParent::Container(ContainerParent(this.shared().clone()))).into_lua(lua)
        }
        _ => get_field(lua, &this.shared().borrow(), &name),
    });
    methods.add_meta_method(mlua::MetaMethod::NewIndex, |_, this, (name, value): (String, Value)| set_drawable_field(this.shared(), &name, &value));
    add_text_metamethods(methods, |_, this| Ok(this.shared().borrow().type_name().to_owned()));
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
    LuaDrawableRect => DrawableKind { class: "DrawableRect", kind: "rect", own_fields: &RECT_FIELDS, required_in_spec: None },
    LuaDrawableText => DrawableKind { class: "DrawableText", kind: "text", own_fields: &TEXT_FIELDS, required_in_spec: None },
    LuaDrawableImage => DrawableKind { class: "DrawableImage", kind: "image", own_fields: &IMAGE_FIELDS, required_in_spec: Some("path") },
    LuaDrawableWindow => DrawableKind { class: "DrawableWindow", kind: "window", own_fields: &WINDOW_FIELDS, required_in_spec: Some("window") },
    LuaDrawableContainer => DrawableKind { class: "DrawableContainer", kind: "container", own_fields: &CONTAINER_FIELDS, required_in_spec: None },
);

const DRAWABLE_KINDS: [DrawableKind; 5] =
    [LuaDrawableRect::KIND, LuaDrawableText::KIND, LuaDrawableImage::KIND, LuaDrawableWindow::KIND, LuaDrawableContainer::KIND];

#[derive(Clone)]
pub struct AnyDrawable(pub SharedDrawable);

impl AnyDrawable {
    pub fn from_userdata(data: &AnyUserData) -> Option<Self> {
        let shared = if let Ok(handle) = data.borrow::<LuaDrawableRect>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableText>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableImage>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableWindow>() {
            handle.0.clone()
        } else if let Ok(handle) = data.borrow::<LuaDrawableContainer>() {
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
            Drawable::Container(_) => |shared, lua| LuaDrawableContainer(shared).into_lua(lua),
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

fn new_container(spec: Option<Table>) -> mlua::Result<LuaDrawableContainer> {
    let shared = drawable_with_spec(Drawable::Container(DrawableContainer::default()), spec.clone())?;
    if let Some(drawables) = spec.map(|spec| spec.get::<Value>("drawables")).transpose()?.filter(|drawables| !matches!(drawables, Value::Nil)) {
        replace_drawables(&DrawableParent::Container(ContainerParent(shared.clone())), drawables)?;
    }
    Ok(LuaDrawableContainer(shared))
}

fn new_window_picture(spec: Option<Table>) -> mlua::Result<LuaDrawableWindow> {
    let spec = spec.ok_or_else(|| mlua::Error::external("DrawableWindow takes a table with at least a window"))?;
    let window = pictured_window(&spec.get::<Value>("window")?)?.ok_or_else(|| mlua::Error::external("DrawableWindow needs a window to show"))?;
    drawable_with_spec(Drawable::Window(DrawableWindow::new(Some(window))), Some(spec)).map(LuaDrawableWindow)
}

fn new_image(spec: Option<Table>) -> mlua::Result<LuaDrawableImage> {
    let spec = spec.ok_or_else(|| mlua::Error::external("DrawableImage takes a table with at least a path"))?;
    let path = image_path(&spec.get::<Value>("path")?)?;
    let image = GlobalHazel::try_with(|hazel| load_image(&path, &mut hazel.compositor.drawing.images))?;
    drawable_with_spec(Drawable::Image(DrawableImage::new(path, image)), Some(spec)).map(LuaDrawableImage)
}

fn install_drawable_class<H: IntoLua + 'static>(
    lua: &Lua,
    class: &'static str,
    signatures: &'static [&'static str],
    make: fn(Option<Table>) -> mlua::Result<H>,
    add_functions: impl FnOnce(&GlobalClass) -> mlua::Result<()>,
) -> mlua::Result<()> {
    let global = GlobalClass::new(lua, class)?;
    global.set_constructor(signatures, lua.create_function(move |_, spec: Option<Table>| make(spec))?)?;
    add_functions(&global)?;
    global.install()
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    install_drawable_class(
        lua,
        "DrawableRect",
        &["(spec: DrawableRectSpec?): DrawableRect"],
        |spec| drawable_with_spec(Drawable::Rect(DrawableRect::default()), spec).map(LuaDrawableRect),
        |_| Ok(()),
    )?;
    install_drawable_class(
        lua,
        "DrawableText",
        &["(spec: DrawableTextSpec?): DrawableText"],
        |spec| drawable_with_spec(Drawable::Text(DrawableText::default()), spec).map(LuaDrawableText),
        |class| class.add_function(MEASURE_SIGNATURE, measure),
    )?;
    install_drawable_class(lua, "DrawableImage", &["(spec: DrawableImageSpec): DrawableImage"], new_image, |_| Ok(()))?;
    install_drawable_class(lua, "DrawableWindow", &["(spec: DrawableWindowSpec): DrawableWindow"], new_window_picture, |_| Ok(()))?;
    install_drawable_class(lua, "DrawableContainer", &["(spec: DrawableContainerSpec?): DrawableContainer"], new_container, |_| Ok(()))
}

pub fn drawable_base_class() -> ClassTypedef {
    let kinds: Vec<_> = DRAWABLE_KINDS.iter().map(|kind| format!("{:?}", kind.kind)).collect();
    let mut fields = vec![format!("kind: {}", kinds.join("|"))];
    fields.extend(PLACEMENT_FIELDS.iter().map(|field| format!("{}: {}", field.name, field.lua_type)));
    fields.push("drawn_rect: Rect? # read-only; where the drawable was last drawn, in global coordinates, nil before its first draw".to_owned());
    let contains = "contains(point: Point): boolean # whether the point, in global coordinates, is inside any copy of the drawable as last drawn".to_owned();
    ClassTypedef { name: "Drawable".to_owned(), fields, methods: vec![vec![contains]], ..Default::default() }
}

fn optional(lua_type: &str) -> String {
    if lua_type.ends_with('?') { lua_type.to_owned() } else { format!("{lua_type}?") }
}

pub fn drawable_spec_classes() -> Vec<ClassTypedef> {
    DRAWABLE_KINDS
        .iter()
        .map(|kind| {
            let shorthands = SHORTHAND_FIELDS.iter().map(|(shorthand, _)| shorthand);
            let fields = PLACEMENT_FIELDS
                .iter()
                .chain(shorthands)
                .chain(kind.own_fields)
                .map(|field| {
                    let lua_type =
                        if kind.required_in_spec == Some(field.name) { field.lua_type.trim_end_matches('?').to_owned() } else { optional(field.lua_type) };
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
        Value::Nil => Ok(vec![]),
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

pub fn replace_drawables(parent: &DrawableParent, value: Value) -> mlua::Result<()> {
    check_parent_alive(parent)?;
    let drawables = drawables_in(value)?;
    GlobalHazel::try_with(|hazel| hazel.compositor.drawing.replace(parent, drawables).map_err(mlua::Error::external))
}

impl UserData for DrawableList {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_readonly_list_methods(methods, "Drawable", |this: &Self| {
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
