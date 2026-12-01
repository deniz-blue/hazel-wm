use crate::lua::api::metamethods::add_text_metamethods;
use mlua::{FromLua, Lua, MetaMethod, MultiValue, UserData, Value};

use crate::{
    core::drawing::pixels::Color,
    lua::{
        api::unknown_fields::add_unknown_field_errors,
        typedefs::typed_registration::{GlobalClass, TypedFields, TypedMethods},
    },
};

pub const COLOR_CONSTRUCTORS: &[&str] = &[
    "(hex: string): Color # \"#rrggbb\" or \"#rrggbbaa\"",
    "(r: number, g: number, b: number, a: number?): Color # channels from 0 to 1; a defaults to 1",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LuaColor(pub [f64; 4]);

fn channel(value: f64, name: &str) -> mlua::Result<f64> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(mlua::Error::external(format!("{name} must be between 0 and 1, got {value}")))
    }
}

impl LuaColor {
    pub fn parse_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if !digits.is_ascii() || !matches!(digits.len(), 6 | 8) {
            return None;
        }
        let channel = |index: usize| {
            let byte = u8::from_str_radix(digits.get(index * 2..index * 2 + 2)?, 16).ok()?;
            Some(f64::from(byte) / 255.0)
        };
        let alpha = if digits.len() == 8 { channel(3)? } else { 1.0 };
        Some(Self([channel(0)?, channel(1)?, channel(2)?, alpha]))
    }

    pub fn from_hex(text: &str) -> mlua::Result<Self> {
        Self::parse_hex(text).ok_or_else(|| mlua::Error::external(format!("a colour must look like \"#rrggbb\" or \"#rrggbbaa\", got {text:?}")))
    }

    pub fn pixel(self) -> Color {
        self.0.map(|channel| channel as f32)
    }

    pub fn from_channels(red: f64, green: f64, blue: f64, alpha: Option<f64>) -> mlua::Result<Self> {
        Ok(Self([channel(red, "r")?, channel(green, "g")?, channel(blue, "b")?, channel(alpha.unwrap_or(1.0), "a")?]))
    }

    pub fn from_hsv(hue: f64, saturation: f64, value: f64, alpha: Option<f64>) -> mlua::Result<Self> {
        if !hue.is_finite() {
            return Err(mlua::Error::external(format!("h must be a finite number of degrees, got {hue}")));
        }
        let (saturation, value) = (channel(saturation, "s")?, channel(value, "v")?);
        let sector = hue.rem_euclid(360.0) / 60.0;
        let chroma = value * saturation;
        let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
        let (red, green, blue) = match sector as u8 {
            0 => (chroma, second, 0.0),
            1 => (second, chroma, 0.0),
            2 => (0.0, chroma, second),
            3 => (0.0, second, chroma),
            4 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        let lightest = value - chroma;
        Self::from_channels(red + lightest, green + lightest, blue + lightest, alpha)
    }

    pub fn hsv(self) -> (f64, f64, f64) {
        let [red, green, blue, _] = self.0;
        let (brightest, value) = [red, green, blue].into_iter().enumerate().fold((0, f64::MIN), |best, (index, channel)| if channel > best.1 { (index, channel) } else { best });
        let chroma = value - red.min(green).min(blue);
        let hue = if chroma == 0.0 {
            0.0
        } else {
            match brightest {
                0 => 60.0 * ((green - blue) / chroma).rem_euclid(6.0),
                1 => 60.0 * ((blue - red) / chroma + 2.0),
                _ => 60.0 * ((red - green) / chroma + 4.0),
            }
        };
        let saturation = if value == 0.0 { 0.0 } else { chroma / value };
        (hue, saturation, value)
    }

    pub fn hex(self) -> String {
        let [red, green, blue, alpha] = self.0.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
        format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
    }

    pub fn of_value(value: &Value) -> Option<mlua::Result<Self>> {
        match value {
            Value::String(text) => Some(text.to_str().and_then(|text| Self::from_hex(&text))),
            Value::UserData(data) => data.borrow::<Self>().ok().map(|color| Ok(*color)),
            _ => None,
        }
    }
}

impl FromLua for LuaColor {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        Self::of_value(&value).unwrap_or_else(|| {
            Err(mlua::Error::external(format!("expected a Color or a \"#rrggbb\" string, got a {}", value.type_name())))
        })
    }
}

impl UserData for LuaColor {
    fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
        fields.add_typed_field("r: number # red, 0 to 1", |_, this| Ok(this.0[0]));
        fields.add_typed_field("g: number # green, 0 to 1", |_, this| Ok(this.0[1]));
        fields.add_typed_field("b: number # blue, 0 to 1", |_, this| Ok(this.0[2]));
        fields.add_typed_field("a: number # alpha, 0 to 1", |_, this| Ok(this.0[3]));
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
        add_unknown_field_errors(methods, "Color");
        methods.add_typed_method("hsv(): number, number, number # hue in degrees from 0 to 360, then saturation and value from 0 to 1", |_, this, ()| Ok(this.hsv()));
        methods.add_meta_function(MetaMethod::Eq, |_, (a, b): (LuaColor, LuaColor)| Ok(a == b));
        add_text_metamethods(methods, |_, this| Ok(this.hex()));
    }
}

