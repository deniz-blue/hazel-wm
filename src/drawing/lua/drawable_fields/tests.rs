use super::{placement::layer_from_value, *};
use crate::drawing::{
    drawable::{DrawableImage, DrawableRect},
    drawable_text::DrawableText,
    placement::MAXIMUM_OFFSET,
    window_picture::DrawableWindow,
};

fn rectangle(lua: &Lua, source: &str) -> mlua::Result<Drawable> {
    let table: Table = lua.load(source).eval()?;
    drawable_from_table(Drawable::Rect(DrawableRect::default()), &table, 0.0, &mut ImageCache::default())
}

#[test]
fn a_named_field_lists_its_names_when_given_another() {
    let lua = Lua::new();
    let text = |text: &str| Value::String(lua.create_string(text).unwrap());
    let error = named_field_value(&FLOWS, "flow", &text("diagonal")).unwrap_err().to_string();
    assert_eq!(error, "flow must be \"row\" or \"column\", got \"diagonal\"");
    let error = named_field_value(&FLOWS, "flow", &Value::Integer(3)).unwrap_err().to_string();
    assert_eq!(error, "flow takes \"row\" or \"column\", got a integer");
    let error = layer_from_value(&text("under")).unwrap_err().to_string();
    assert_eq!(error, "layer must be \"background\", \"bottom\", \"top\" or \"overlay\", got \"under\"");
    let error = layer_from_value(&Value::Integer(3)).unwrap_err().to_string();
    assert_eq!(error, "layer takes a string or nil, got a integer");
    assert_eq!(layer_from_value(&Value::Nil).unwrap(), None);
}

#[test]
fn a_table_sets_each_field_it_names() {
    let lua = Lua::new();
    let drawable = rectangle(&lua, "{ left = -2.4, right = -2, top = 0, height = 24, radius = 6, color = '#88c0d0', z = 1 }").unwrap();
    let offsets = drawable.placement().horizontal.offsets_at(0.0);
    assert_eq!((offsets.start, offsets.end, offsets.length), (Some(-2.4), Some(-2.0), None));
    assert_eq!(drawable.placement().z, 1);
    let Drawable::Rect(rect) = &drawable else { unreachable!() };
    assert_eq!(rect.style_at(0.0).radius, 6);
    assert!(rect.color.is_some());
}

#[test]
fn a_rect_refuses_text_fields_and_names_its_own() {
    let lua = Lua::new();
    let error = rectangle(&lua, "{ text = 'hi' }").unwrap_err().to_string();
    assert!(error.contains("DrawableRect has no field \"text\"") && error.contains("border_color"), "{error}");
    let error = rectangle(&lua, "{ kind = 'rect' }").unwrap_err().to_string();
    assert!(error.contains("kind comes from DrawableRect"), "{error}");
}

fn anchors(drawable: &Drawable) -> [Option<f64>; 6] {
    let (across, down) = (drawable.placement().horizontal.offsets_at(0.0), drawable.placement().vertical.offsets_at(0.0));
    [across.start, down.start, across.end, down.end, across.length, down.length]
}

#[test]
fn shorthands_spread_into_the_edges_they_name() {
    let lua = Lua::new();
    let spread = |source: &str| anchors(&rectangle(&lua, source).unwrap());
    assert_eq!(spread("{ size = { width = 3, height = 4 }, position = { x = 1, y = 2 } }"), [Some(1.0), Some(2.0), None, None, Some(3.0), Some(4.0)]);
    assert_eq!(spread("{ rect = { x = 1, y = 2, width = 3, height = 4 } }"), [Some(1.0), Some(2.0), None, None, Some(3.0), Some(4.0)]);
    assert_eq!(spread("{ inset = { top = 1, right = 2, bottom = 3, left = 4 } }"), [Some(4.0), Some(1.0), Some(2.0), Some(3.0), None, None]);
    assert_eq!(spread("{ size = { width = 3, height = 4 }, right = 5, bottom = 6 }"), [None, None, Some(5.0), Some(6.0), Some(3.0), Some(4.0)]);
}

