use std::{path::PathBuf, rc::Rc};

use mlua::Value;

use crate::{
    drawing::{image::DecodedImage, image_cache::ImageCache, image_fit::ImageFit},
    lua::compositor_dir::compositor_dir,
    window::{lua::Window as LuaWindow, weak_window_ref::WeakWindowRef},
};

pub const IMAGE_FITS: [(&str, ImageFit); 3] = [("stretch", ImageFit::Stretch), ("contain", ImageFit::Contain), ("cover", ImageFit::Cover)];

pub fn image_path(value: &Value) -> mlua::Result<String> {
    match value {
        Value::String(path) => Ok(path.to_str()?.to_owned()),
        Value::Nil => Err(mlua::Error::external("an image drawable needs a path to a PNG or SVG file")),
        other => Err(mlua::Error::external(format!("path takes a string, got a {}", other.type_name()))),
    }
}

pub fn pictured_window(value: &Value) -> mlua::Result<Option<WeakWindowRef>> {
    match value {
        Value::Nil => Ok(None),
        Value::UserData(data) if data.is::<LuaWindow>() => Ok(Some(data.borrow::<LuaWindow>()?.0.clone())),
        other => Err(mlua::Error::external(format!("window takes a Window or nil, got a {}", other.type_name()))),
    }
}

pub fn load_image(path: &str, images: &mut ImageCache) -> mlua::Result<Rc<DecodedImage>> {
    let path = PathBuf::from(path);
    let full_path = if path.is_absolute() { path } else { compositor_dir().map_err(mlua::Error::external)?.join(path) };
    images.load(&full_path).map_err(mlua::Error::external)
}
