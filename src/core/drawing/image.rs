use std::{
    collections::HashMap,
    fmt,
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    rc::Rc,
};

use smithay::utils::{Logical, Point, Rectangle, Size};

use super::pixels::MAXIMUM_PIXELS;

pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub premultiplied_bgra: Vec<u8>,
}

impl fmt::Debug for DecodedImage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "DecodedImage({}x{})", self.width, self.height)
    }
}

impl DecodedImage {
    pub fn size(&self) -> Size<f64, Logical> {
        Size::from((f64::from(self.width), f64::from(self.height)))
    }
}

fn premultiplied(channel: u8, alpha: u8) -> u8 {
    ((u32::from(channel) * u32::from(alpha) + 127) / 255) as u8
}

fn premultiplied_bgra_of(color_type: png::ColorType, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let bgra = |[r, g, b, a]: [u8; 4]| [premultiplied(b, a), premultiplied(g, a), premultiplied(r, a), a];
    let converted: Vec<[u8; 4]> = match color_type {
        png::ColorType::Rgba => pixels.as_chunks::<4>().0.iter().copied().map(bgra).collect(),
        png::ColorType::Rgb => pixels.as_chunks::<3>().0.iter().map(|&[r, g, b]| bgra([r, g, b, 255])).collect(),
        png::ColorType::GrayscaleAlpha => pixels.as_chunks::<2>().0.iter().map(|&[g, a]| bgra([g, g, g, a])).collect(),
        png::ColorType::Grayscale => pixels.iter().map(|&g| bgra([g, g, g, 255])).collect(),
        png::ColorType::Indexed => return Err("the PNG decoder left the palette unexpanded".to_owned()),
    };
    Ok(converted.into_flattened())
}

pub fn decode_png(path: &Path) -> Result<DecodedImage, String> {
    let file = File::open(path).map_err(|error| format!("cannot open the image {}: {error}", path.display()))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let unreadable = |error: png::DecodingError| format!("{} is not a readable PNG: {error}", path.display());
    let mut reader = decoder.read_info().map_err(unreadable)?;
    let (width, height) = (reader.info().width, reader.info().height);
    if u64::from(width) * u64::from(height) > MAXIMUM_PIXELS {
        return Err(format!("the image {} is {width}x{height}, more pixels than hazel draws", path.display()));
    }
    let mut buffer = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buffer).map_err(unreadable)?;
    let premultiplied_bgra = premultiplied_bgra_of(frame.color_type, &buffer[..frame.buffer_size()]).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(DecodedImage { width, height, premultiplied_bgra })
}

#[derive(Default)]
pub struct ImageCache {
    decoded: HashMap<PathBuf, Rc<DecodedImage>>,
}

impl ImageCache {
    pub fn load(&mut self, path: &Path) -> Result<Rc<DecodedImage>, String> {
        if let Some(image) = self.decoded.get(path) {
            return Ok(image.clone());
        }
        let image = Rc::new(decode_png(path)?);
        self.decoded.insert(path.to_owned(), image.clone());
        Ok(image)
    }

