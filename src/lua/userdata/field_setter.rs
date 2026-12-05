use mlua::{AnyUserData, FromLua, Lua, UserData, UserDataFields};

pub fn add_field_setter<T, F, A>(fields: &mut F, name: &'static str, setter: impl Fn(&Lua, &T, A) -> mlua::Result<()> + 'static)
where
    T: UserData + 'static,
    F: UserDataFields<T>,
    A: FromLua,
{
    fields.add_field_function_set(name, move |lua, data: AnyUserData, value: A| {
        let this = data.borrow::<T>()?;
        setter(lua, &this, value)
    });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use mlua::{Function, Lua, UserData, UserDataFields};

    use super::*;

    struct Counter(Cell<i64>);

    impl UserData for Counter {
        fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
            fields.add_field_method_get("value", |_, this| Ok(this.0.get()));
            add_field_setter(fields, "value", |lua, this: &Counter, value: i64| {
                this.0.set(value);
                lua.globals().get::<Function>("changed")?.call::<()>(())
            });
        }
    }

    #[test]
    fn a_handler_run_by_a_setter_can_read_the_same_object() {
        let lua = Lua::new();
        lua.globals().set("counter", Counter(Cell::new(0))).unwrap();
        let seen: i64 = lua.load("local seen; function changed() seen = counter.value end; counter.value = 7; return seen").eval().unwrap();
        assert_eq!(seen, 7);
    }
}
