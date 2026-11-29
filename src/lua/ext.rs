use mlua::Error;

pub type BoxError = Box<dyn std::error::Error + 'static>;
pub type BoxResult<T> = std::result::Result<T, BoxError>;

pub trait LuaErrorExt<T> {
    fn into_box(self) -> BoxResult<T>;
}

impl<T> LuaErrorExt<T> for std::result::Result<T, Error> {
    fn into_box(self) -> BoxResult<T> {
        self.map_err(|err| Box::new(err) as BoxError)
    }
}

pub fn clone_from_userdata<T: Clone + 'static>(value: mlua::Value, type_name: &str) -> mlua::Result<T> {
    match value {
        mlua::Value::UserData(userdata) => Ok(userdata.borrow::<T>()?.clone()),
        _ => Err(Error::FromLuaConversionError {
            from: "Value",
            to: type_name.to_owned(),
            message: Some(format!("Expected a {type_name} userdata")),
        }),
    }
}