    pub fn clear(&mut self) {
        self.decoded.clear();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFit {
    #[default]
    Stretch,
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FittedImage {
    pub source: Rectangle<f64, Logical>,
    pub destination: Rectangle<f64, Logical>,
}

pub fn fit_image(fit: ImageFit, image: Size<f64, Logical>, area: Rectangle<f64, Logical>) -> FittedImage {
    let whole = Rectangle::from_size(image);
    if image.w <= 0.0 || image.h <= 0.0 || area.size.w <= 0.0 || area.size.h <= 0.0 {
        return FittedImage { source: whole, destination: Rectangle::new(area.loc, Size::default()) };
    }
    let (across, down) = (area.size.w / image.w, area.size.h / image.h);
    match fit {
        ImageFit::Stretch => FittedImage { source: whole, destination: area },
        ImageFit::Contain => {
            let scale = across.min(down);
            let size = Size::from((image.w * scale, image.h * scale));
            let loc = area.loc + Point::from(((area.size.w - size.w) / 2.0, (area.size.h - size.h) / 2.0));
            FittedImage { source: whole, destination: Rectangle::new(loc, size) }
        }
        ImageFit::Cover => {
            let scale = across.max(down);
            let shown = Size::from((area.size.w / scale, area.size.h / scale));
            let loc = Point::from(((image.w - shown.w) / 2.0, (image.h - shown.h) / 2.0));
            FittedImage { source: Rectangle::new(loc, shown), destination: area }
        }
    }
}

#[cfg(test)]
pub fn empty_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hazel-image-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
pub fn write_test_png(path: &Path, width: u32, height: u32, color_type: png::ColorType, pixels: &[u8]) {
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(File::create(path).unwrap()), width, height);
    encoder.set_color(color_type);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(pixels).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), Size::from((w, h)))
    }

    #[test]
    fn stretch_fills_the_area_with_the_whole_image() {
        let fitted = fit_image(ImageFit::Stretch, Size::from((200.0, 100.0)), area(10.0, 20.0, 50.0, 50.0));
        assert_eq!(fitted, FittedImage { source: area(0.0, 0.0, 200.0, 100.0), destination: area(10.0, 20.0, 50.0, 50.0) });
    }

    #[test]
    fn contain_shows_the_whole_image_centred_inside_the_area() {
        let fitted = fit_image(ImageFit::Contain, Size::from((200.0, 100.0)), area(10.0, 20.0, 100.0, 100.0));
        assert_eq!(fitted, FittedImage { source: area(0.0, 0.0, 200.0, 100.0), destination: area(10.0, 45.0, 100.0, 50.0) });
    }

    #[test]
    fn cover_fills_the_area_with_the_centre_of_the_image() {
        let fitted = fit_image(ImageFit::Cover, Size::from((200.0, 100.0)), area(10.0, 20.0, 100.0, 100.0));
        assert_eq!(fitted, FittedImage { source: area(50.0, 0.0, 100.0, 100.0), destination: area(10.0, 20.0, 100.0, 100.0) });
    }

    #[test]
    fn an_empty_area_draws_nothing() {
        for fit in [ImageFit::Stretch, ImageFit::Contain, ImageFit::Cover] {
            assert!(fit_image(fit, Size::from((20.0, 10.0)), area(0.0, 0.0, 0.0, 30.0)).destination.is_empty());
        }
    }

    #[test]
    fn pixels_come_out_premultiplied_in_bgra_order() {
        let path = empty_test_dir("bgra").join("two.png");
        write_test_png(&path, 2, 1, png::ColorType::Rgba, &[255, 0, 0, 255, 0, 255, 0, 128]);
        let image = decode_png(&path).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.premultiplied_bgra, [0, 0, 255, 255, 0, 128, 0, 128]);
        write_test_png(&path, 1, 1, png::ColorType::Grayscale, &[40]);
        assert_eq!(decode_png(&path).unwrap().premultiplied_bgra, [40, 40, 40, 255]);
    }

    #[test]
    fn missing_and_broken_files_name_the_path() {
        let dir = empty_test_dir("missing");
        let missing = dir.join("missing.png");
        assert!(decode_png(&missing).unwrap_err().contains(&*missing.to_string_lossy()));
        let broken = dir.join("broken.png");
        std::fs::write(&broken, b"not a png").unwrap();
        let error = decode_png(&broken).unwrap_err();
        assert!(error.contains(&*broken.to_string_lossy()) && error.contains("not a readable PNG"), "{error}");
    }

    #[test]
    fn a_path_is_decoded_once_and_shared() {
        let path = empty_test_dir("once").join("once.png");
        write_test_png(&path, 1, 1, png::ColorType::Rgb, &[1, 2, 3]);
        let mut cache = ImageCache::default();
        let first = cache.load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let second = cache.load(&path).unwrap();
        assert!(Rc::ptr_eq(&first, &second));
        cache.clear();
        assert!(cache.load(&path).is_err());
    }
}
