use mlua::{FromLua, IntoLua, Lua, MetaMethod, MultiValue, UserData, Value};

use crate::{
    geometry::lua_number,
    lua::{
        typedefs::typed_registration::{GlobalClass, TypedFields, TypedMethods},
        userdata::{metamethods::add_display_as_text, unknown_fields::add_unknown_field_errors},
    },
};

const INSETS_CONSTRUCTORS: &[&str] = &[
    "(all: number): Insets",
    "(vertical: number, horizontal: number): Insets",
    "(top: number, right: number, bottom: number, left: number): Insets",
    "(sides: Insets|{ top: number?, right: number?, bottom: number?, left: number? }): Insets # missing sides are 0",
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LuaInsets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

pub const SIDE_NAMES: [&str; 4] = ["top", "right", "bottom", "left"];

fn finite(number: f64) -> mlua::Result<f64> {
    if number.is_finite() { Ok(number) } else { Err(mlua::Error::external(format!("an inset must be a finite number, got {number}"))) }
}

const fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(number) => Some(*number as f64),
        Value::Number(number) => Some(*number),
        _ => None,
    }
}

impl LuaInsets {
    pub const fn from_sides([top, right, bottom, left]: [f64; 4]) -> Self {
        Self { top, right, bottom, left }
    }

    pub const fn sides(self) -> [f64; 4] {
        [self.top, self.right, self.bottom, self.left]
    }

    fn map(self, other: Self, combine: impl Fn(f64, f64) -> f64) -> Self {
        let (a, b) = (self.sides(), other.sides());
        Self::from_sides([0, 1, 2, 3].map(|index| combine(a[index], b[index])))
    }

    fn of_table(table: &mlua::Table) -> mlua::Result<Self> {
        for pair in table.pairs::<Value, Value>() {
            let (key, _) = pair?;
            let known = matches!(&key, Value::String(name) if SIDE_NAMES.contains(&&*name.to_str()?));
            if !known {
                return Err(mlua::Error::external(format!("Insets has top, right, bottom and left, not {}", key.to_string()?)));
            }
        }
        let side = |name: &str| -> mlua::Result<f64> { finite(table.get::<Option<f64>>(name)?.unwrap_or_default()) };
        Ok(Self::from_sides([side("top")?, side("right")?, side("bottom")?, side("left")?]))
    }

    pub fn from_args(args: &[Value], what: &str) -> mlua::Result<Self> {
        if let [single] = args {
            match single {
                Value::Table(table) => return Self::of_table(table),
                Value::UserData(data) if data.is::<Self>() => return Ok(*data.borrow::<Self>()?),
                _ => {}
            }
        }
        let numbers: Option<Vec<f64>> = args.iter().map(number_of).collect();
        match numbers.as_deref() {
            Some(&[all]) => Ok(Self::from_sides([finite(all)?; 4])),
            Some(&[vertical, horizontal]) => Ok(Self::from_sides([finite(vertical)?, finite(horizontal)?, vertical, horizontal])),
            Some(&[top, right, bottom, left]) => Ok(Self::from_sides([finite(top)?, finite(right)?, finite(bottom)?, finite(left)?])),
            _ => Err(mlua::Error::external(format!(
                "{what} takes 1 number for every side, 2 (vertical, horizontal), 4 (top, right, bottom, left), or an Insets or a table of sides"
            ))),
        }
    }
}

impl FromLua for LuaInsets {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        Self::from_args(&[value], "Insets")
    }
}

impl std::fmt::Display for LuaInsets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Insets {{ top: {}, right: {}, bottom: {}, left: {} }}", self.top, self.right, self.bottom, self.left)
    }
}

impl UserData for LuaInsets {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("top: number", |_, this| Ok(lua_number(this.top)));
        fields.add_typed_field("right: number", |_, this| Ok(lua_number(this.right)));
        fields.add_typed_field("bottom: number", |_, this| Ok(lua_number(this.bottom)));
        fields.add_typed_field("left: number", |_, this| Ok(lua_number(this.left)));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Insets");
        add_display_as_text(methods);
        methods.add_typed_operator(MetaMethod::Add, "add(other: Insets): Insets", |_, (a, b): (Self, Self)| Ok(a.map(b, |a, b| a + b)));
        methods.add_typed_operator(MetaMethod::Sub, "sub(other: Insets): Insets", |_, (a, b): (Self, Self)| Ok(a.map(b, |a, b| a - b)));
        methods.add_typed_operator(MetaMethod::Mul, "mul(factor: number): Insets", |lua, (a, b): (Value, Value)| {
            let (insets, factor) = match (number_of(&a), number_of(&b)) {
                (Some(factor), _) => (Self::from_lua(b, lua)?, factor),
                (_, Some(factor)) => (Self::from_lua(a, lua)?, factor),
                _ => return Err(mlua::Error::external("Insets can only be multiplied by a number")),
            };
            Self::from_sides(insets.sides().map(|side| side * factor)).into_lua(lua)
        });
        methods.add_meta_function(MetaMethod::Eq, |_, (a, b): (Self, Self)| Ok(a == b));
    }
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    let class = GlobalClass::new(lua, "Insets")?;
    class.set_constructor(
        INSETS_CONSTRUCTORS,
        lua.create_function(|_, args: MultiValue| LuaInsets::from_args(&args.into_iter().collect::<Vec<_>>(), "Insets"))?,
    )?;
    class.install()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(lua: &Lua, code: &str) -> mlua::Result<String> {
        lua.load(code).eval()
    }

    #[test]
    fn insets_are_built_like_css_shorthands() {
        let lua = Lua::new();
        register(&lua).unwrap();
        let shown = |code: &str| eval(&lua, &format!("return tostring({code})")).unwrap();
        assert_eq!(shown("Insets(4)"), "Insets { top: 4, right: 4, bottom: 4, left: 4 }");
        assert_eq!(shown("Insets(1, 2)"), "Insets { top: 1, right: 2, bottom: 1, left: 2 }");
        assert_eq!(shown("Insets(1, 2, 3, 4)"), "Insets { top: 1, right: 2, bottom: 3, left: 4 }");
        assert_eq!(shown("Insets{ top = 8 }"), "Insets { top: 8, right: 0, bottom: 0, left: 0 }");
        assert!(eval(&lua, "return Insets(1, 2, 3)").unwrap_err().to_string().contains("takes 1 number"));
        assert!(eval(&lua, "return Insets{ up = 1 }").unwrap_err().to_string().contains("not up"));
    }

    #[test]
    fn insets_add_subtract_scale_and_compare() {
        let lua = Lua::new();
        register(&lua).unwrap();
        let result: bool = lua.load("return (Insets(1) + Insets(1, 2)) * 2 == Insets(4, 6) and Insets(3) - Insets(1) == Insets(2)").eval().unwrap();
        assert!(result);
    }
}
