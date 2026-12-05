pub fn single_boolean_option(options: Option<mlua::Table>, owner: &str, option: &str) -> mlua::Result<bool> {
    let Some(options) = options else { return Ok(false) };
    for pair in options.pairs::<mlua::Value, mlua::Value>() {
        let (key, _) = pair?;
        if !matches!(&key, mlua::Value::String(name) if name.to_str().is_ok_and(|name| name == option)) {
            return Err(mlua::Error::external(format!("{owner} options take only {option}, got {}", key.to_string()?)));
        }
    }
    match options.get::<mlua::Value>(option)? {
        mlua::Value::Nil => Ok(false),
        mlua::Value::Boolean(value) => Ok(value),
        other => Err(mlua::Error::external(format!("{option} takes a boolean, got a {}", other.type_name()))),
    }
}
