use std::{cell::RefCell, collections::HashMap, rc::Rc, str::FromStr};

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    input::pointer::{CursorIcon, CursorImageStatus},
    utils::Transform,
};
use xcursor::{CursorTheme, parser::parse_xcursor};

use crate::core::animation::property::AnimatedProperty;

const FALLBACK_CURSOR_SIZE: f64 = 24.0;
const FALLBACK_CURSOR_THEME: &str = "default";
const BUILT_IN_CURSOR_PIXELS: u32 = 16;

pub const CURSOR_ICONS: [CursorIcon; 36] = [
    CursorIcon::Default,
    CursorIcon::ContextMenu,
    CursorIcon::Help,
    CursorIcon::Pointer,
    CursorIcon::Progress,
    CursorIcon::Wait,
    CursorIcon::Cell,
    CursorIcon::Crosshair,
    CursorIcon::Text,
    CursorIcon::VerticalText,
    CursorIcon::Alias,
    CursorIcon::Copy,
    CursorIcon::Move,
    CursorIcon::NoDrop,
    CursorIcon::NotAllowed,
    CursorIcon::Grab,
    CursorIcon::Grabbing,
    CursorIcon::EResize,
    CursorIcon::NResize,
    CursorIcon::NeResize,
    CursorIcon::NwResize,
    CursorIcon::SResize,
    CursorIcon::SeResize,
    CursorIcon::SwResize,
    CursorIcon::WResize,
    CursorIcon::EwResize,
    CursorIcon::NsResize,
    CursorIcon::NeswResize,
    CursorIcon::NwseResize,
    CursorIcon::ColResize,
    CursorIcon::RowResize,
    CursorIcon::AllScroll,
    CursorIcon::ZoomIn,
    CursorIcon::ZoomOut,
    CursorIcon::DndAsk,
    CursorIcon::AllResize,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CursorShape {
    Named(CursorIcon),
    Hidden,
}

impl CursorShape {
    pub fn from_name(name: &str) -> Result<Self, String> {
        if name == "none" {
            return Ok(Self::Hidden);
        }
        CursorIcon::from_str(name).map(Self::Named).map_err(|_| {
            format!("{name:?} is not a cursor shape; shapes are cursor-shape-v1 names such as \"default\", \"pointer\", \"text\", \"move\" or \"nw-resize\", or \"none\"")
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Named(icon) => icon.name(),
            Self::Hidden => "none",
        }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        CURSOR_ICONS.into_iter().map(Self::Named).chain([Self::Hidden])
    }
}

pub fn app_shape_name(status: &CursorImageStatus) -> &'static str {
    match status {
        CursorImageStatus::Hidden => "none",
        CursorImageStatus::Named(icon) => icon.name(),
        CursorImageStatus::Surface(_) => "surface",
    }
}

#[derive(Clone, Debug, Default)]
pub struct CursorSettings {
    pub shape: Option<CursorShape>,
    pub size: AnimatedProperty,
    pub theme: Option<String>,
}

pub fn default_cursor_size() -> f64 {
    std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|size| size.trim().parse::<f64>().ok())
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(FALLBACK_CURSOR_SIZE)
}

pub fn default_cursor_theme() -> String {
    std::env::var("XCURSOR_THEME")
        .ok()
        .filter(|theme| !theme.trim().is_empty())
        .unwrap_or_else(|| FALLBACK_CURSOR_THEME.to_owned())
}

pub struct CursorImage {
    pub buffer: MemoryRenderBuffer,
    pub nominal_size: u32,
    pub width: u32,
    pub height: u32,
    pub hotspot: (u32, u32),
    delay_ms: u32,
}

impl CursorImage {
    fn built_in() -> Self {
        let pixels = include_bytes!("../../../assets/cursor.raw");
        let side = BUILT_IN_CURSOR_PIXELS as i32;
        Self {
            buffer: MemoryRenderBuffer::from_slice(pixels, Fourcc::Argb8888, (side, side), 1, Transform::Normal, None),
            nominal_size: BUILT_IN_CURSOR_PIXELS,
            width: BUILT_IN_CURSOR_PIXELS,
            height: BUILT_IN_CURSOR_PIXELS,
            hotspot: (BUILT_IN_CURSOR_PIXELS / 2, BUILT_IN_CURSOR_PIXELS / 2),
            delay_ms: 0,
        }
    }
}

