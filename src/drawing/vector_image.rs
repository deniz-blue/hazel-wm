use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    sync::{Arc, OnceLock},
};

use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{self, fontdb},
};

const KEPT_TREES: usize = 4;

pub type Rgba8 = [u8; 4];

pub const OPAQUE_BLACK: Rgba8 = [0, 0, 0, 255];

pub struct VectorImage {
    pub width: u32,
    pub height: u32,
    data: Vec<u8>,
    trees: RefCell<Vec<(Rgba8, Rc<usvg::Tree>)>>,
}

fn system_fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut fonts = fontdb::Database::new();
            fonts.load_system_fonts();
            Arc::new(fonts)
        })
        .clone()
}

fn has_text(data: &[u8]) -> bool {
    data.windows(5).any(|window| window == b"<text")
}

fn parse(data: &[u8], current_color: Rgba8) -> Result<usvg::Tree, usvg::Error> {
    let [red, green, blue, alpha] = current_color;
    let mut options =
        usvg::Options { style_sheet: Some(format!("svg {{ color: rgba({red}, {green}, {blue}, {}) }}", f32::from(alpha) / 255.0)), ..usvg::Options::default() };
    if has_text(data) {
        options.fontdb = system_fonts();
    }
    usvg::Tree::from_data(data, &options)
}

fn whole_pixels(length: f32) -> u32 {
    length.round().max(1.0) as u32
}

impl VectorImage {
    pub fn read(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|error| format!("cannot open the image {}: {error}", path.display()))?;
        let tree = parse(&data, OPAQUE_BLACK).map_err(|error| format!("{} is not a readable SVG: {error}", path.display()))?;
        let size = tree.size();
        let (width, height) = (whole_pixels(size.width()), whole_pixels(size.height()));
        Ok(Self { width, height, data, trees: RefCell::new(vec![(OPAQUE_BLACK, Rc::new(tree))]) })
    }

    fn tree_with_current_color(&self, current_color: Rgba8) -> Option<Rc<usvg::Tree>> {
        let mut trees = self.trees.borrow_mut();
        let kept = match trees.iter().position(|(color, _)| *color == current_color) {
            Some(index) => trees.remove(index),
            None => (current_color, Rc::new(parse(&self.data, current_color).ok()?)),
        };
        if trees.len() >= KEPT_TREES {
            trees.remove(0);
        }
        let tree = kept.1.clone();
        trees.push(kept);
        Some(tree)
    }

    pub fn premultiplied_bgra(&self, width: u32, height: u32, current_color: Rgba8) -> Vec<u8> {
        let blank = || vec![0; width as usize * height as usize * 4];
        let (Some(tree), Some(mut pixmap)) = (self.tree_with_current_color(current_color), Pixmap::new(width, height)) else {
            return blank();
        };
        let size = tree.size();
        let transform = Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        let mut pixels = pixmap.take();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::image::empty_test_dir;

    const SQUARE: &str =
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2" viewBox="0 0 4 2"><rect width="4" height="2" fill="currentColor"/></svg>"#;

    fn read_svg(name: &str, source: &str) -> VectorImage {
        let path = empty_test_dir(name).join("shape.svg");
        std::fs::write(&path, source).unwrap();
        VectorImage::read(&path).unwrap()
    }

    #[test]
    fn current_color_is_black_until_told_otherwise() {
        let image = read_svg("svg-black", SQUARE);
        assert_eq!((image.width, image.height), (4, 2));
        assert_eq!(&image.premultiplied_bgra(4, 2, OPAQUE_BLACK)[..4], [0, 0, 0, 255]);
        assert_eq!(&image.premultiplied_bgra(4, 2, [255, 0, 0, 255])[..4], [0, 0, 255, 255]);
    }

    #[test]
    fn a_translucent_current_color_comes_out_premultiplied() {
        let image = read_svg("svg-translucent", SQUARE);
        let pixel = image.premultiplied_bgra(4, 2, [255, 255, 255, 128]);
        assert_eq!(&pixel[..4], [128, 128, 128, 128]);
    }

    #[test]
    fn the_rendering_size_is_free_of_the_natural_size() {
        let image = read_svg("svg-sized", SQUARE);
        let pixels = image.premultiplied_bgra(40, 10, OPAQUE_BLACK);
        assert_eq!(pixels.len(), 40 * 10 * 4);
        assert!(pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [0, 0, 0, 255]));
    }

    #[test]
    fn a_file_that_is_not_an_svg_names_the_path() {
        let path = empty_test_dir("svg-broken").join("broken.svg");
        std::fs::write(&path, "not an svg").unwrap();
        let error = VectorImage::read(&path).err().unwrap();
        assert!(error.contains(&*path.to_string_lossy()) && error.contains("not a readable SVG"), "{error}");
        let missing = path.with_file_name("missing.svg");
        assert!(VectorImage::read(&missing).err().unwrap().contains(&*missing.to_string_lossy()));
    }

    #[test]
    fn only_a_few_trees_for_different_colors_are_kept() {
        let image = read_svg("svg-trees", SQUARE);
        for shade in 0..10 {
            image.premultiplied_bgra(4, 2, [shade, 0, 0, 255]);
        }
        assert_eq!(image.trees.borrow().len(), KEPT_TREES);
    }
}
