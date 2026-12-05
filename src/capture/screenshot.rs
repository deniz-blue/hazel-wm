use std::{
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
};

use smithay::{
    output::{Output, WeakOutput},
    utils::{Physical, Size},
};
use tracing::{error, info};

use crate::compositor::state::HazelCompositor;

pub struct ScreenshotRequest {
    pub path: PathBuf,
    pub output: Option<WeakOutput>,
    pub with_cursor: bool,
}

impl ScreenshotRequest {
    pub fn save(&self, size: Size<i32, Physical>, rgba_top_down: &[u8]) {
        match write_png(&self.path, size.w as u32, size.h as u32, rgba_top_down) {
            Ok(()) => info!("Screenshot saved to {}", self.path.display()),
            Err(e) => error!("Screenshot to {} failed: {e}", self.path.display()),
        }
    }
}

impl HazelCompositor {
    pub fn take_screenshots(&mut self, output: &Output, is_main: bool) -> Vec<ScreenshotRequest> {
        self.screenshot_requests
            .extract_if(.., |request| match &request.output {
                Some(weak) => weak.upgrade().as_ref() == Some(output),
                None => is_main,
            })
            .collect()
    }
}

fn write_png(path: &Path, width: u32, height: u32, rgba_top_down: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgba_top_down)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOP_DOWN: [u8; 16] = [
        0, 0, 255, 255, 0, 0, 255, 255, // blue row
        255, 0, 0, 255, 255, 0, 0, 255, // red row
    ];

    #[test]
    fn rows_are_written_in_the_order_given() {
        let path = std::env::temp_dir().join("hazel-screenshot-test.png");
        write_png(&path, 2, 2, &TOP_DOWN).unwrap();

        let decoder = png::Decoder::new(std::io::BufReader::new(File::open(&path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut out = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut out).unwrap();
        assert_eq!(&out[..4], &[0, 0, 255, 255]);
        assert_eq!(&out[8..12], &[255, 0, 0, 255]);
        std::fs::remove_file(path).ok();
    }
}