#[test]
fn a_shorthand_cannot_share_an_edge_or_add_a_third_to_an_axis() {
    let lua = Lua::new();
    let error = |source: &str| rectangle(&lua, source).unwrap_err().to_string();
    assert!(error("{ size = { width = 3, height = 4 }, width = 5 }").contains("size sets width, so width cannot be given too"));
    assert!(error("{ size = { width = 3, height = 4 }, rect = { x = 0, y = 0, width = 1, height = 1 } }").contains("size and rect both set width"));
    assert!(error("{ rect = { x = 0, y = 0, width = 1, height = 1 }, right = 0 }").contains("cannot all be set"));
}

#[test]
fn a_text_has_a_height_like_every_kind() {
    let lua = Lua::new();
    let table: Table = lua.load("{ top = 0, bottom = 0, height = nil }").eval().unwrap();
    drawable_from_table(Drawable::Text(DrawableText::default()), &table, 0.0, &mut ImageCache::default()).unwrap();
    let table: Table = lua.load("{ height = 3 }").eval().unwrap();
    let text = drawable_from_table(Drawable::Text(DrawableText::default()), &table, 0.0, &mut ImageCache::default()).unwrap();
    assert_eq!(anchors(&text)[5], Some(3.0));
}

#[test]
fn values_outside_the_limits_are_refused() {
    let lua = Lua::new();
    assert!(rectangle(&lua, "{ width = -1 }").is_err());
    assert!(rectangle(&lua, &format!("{{ width = {} }}", MAXIMUM_SIZE + 1)).is_err());
    assert!(rectangle(&lua, &format!("{{ left = {} }}", MAXIMUM_OFFSET + 1)).is_err());
    assert!(rectangle(&lua, "{ left = 0, right = 0, width = 3 }").unwrap_err().to_string().contains("cannot all be set"));
    assert!(rectangle(&lua, "{ color = 'red' }").is_err());
}

#[test]
fn nil_or_false_clears_an_anchor_and_the_color() {
    let lua = Lua::new();
    let mut drawable = rectangle(&lua, "{ left = 3, width = 5, color = '#ffffff' }").unwrap();
    set_field(&mut drawable, "width", &Value::Nil, 0.0, &mut ImageCache::default()).unwrap();
    set_field(&mut drawable, "color", &Value::Boolean(false), 0.0, &mut ImageCache::default()).unwrap();
    assert!(drawable.placement().horizontal.length.is_none());
    let Drawable::Rect(rect) = &drawable else { unreachable!() };
    assert!(rect.color.is_none());
}

#[test]
fn an_image_loads_its_path_and_reads_back_its_fit() {
    use crate::drawing::{image::empty_test_dir, png_image::write_test_png};
    let lua = Lua::new();
    let path = empty_test_dir("fields").join("dot.png");
    write_test_png(&path, 2, 3, png::ColorType::Rgb, &[0; 18]);
    let mut images = ImageCache::default();
    let path_text = path.to_string_lossy().into_owned();
    let image = load_image(&path_text, &mut images).unwrap();
    let table: Table = lua.load(format!("{{ path = {path_text:?}, fit = 'cover', left = 4 }}")).eval().unwrap();
    let drawable = drawable_from_table(Drawable::Image(DrawableImage::new(path_text.clone(), image)), &table, 0.0, &mut images).unwrap();
    assert_eq!(get_field(&lua, &drawable, "fit").unwrap().to_string().unwrap(), "cover");
    assert_eq!(get_field(&lua, &drawable, "path").unwrap().to_string().unwrap(), path_text);
    let Drawable::Image(image) = &drawable else { unreachable!() };
    assert_eq!((image.image.width, image.image.height), (2, 3));
}

