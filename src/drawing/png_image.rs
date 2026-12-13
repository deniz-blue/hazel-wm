use std::{fs::File, io::BufReader, path::Path};

use super::{image::DecodedImage, pixels::MAXIMUM_PIXELS};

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
    Ok(DecodedImage::bitmap(width, height, premultiplied_bgra))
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
    use crate::drawing::image::{bitmap_pixels, empty_test_dir};

    #[test]
    fn pixels_come_out_premultiplied_in_bgra_order() {
        let path = empty_test_dir("bgra").join("two.png");
        write_test_png(&path, 2, 1, png::ColorType::Rgba, &[255, 0, 0, 255, 0, 255, 0, 128]);
        let image = decode_png(&path).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(bitmap_pixels(&image), [0, 0, 255, 255, 0, 128, 0, 128]);
        write_test_png(&path, 1, 1, png::ColorType::Grayscale, &[40]);
        assert_eq!(bitmap_pixels(&decode_png(&path).unwrap()), [40, 40, 40, 255]);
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
}
