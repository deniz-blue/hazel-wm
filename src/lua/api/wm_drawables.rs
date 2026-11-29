use crate::lua::api::unknown_fields::add_unknown_field_errors;
use std::{cell::RefCell, rc::Rc};

use mlua::{AnyUserData, Lua, Table, UserData, UserDataRef, Value};

use crate::{
    core::{
        GlobalHazel,
        drawing::{
            drawable::{Drawable as DrawableValue, DrawableParent},
            store::SharedDrawable,
        },
    },
    lua::api::{
        drawable_fields::{drawable_from_table, get_field, image_path, load_image, pictured_window, set_field},
        list::add_list_methods,
    },
    lua_eq, lua_typedef,
};

#[derive(Clone)]
pub struct Drawable(pub SharedDrawable);

impl PartialEq for Drawable {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Drawable {
    fn set(&self, name: &str, value: &Value) -> mlua::Result<()> {
        if name == "kind" {
            return Err(mlua::Error::external("a Drawable's kind is read-only; make a new one with Drawable.rect, Drawable.text, Drawable.image or Drawable.window"));
        }
        GlobalHazel::try_with(|hazel| {
            let mut next = self.0.borrow().clone();
            let compositor = &mut hazel.compositor;
            set_field(&mut next, name, value, compositor.frame_clock.now_ms(), &mut compositor.drawing.images)?;
            next.check().map_err(mlua::Error::external)?;
            if next.anchors_end() && compositor.drawing.is_on_desktop(&self.0) {
                return Err(mlua::Error::external("this drawable is in wm.drawables, and the desktop has no right or bottom edge to anchor to"));
            }
            *self.0.borrow_mut() = next;
            Ok(())
        })
    }
}

impl UserData for Drawable {
    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        lua_eq!(methods);
        methods.add_meta_method(mlua::MetaMethod::Index, |lua, this, name: String| get_field(lua, &this.0.borrow(), &name));
        methods.add_meta_method(mlua::MetaMethod::NewIndex, |_, this, (name, value): (String, Value)| this.set(&name, &value));
        methods.add_meta_method(mlua::MetaMethod::ToString, |_, this, ()| Ok(format!("Drawable {}", this.0.borrow().content.kind())));
    }
}

pub const DRAWABLE_TYPEDEFS: &[&str] = &[
    "---@alias DrawableLayer \"background\"|\"bottom\"|\"top\"|\"overlay\"",
    "---@alias TextAlign \"left\"|\"center\"|\"right\"",
    "---@alias ImageFit \"stretch\"|\"contain\"|\"cover\"",
    "",
    "--- A rectangle, a line of text, a PNG image or a picture of a window. It draws nothing by itself; it is drawn in each DrawableList it is in,",
    "--- relative to that list's window, output or the desktop. Setting a field changes it everywhere it is drawn.",
    "--- Fields marked Animated take a plain value or an Animated one and read back as Animated; nil clears an anchor.",
    "--- Each axis takes at most two of left, right and width (top, bottom and height).",
    "---@class Drawable",
    "---@field kind \"rect\"|\"text\"|\"image\"|\"window\" read-only",
    "---@field left AnimatedOr<integer>? offset from the parent's left edge",
    "---@field top AnimatedOr<integer>?",
    "---@field right AnimatedOr<integer>? offset from the parent's right edge; not in wm.drawables",
    "---@field bottom AnimatedOr<integer>? not in wm.drawables",
    "---@field width AnimatedOr<integer>? on text, the box the text is aligned in; on an image or window, nil means its own width",
    "---@field height AnimatedOr<integer>? not on text; on an image or window, nil means its own height",
    "---@field z integer higher is in front; equal z keeps list order, later in front. On a window, below 0 is behind the window's surface; in wm.drawables, behind all windows",
    "---@field layer DrawableLayer? only used in an output's list; nil means \"top\"",
    "---@field visible boolean",
    "---@field fill AnimatedOr<string>? rect only, \"#rrggbb[aa]\"; nil for none",
    "---@field radius AnimatedOr<integer> rect only, corner radius",
    "---@field border_width AnimatedOr<integer> rect only, drawn inside the rectangle",
    "---@field border_color AnimatedOr<string> rect only",
    "---@field text string text only",
    "---@field font Font text only; setting it replaces the whole font",
    "---@field color AnimatedOr<string> text only",
    "---@field max_width integer? text only; longer text is cut with an ellipsis, or wrapped with wrap = true",
    "---@field wrap boolean text only; with max_width, break lines instead of cutting",
    "---@field align TextAlign text only, where the text sits in its box",
    "---@field path string image only; a PNG file, relative paths are from the config directory. Setting it loads the file, or errors naming the path",
    "---@field fit ImageFit image and window; contain shows the whole image inside the box, cover fills the box and crops the rest",
    "---@field window Window? window only; nil once the window has closed, while its last frame stays drawn",
    "---@field popups boolean window only; draw the window's popups too, default false",
    "",
    "---@class RectSpec",
    "---@field left AnimatedOr<integer>?",
    "---@field top AnimatedOr<integer>?",
    "---@field right AnimatedOr<integer>?",
    "---@field bottom AnimatedOr<integer>?",
    "---@field width AnimatedOr<integer>?",
    "---@field height AnimatedOr<integer>?",
    "---@field z integer?",
    "---@field layer DrawableLayer?",
    "---@field visible boolean?",
    "---@field fill AnimatedOr<string>?",
    "---@field radius AnimatedOr<integer>?",
    "---@field border_width AnimatedOr<integer>?",
    "---@field border_color AnimatedOr<string>?",
    "",
    "---@class TextSpec",
    "---@field left AnimatedOr<integer>?",
    "---@field top AnimatedOr<integer>?",
    "---@field right AnimatedOr<integer>?",
    "---@field bottom AnimatedOr<integer>?",
    "---@field width AnimatedOr<integer>?",
    "---@field z integer?",
    "---@field layer DrawableLayer?",
    "---@field visible boolean?",
    "---@field text string?",
    "---@field font Font?",
    "---@field color AnimatedOr<string>?",
    "---@field max_width integer?",
    "---@field wrap boolean?",
    "---@field align TextAlign?",
    "",
    "---@class ImageSpec",
    "---@field path string",
    "---@field fit ImageFit?",
    "---@field left AnimatedOr<integer>?",
    "---@field top AnimatedOr<integer>?",
    "---@field right AnimatedOr<integer>?",
    "---@field bottom AnimatedOr<integer>?",
    "---@field width AnimatedOr<integer>?",
    "---@field height AnimatedOr<integer>?",
    "---@field z integer?",
    "---@field layer DrawableLayer?",
    "---@field visible boolean?",
    "",
    "---@class WindowPictureSpec",
    "---@field window Window",
    "---@field popups boolean?",
    "---@field fit ImageFit?",
    "---@field left AnimatedOr<integer>?",
    "---@field top AnimatedOr<integer>?",
    "---@field right AnimatedOr<integer>?",
    "---@field bottom AnimatedOr<integer>?",
    "---@field width AnimatedOr<integer>?",
    "---@field height AnimatedOr<integer>?",
    "---@field z integer?",
    "---@field layer DrawableLayer?",
    "---@field visible boolean?",
    "",
    "---@class DrawableConstructors",
    "Drawable = {}",
    "",
    "---@param spec RectSpec?",
    "---@return Drawable",
    "function Drawable.rect(spec) end",
    "",
    "---@param spec TextSpec?",
    "---@return Drawable",
    "function Drawable.text(spec) end",
    "",
    "---@param spec ImageSpec",
    "---@return Drawable",
    "function Drawable.image(spec) end",
    "",
    "--- A copy of a window's surfaces scaled into the box. It takes no input.",
    "---@param spec WindowPictureSpec",
    "---@return Drawable",
    "function Drawable.window(spec) end",
    "",
];