fn construct(_: &Lua, args: MultiValue) -> mlua::Result<LuaColor> {
    let args: Vec<Value> = args.into_iter().collect();
    let number = |index: usize, name: &str| -> mlua::Result<Option<f64>> {
        match args.get(index) {
            None | Some(Value::Nil) => Ok(None),
            Some(Value::Integer(number)) => Ok(Some(*number as f64)),
            Some(Value::Number(number)) => Ok(Some(*number)),
            Some(other) => Err(mlua::Error::external(format!("Color's {name} takes a number, got a {}", other.type_name()))),
        }
    };
    match args.first() {
        Some(first @ (Value::String(_) | Value::UserData(_))) if args.len() == 1 => LuaColor::of_value(first).unwrap_or_else(|| {
            Err(mlua::Error::external(format!("Color takes a \"#rrggbb\" string or another Color, got a {}", first.type_name())))
        }),
        Some(Value::Integer(_) | Value::Number(_)) => {
            let missing = |name: &str| mlua::Error::external(format!("Color(r, g, b, a?) needs {name}"));
            LuaColor::from_channels(
                number(0, "r")?.ok_or_else(|| missing("r"))?,
                number(1, "g")?.ok_or_else(|| missing("g"))?,
                number(2, "b")?.ok_or_else(|| missing("b"))?,
                number(3, "a")?,
            )
        }
        _ => Err(mlua::Error::external("Color takes a \"#rrggbb\" or \"#rrggbbaa\" string, or r, g, b and an optional a from 0 to 1")),
    }
}

pub fn register(lua: &Lua) -> mlua::Result<()> {
    let class = GlobalClass::new(lua, "Color")?;
    class.set_constructor(COLOR_CONSTRUCTORS, lua.create_function(construct)?)?;
    class.add_function(
        "hsv(h: number, s: number, v: number, a: number?): Color # hue in degrees from 0 to 360; saturation, value and alpha from 0 to 1",
        |_, (hue, saturation, value, alpha): (f64, f64, f64, Option<f64>)| LuaColor::from_hsv(hue, saturation, value, alpha),
    )?;
    class.install()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips_through_the_primary_and_secondary_hues() {
        for (hue, rgb) in [(0.0, [1.0, 0.0, 0.0]), (60.0, [1.0, 1.0, 0.0]), (120.0, [0.0, 1.0, 0.0]), (240.0, [0.0, 0.0, 1.0]), (300.0, [1.0, 0.0, 1.0])] {
            let color = LuaColor::from_hsv(hue, 1.0, 1.0, None).unwrap();
            assert_eq!(color.0[..3], rgb, "hue {hue}");
            let (back, saturation, value) = color.hsv();
            assert!((back - hue).abs() < 1e-9, "hue {hue} came back as {back}");
            assert_eq!((saturation, value), (1.0, 1.0));
        }
        assert_eq!(LuaColor::from_hsv(-120.0, 1.0, 1.0, None).unwrap(), LuaColor::from_hsv(240.0, 1.0, 1.0, None).unwrap());
    }

    #[test]
    fn hex_colours_with_and_without_alpha() {
        assert_eq!(LuaColor::parse_hex("#ff0000"), Some(LuaColor([1.0, 0.0, 0.0, 1.0])));
        assert_eq!(LuaColor::parse_hex("#00ff0080"), Some(LuaColor([0.0, 1.0, 0.0, 128.0 / 255.0])));
        for text in ["ff0000", "#fff", "#gg0000", "#ff00000", "#é00000", ""] {
            assert_eq!(LuaColor::parse_hex(text), None, "{text}");
        }
    }

    #[test]
    fn a_colour_is_built_from_hex_or_channels_and_prints_as_hex() {
        let lua = Lua::new();
        register(&lua).unwrap();
        let (text, equal, alpha): (String, bool, f64) = lua
            .load(r##"local c = Color("#ff8000") return tostring(c), c == Color(1, 128 / 255, 0), Color(0, 0, 0, 0.5).a"##)
            .eval()
            .unwrap();
        assert_eq!((text.as_str(), equal, alpha), ("#ff8000ff", true, 0.5));
        assert!(lua.load("return Color(2, 0, 0)").exec().unwrap_err().to_string().contains("r must be between 0 and 1"));
        assert!(lua.load("return Color('red')").exec().unwrap_err().to_string().contains("#rrggbb"));
    }
}
