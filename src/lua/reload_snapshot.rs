use mlua::{AnyUserData, IntoLua, Lua, Table, Value};
use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::{
    core::drawing::store::SharedDrawable,
    lua::{
        api::{
            drawables::AnyDrawable,
            geometry::{LuaPoint, LuaRect, LuaSize},
            wm::DATA_REGISTRY_KEY,
        },
        object_data::{DataOwner, ObjectTables},
    },
};

const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone)]
pub enum SnapshotValue {
    Boolean(bool),
    Integer(i64),
    Number(f64),
    String(Vec<u8>),
    Point(Point<f64, Logical>),
    Size(Size<f64, Logical>),
    Rect(Rectangle<f64, Logical>),
    Object(DataOwner),
    Drawable(SharedDrawable),
    Table(SnapshotEntries),
}

pub type SnapshotEntries = Vec<(SnapshotValue, SnapshotValue)>;

#[derive(Debug, Default)]
pub struct ReloadSnapshot {
    global: SnapshotEntries,
    objects: Vec<(DataOwner, SnapshotEntries)>,
}

impl ReloadSnapshot {
    pub fn take(lua: &Lua, outlives_reload: &dyn Fn(&DataOwner) -> bool) -> mlua::Result<Self> {
        let reader = Reader { outlives_reload };
        let global = match lua.named_registry_value::<Table>(DATA_REGISTRY_KEY) {
            Ok(table) => reader.entries(&table, "wm.data", 0)?,
            Err(_) => Vec::new(),
        };
        let owned = ObjectTables::of(lua).map_or_else(|_| Ok(Vec::new()), |tables| tables.all(lua))?;
        let objects = owned
            .into_iter()
            .filter(|(owner, _)| outlives_reload(owner))
            .map(|(owner, table)| {
                let entries = reader.entries(&table, &format!("{}.data", owner.kind()), 0)?;
                Ok((owner, entries))
            })
            .collect::<mlua::Result<_>>()?;
        Ok(Self { global, objects })
    }

    pub fn drawables(&self) -> Vec<SharedDrawable> {
        let mut found = Vec::new();
        for entries in std::iter::once(&self.global).chain(self.objects.iter().map(|(_, entries)| entries)) {
            add_drawables_in(entries, &mut found);
        }
        found
    }

    pub fn restore_into(self, lua: &Lua) -> mlua::Result<()> {
        lua.set_named_registry_value(DATA_REGISTRY_KEY, table_from(self.global, lua)?)?;
        let tables = ObjectTables::of(lua)?;
        for (owner, entries) in self.objects {
            tables.insert(lua, owner, &table_from(entries, lua)?)?;
        }
        Ok(())
    }
}

fn add_drawables_in(entries: &SnapshotEntries, found: &mut Vec<SharedDrawable>) {
    for (_, value) in entries {
        match value {
            SnapshotValue::Drawable(drawable) => found.push(drawable.clone()),
            SnapshotValue::Table(entries) => add_drawables_in(entries, found),
            _ => {}
        }
    }
}

struct Reader<'a> {
    outlives_reload: &'a dyn Fn(&DataOwner) -> bool,
}

impl Reader<'_> {
    fn value(&self, value: &Value, path: &str, depth: usize) -> mlua::Result<Option<SnapshotValue>> {
        Ok(Some(match value {
            Value::Nil => return Ok(None),
            Value::Boolean(value) => SnapshotValue::Boolean(*value),
            Value::Integer(value) => SnapshotValue::Integer(*value),
            Value::Number(value) => SnapshotValue::Number(*value),
            Value::String(value) => SnapshotValue::String(value.as_bytes().to_vec()),
            Value::UserData(data) => match DataOwner::behind(data) {
                Some(owner) => return Ok((self.outlives_reload)(&owner).then_some(SnapshotValue::Object(owner))),
                None => match AnyDrawable::from_userdata(data) {
                    Some(drawable) => SnapshotValue::Drawable(drawable.0),
                    None => geometry_of(data).ok_or_else(|| unsupported(path, &userdata_name(data)))?,
                },
            },
            Value::Table(table) if depth < MAX_DEPTH => SnapshotValue::Table(self.entries(table, path, depth)?),
            Value::Table(_) => {
                return Err(unsupported(path, "a table nested more than 32 levels deep"));
            }
            other => return Err(unsupported(path, other.type_name())),
        }))
    }

    fn entries(&self, table: &Table, path: &str, depth: usize) -> mlua::Result<SnapshotEntries> {
        let mut entries = Vec::new();
        for pair in table.pairs::<Value, Value>() {
            let (key, value) = pair?;
            reject_handle_key(&key, path)?;
            let child_path = format!("{path}.{}", describe_key(&key));
            let Some(key) = self.value(&key, &child_path, depth + 1)? else {
                continue;
            };
            if let Some(value) = self.value(&value, &child_path, depth + 1)? {
                entries.push((key, value));
            }
        }
        Ok(entries)
    }
}

impl SnapshotValue {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        Ok(match self {
            Self::Boolean(value) => Value::Boolean(value),
            Self::Integer(value) => Value::Integer(value),
            Self::Number(value) => Value::Number(value),
            Self::String(bytes) => Value::String(lua.create_string(&bytes)?),
            Self::Point(point) => LuaPoint(point).into_lua(lua)?,
            Self::Size(size) => LuaSize(size).into_lua(lua)?,
            Self::Rect(rect) => LuaRect(rect).into_lua(lua)?,
            Self::Object(owner) => owner.new_handle(lua)?,
            Self::Drawable(drawable) => AnyDrawable(drawable).into_lua(lua)?,
            Self::Table(entries) => Value::Table(table_from(entries, lua)?),
        })
    }
}