fn new_drawable(empty: DrawableValue, spec: Option<Table>) -> mlua::Result<Drawable> {
    let drawable = match spec {
        Some(spec) => GlobalHazel::try_with(|hazel| {
            let compositor = &mut hazel.compositor;
            drawable_from_table(empty, &spec, compositor.frame_clock.now_ms(), &mut compositor.drawing.images)
        })?,
        None => empty,
    };
    Ok(Drawable(Rc::new(RefCell::new(drawable))))
}

fn new_window_picture(spec: Option<Table>) -> mlua::Result<Drawable> {
    let spec = spec.ok_or_else(|| mlua::Error::external("Drawable.window takes a table with at least a window"))?;
    let window = pictured_window(&spec.get::<Value>("window")?)?
        .ok_or_else(|| mlua::Error::external("Drawable.window needs a window to show"))?;
    new_drawable(DrawableValue::window_picture(Some(window)), Some(spec))
}

fn new_image(spec: Option<Table>) -> mlua::Result<Drawable> {
    let spec = spec.ok_or_else(|| mlua::Error::external("Drawable.image takes a table with at least a path"))?;
    let path = image_path(&spec.get::<Value>("path")?)?;
    let image = GlobalHazel::try_with(|hazel| load_image(&path, &mut hazel.compositor.drawing.images))?;
    new_drawable(DrawableValue::image(path, image), Some(spec))
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    let constructors = lua.create_table()?;
    constructors.set("rect", lua.create_function(|_, spec: Option<Table>| new_drawable(DrawableValue::rectangle(), spec))?)?;
    constructors.set("text", lua.create_function(|_, spec: Option<Table>| new_drawable(DrawableValue::text(), spec))?)?;
    constructors.set("image", lua.create_function(|_, spec: Option<Table>| new_image(spec))?)?;
    constructors.set("window", lua.create_function(|_, spec: Option<Table>| new_window_picture(spec))?)?;
    lua.globals().set("Drawable", constructors)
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
            .sequence_values::<AnyUserData>()
            .enumerate()
            .map(|(index, item)| {
                let item = item.map_err(|_| mlua::Error::external(format!("item {} of the table is not a Drawable", index + 1)))?;
                let drawable = item
                    .borrow::<Drawable>()
                    .map_err(|_| mlua::Error::external(format!("item {} of the table is not a Drawable", index + 1)))?;
                Ok(drawable.0.clone())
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
        add_list_methods(methods, "DrawableList", |this: &DrawableList| {
            GlobalHazel::with(|hazel| hazel.compositor.drawing.drawables_of(&this.0).into_iter().map(Drawable).collect())
        });
        methods.add_method("add", |_, this, drawable: UserDataRef<Drawable>| {
            check_parent_alive(&this.0)?;
            GlobalHazel::try_with(|hazel| hazel.compositor.drawing.add(&this.0, drawable.0.clone()).map_err(mlua::Error::external))
        });
        methods.add_method("remove", |_, this, drawable: UserDataRef<Drawable>| {
            GlobalHazel::with(|hazel| hazel.compositor.drawing.remove(&this.0, &drawable.0))
        });
        methods.add_method("clear", |_, this, ()| GlobalHazel::with(|hazel| hazel.compositor.drawing.clear(&this.0)));
    }
}

lua_typedef!(DrawableList => DrawableList {
    extends "List<Drawable>";
    fn add(drawable: Drawable) -> nil;
    fn remove(drawable: Drawable) -> boolean;
    fn clear() -> nil;
});