fn themed_images(theme: &str, icon: CursorIcon) -> Vec<CursorImage> {
    let theme = CursorTheme::load(theme);
    let names = std::iter::once(icon.name()).chain(icon.alt_names().iter().copied());
    for name in names {
        let Some(images) = theme.load_icon(name).and_then(|path| std::fs::read(path).ok()).and_then(|bytes| parse_xcursor(&bytes)) else {
            continue;
        };
        let images: Vec<CursorImage> = images
            .into_iter()
            .filter(|image| image.width > 0 && image.height > 0 && image.size > 0)
            .map(|image| CursorImage {
                buffer: MemoryRenderBuffer::from_slice(
                    &image.pixels_rgba,
                    Fourcc::Argb8888,
                    (image.width as i32, image.height as i32),
                    1,
                    Transform::Normal,
                    None,
                ),
                nominal_size: image.size,
                width: image.width,
                height: image.height,
                hotspot: (image.xhot, image.yhot),
                delay_ms: image.delay,
            })
            .collect();
        if !images.is_empty() {
            return images;
        }
    }
    Vec::new()
}

fn closest_size(images: &[Rc<CursorImage>], pixels: f64) -> u32 {
    images
        .iter()
        .map(|image| image.nominal_size)
        .min_by(|a, b| {
            let distance = |size: u32| (f64::from(size) - pixels).abs();
            distance(*a).total_cmp(&distance(*b)).then(b.cmp(a))
        })
        .unwrap_or(BUILT_IN_CURSOR_PIXELS)
}

fn frame_at(frames: &[Rc<CursorImage>], now_ms: f64) -> Rc<CursorImage> {
    let cycle_ms: u64 = frames.iter().map(|frame| u64::from(frame.delay_ms)).sum();
    if frames.len() > 1 && cycle_ms > 0 {
        let mut into_cycle = (now_ms.max(0.0) as u64) % cycle_ms;
        for frame in frames {
            if into_cycle < u64::from(frame.delay_ms) {
                return frame.clone();
            }
            into_cycle -= u64::from(frame.delay_ms);
        }
    }
    frames[0].clone()
}

type IconImages = Rc<Vec<Rc<CursorImage>>>;

#[derive(Default)]
pub struct CursorImages {
    loaded: RefCell<HashMap<(String, CursorIcon), IconImages>>,
}

impl CursorImages {
    fn images(&self, theme: &str, icon: CursorIcon) -> IconImages {
        let key = (theme.to_owned(), icon);
        if let Some(images) = self.loaded.borrow().get(&key) {
            return images.clone();
        }
        let mut images: Vec<Rc<CursorImage>> = themed_images(theme, icon).into_iter().map(Rc::new).collect();
        if images.is_empty() && icon != CursorIcon::Default {
            images.clone_from(&self.images(theme, CursorIcon::Default));
        }
        if images.is_empty() {
            images.push(Rc::new(CursorImage::built_in()));
        }
        let images = Rc::new(images);
        self.loaded.borrow_mut().insert(key, images.clone());
        images
    }

    pub fn image(&self, theme: &str, icon: CursorIcon, physical_pixels: f64, now_ms: f64) -> Rc<CursorImage> {
        let images = self.images(theme, icon);
        let size = closest_size(&images, physical_pixels);
        let frames: Vec<Rc<CursorImage>> = images.iter().filter(|image| image.nominal_size == size).cloned().collect();
        frame_at(&frames, now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(nominal_size: u32, delay_ms: u32) -> Rc<CursorImage> {
        let mut image = CursorImage::built_in();
        image.nominal_size = nominal_size;
        image.delay_ms = delay_ms;
        Rc::new(image)
    }

    #[test]
    fn shape_names_are_cursor_shape_names_or_none() {
        assert_eq!(CursorShape::from_name("nw-resize").unwrap(), CursorShape::Named(CursorIcon::NwResize));
        assert_eq!(CursorShape::from_name("none").unwrap(), CursorShape::Hidden);
        assert_eq!(CursorShape::from_name("move").unwrap().name(), "move");
        assert!(CursorShape::from_name("left_ptr_sideways").unwrap_err().contains("not a cursor shape"));
    }

    #[test]
    fn the_nearest_nominal_size_is_picked_and_ties_go_to_the_larger() {
        let images = [image(24, 0), image(32, 0), image(48, 0)];
        assert_eq!(closest_size(&images, 30.0), 32);
        assert_eq!(closest_size(&images, 40.0), 48);
        assert_eq!(closest_size(&images, 12.0), 24);
    }

    #[test]
    fn animated_frames_follow_their_delays_and_loop() {
        let frames = [image(24, 100), image(24, 50)];
        let at = |ms| Rc::as_ptr(&frame_at(&frames, ms));
        assert_eq!(at(0.0), Rc::as_ptr(&frames[0]));
        assert_eq!(at(120.0), Rc::as_ptr(&frames[1]));
        assert_eq!(at(160.0), Rc::as_ptr(&frames[0]));
    }

    #[test]
    fn a_theme_that_does_not_exist_falls_back_to_the_built_in_cursor() {
        let images = CursorImages::default();
        let image = images.image("no-such-theme-anywhere", CursorIcon::Move, 24.0, 0.0);
        assert_eq!((image.width, image.hotspot), (BUILT_IN_CURSOR_PIXELS, (8, 8)));
    }
}