#[test]
fn an_svg_image_takes_a_current_color_and_defaults_to_opaque_black() {
    use crate::drawing::{image::empty_test_dir, png_image::write_test_png};
    let lua = Lua::new();
    let dir = empty_test_dir("fields-svg");
    let svg = dir.join("shape.svg");
    std::fs::write(&svg, r#"<svg xmlns="http://www.w3.org/2000/svg" width="6" height="4"><rect width="6" height="4" fill="currentColor"/></svg>"#).unwrap();
    let mut images = ImageCache::default();
    let image = load_image(&svg.to_string_lossy(), &mut images).unwrap();
    let mut drawable = Drawable::Image(DrawableImage::new(svg.to_string_lossy().into_owned(), image));
    let Drawable::Image(shown) = &drawable else { unreachable!() };
    assert_eq!((shown.image.width, shown.image.height, shown.current_color.value_at(0.0)), (6, 4, [0.0, 0.0, 0.0, 1.0]));
    let color = Value::String(lua.create_string("#ff8000").unwrap());
    set_field(&mut drawable, "current_color", &color, 0.0, &mut images).unwrap();
    let Drawable::Image(shown) = &drawable else { unreachable!() };
    assert_eq!(shown.current_color.value_at(0.0), [1.0, 128.0 / 255.0, 0.0, 1.0]);
    assert!(get_field(&lua, &drawable, "current_color").is_ok());
    let png = dir.join("dot.png");
    write_test_png(&png, 1, 1, png::ColorType::Rgb, &[0; 3]);
    let path = Value::String(lua.create_string(png.to_string_lossy().as_ref()).unwrap());
    set_field(&mut drawable, "path", &path, 0.0, &mut images).unwrap();
    let Drawable::Image(shown) = &drawable else { unreachable!() };
    assert_eq!(shown.current_color.value_at(0.0), [1.0, 128.0 / 255.0, 0.0, 1.0]);
}

#[test]
fn an_image_refuses_a_missing_file_naming_it_and_an_unknown_fit() {
    let lua = Lua::new();
    let mut images = ImageCache::default();
    let error = load_image("/nonexistent/hazel/picture.png", &mut images).unwrap_err().to_string();
    assert!(error.contains("/nonexistent/hazel/picture.png"), "{error}");
    assert!(image_path(&Value::Nil).unwrap_err().to_string().contains("needs a path"));
    let path = crate::drawing::image::empty_test_dir("fit").join("dot.png");
    crate::drawing::png_image::write_test_png(&path, 1, 1, png::ColorType::Rgb, &[0; 3]);
    let image = load_image(&path.to_string_lossy(), &mut images).unwrap();
    let mut drawable = Drawable::Image(DrawableImage::new(path.to_string_lossy().into_owned(), image));
    let fit = Value::String(lua.create_string("fill").unwrap());
    assert!(set_field(&mut drawable, "fit", &fit, 0.0, &mut images).unwrap_err().to_string().contains("\"stretch\", \"contain\" or \"cover\""));
    let error = set_field(&mut drawable, "fill", &fit, 0.0, &mut images).unwrap_err().to_string();
    assert!(error.contains("DrawableImage has no field \"fill\"") && error.contains("path, fit"), "{error}");
}

#[test]
fn a_window_picture_takes_a_window_or_nil_and_names_its_fields() {
    let lua = Lua::new();
    assert!(pictured_window(&Value::Nil).unwrap().is_none());
    let error = pictured_window(&Value::Integer(3)).unwrap_err().to_string();
    assert!(error.contains("window takes a Window or nil, got a integer"), "{error}");
    let mut drawable = Drawable::Window(DrawableWindow::new(None));
    let fit = Value::String(lua.create_string("contain").unwrap());
    set_field(&mut drawable, "fit", &fit, 0.0, &mut ImageCache::default()).unwrap();
    set_field(&mut drawable, "popups", &Value::Boolean(true), 0.0, &mut ImageCache::default()).unwrap();
    assert_eq!(get_field(&lua, &drawable, "fit").unwrap().to_string().unwrap(), "contain");
    assert_eq!(get_field(&lua, &drawable, "popups").unwrap(), Value::Boolean(true));
    assert!(get_field(&lua, &drawable, "window").unwrap().is_nil());
    let error = set_field(&mut drawable, "path", &fit, 0.0, &mut ImageCache::default()).unwrap_err().to_string();
    assert!(error.contains("DrawableWindow has no field \"path\"") && error.contains("window, popups, fit"), "{error}");
}

#[test]
fn the_font_reads_back_as_a_table() {
    let lua = Lua::new();
    let table: Table = lua.load("{ font = { size = 13 }, text = 'x' }").eval().unwrap();
    let drawable = drawable_from_table(Drawable::Text(DrawableText::default()), &table, 0.0, &mut ImageCache::default()).unwrap();
    let Value::Table(font) = get_field(&lua, &drawable, "font").unwrap() else { panic!("font is not a table") };
    assert_eq!(font.get::<f32>("size").unwrap(), 13.0);
    assert_eq!(font.get::<String>("family").unwrap(), "sans-serif");
}