fn table_from(entries: SnapshotEntries, lua: &Lua) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for (key, value) in entries {
        table.set(key.into_lua(lua)?, value.into_lua(lua)?)?;
    }
    Ok(table)
}

fn geometry_of(data: &AnyUserData) -> Option<SnapshotValue> {
    if let Ok(point) = data.borrow::<LuaPoint>() {
        return Some(SnapshotValue::Point(point.0));
    }
    if let Ok(size) = data.borrow::<LuaSize>() {
        return Some(SnapshotValue::Size(size.0));
    }
    data.borrow::<LuaRect>().ok().map(|rect| SnapshotValue::Rect(rect.0))
}

fn reject_handle_key(key: &Value, path: &str) -> mlua::Result<()> {
    let Value::UserData(data) = key else { return Ok(()) };
    if let Some(owner) = DataOwner::behind(data) {
        let kind = owner.kind();
        return Err(mlua::Error::external(format!("{path} has a {kind} as a key; keep it as a value, or use {kind}.data")));
    }
    if AnyDrawable::from_userdata(data).is_some() {
        return Err(mlua::Error::external(format!("{path} has a drawable as a key; keep it as a value")));
    }
    Ok(())
}

fn describe_key(key: &Value) -> String {
    match key {
        Value::String(text) => text.to_string_lossy(),
        Value::Integer(number) => number.to_string(),
        other => other.type_name().to_owned(),
    }
}

fn userdata_name(data: &AnyUserData) -> String {
    let name = data.type_name().ok().flatten().unwrap_or_else(|| "userdata".to_owned());
    format!("a {}", name.rsplit("::").next().unwrap_or(&name))
}

fn unsupported(path: &str, found: &str) -> mlua::Error {
    mlua::Error::external(format!(
        "{path} is {found}; data keeps booleans, numbers, strings, Points, Sizes, Rects, drawables, objects that have .data and tables of those"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(table: &Table) -> mlua::Result<SnapshotEntries> {
        Reader { outlives_reload: &|_| true }.entries(table, "wm.data", 0)
    }

    fn roundtrip(lua: &Lua, code: &str) -> Table {
        let table: Table = lua.load(code).eval().unwrap();
        let entries = snapshot(&table).unwrap();
        table_from(entries, lua).unwrap()
    }

    #[test]
    fn nested_tables_survive_into_another_state() {
        let source = Lua::new();
        let table: Table = source.load(r#"return { current = "2", order = { "1", "2" }, windows = { [7] = true }, ratio = 0.5 }"#).eval().unwrap();
        let entries = snapshot(&table).unwrap();

        let target = Lua::new();
        let copy = table_from(entries, &target).unwrap();
        target.globals().set("copy", copy).unwrap();
        let ok: bool = target.load(r#"return copy.current == "2" and copy.order[2] == "2" and copy.windows[7] == true and copy.ratio == 0.5"#).eval().unwrap();
        assert!(ok);
    }

    #[test]
    fn strings_keep_bytes_that_are_not_utf8() {
        let lua = Lua::new();
        let copy = roundtrip(&lua, r#"return { raw = "\xff\x00\xfe" }"#);
        let raw: mlua::String = copy.get("raw").unwrap();
        assert_eq!(&*raw.as_bytes(), [0xff, 0x00, 0xfe]);
    }

    #[test]
    fn functions_are_rejected_with_their_path() {
        let lua = Lua::new();
        let table: Table = lua.load("return { tiling = { hook = print } }").eval().unwrap();
        let message = snapshot(&table).unwrap_err().to_string();
        assert!(message.contains("wm.data.tiling.hook"), "{message}");
        assert!(message.contains("function"), "{message}");
    }

    #[test]
    fn points_sizes_and_rects_survive_into_another_state() {
        let source = crate::lua::tests::lua_with_points_and_rects();
        source.globals().set("whole", LuaPoint::of(Point::<i32, Logical>::new(3, 4))).unwrap();
        source.globals().set("committed", LuaSize::of(Size::<i32, Logical>::new(640, 480))).unwrap();
        let table: Table =
            source.load("return { at = Point(1.5, -2), whole = whole, committed = committed, floating = { Rect(10, 20, 300, 200) } }").eval().unwrap();
        let entries = snapshot(&table).unwrap();

        let target = crate::lua::tests::lua_with_points_and_rects();
        let copy = table_from(entries, &target).unwrap();
        target.globals().set("copy", copy).unwrap();
        let text: String =
            target.load("return tostring(copy.at) .. tostring(copy.whole) .. tostring(copy.committed) .. tostring(copy.floating[1])").eval().unwrap();
        assert_eq!(text, "Point { x: 1.5, y: -2 }Point { x: 3, y: 4 }Size { width: 640, height: 480 }Rect { x: 10, y: 20, width: 300, height: 200 }");
        let moved: i32 = target.load("return (copy.floating[1] + Point(5, 0)).x").eval().unwrap();
        assert_eq!(moved, 15);
    }

    #[test]
    fn other_userdata_is_rejected_by_name() {
        let lua = Lua::new();
        lua.globals().set("thing", Unstorable).unwrap();
        let table: Table = lua.load("return { label = thing }").eval().unwrap();
        let message = snapshot(&table).unwrap_err().to_string();
        assert!(message.contains("wm.data.label is a Unstorable"), "{message}");
    }

    struct Unstorable;
    impl mlua::UserData for Unstorable {}

    #[test]
    fn cycles_are_rejected_instead_of_looping() {
        let lua = Lua::new();
        let table: Table = lua.load("local t = {} t.self = t return t").eval().unwrap();
        assert!(snapshot(&table).is_err());
    }
}
