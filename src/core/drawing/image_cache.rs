use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

use super::image::{DecodedImage, decode_png};

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileVersion {
    modified: SystemTime,
    length: u64,
}

impl FileVersion {
    fn on_disk(path: &Path) -> Result<Self, String> {
        let unreadable = |error: io::Error| format!("cannot open the image {}: {error}", path.display());
        let metadata = fs::metadata(path).map_err(unreadable)?;
        Ok(Self { modified: metadata.modified().map_err(unreadable)?, length: metadata.len() })
    }
}

struct CachedImage {
    file_version: FileVersion,
    image: Rc<DecodedImage>,
}

#[derive(Default)]
pub struct ImageCache {
    cached: HashMap<PathBuf, CachedImage>,
}

impl ImageCache {
    pub fn load(&mut self, path: &Path) -> Result<Rc<DecodedImage>, String> {
        let file_version = FileVersion::on_disk(path)?;
        if let Some(cached) = self.cached.get(path).filter(|cached| cached.file_version == file_version) {
            return Ok(cached.image.clone());
        }
        let image = Rc::new(decode_png(path)?);
        self.cached.insert(path.to_owned(), CachedImage { file_version, image: image.clone() });
        Ok(image)
    }

    pub fn drop_idle_render_buffers(&self) {
        for cached in self.cached.values() {
            cached.image.idle_render_buffers.borrow_mut().clear();
        }
    }

    pub fn drop_images_held_only_by_the_cache(&mut self) {
        self.cached.retain(|_, cached| Rc::strong_count(&cached.image) > 1);
    }
}

#[cfg(test)]
mod tests {
    use std::{fs::File, time::Duration};

    use super::*;
    use crate::core::drawing::image::{empty_test_dir, write_test_png};

    fn set_modified(path: &Path, seconds: u64) {
        File::options().write(true).open(path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
    }

    fn png_modified_at(path: &Path, width: u32, seconds: u64) {
        write_test_png(path, width, 1, png::ColorType::Grayscale, &vec![0; width as usize]);
        set_modified(path, seconds);
    }

    #[test]
    fn an_unchanged_file_is_decoded_once_and_shared() {
        let path = empty_test_dir("cache-unchanged").join("dot.png");
        png_modified_at(&path, 1, 1000);
        let mut cache = ImageCache::default();
        let first = cache.load(&path).unwrap();
        assert!(Rc::ptr_eq(&first, &cache.load(&path).unwrap()));
    }

    #[test]
    fn a_new_modification_time_or_size_decodes_the_file_again() {
        let path = empty_test_dir("cache-changed").join("dot.png");
        png_modified_at(&path, 1, 1000);
        let mut cache = ImageCache::default();
        let first = cache.load(&path).unwrap();
        set_modified(&path, 2000);
        let touched = cache.load(&path).unwrap();
        assert!(!Rc::ptr_eq(&first, &touched));
        png_modified_at(&path, 40, 2000);
        assert_eq!(cache.load(&path).unwrap().width, 40);
    }

    #[test]
    fn a_removed_file_is_an_error_naming_it() {
        let path = empty_test_dir("cache-removed").join("dot.png");
        png_modified_at(&path, 1, 1000);
        let mut cache = ImageCache::default();
        cache.load(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(cache.load(&path).unwrap_err().contains(&*path.to_string_lossy()));
    }

    #[test]
    fn only_images_held_outside_the_cache_stay() {
        let dir = empty_test_dir("cache-held");
        let (held_path, unheld_path) = (dir.join("held.png"), dir.join("unheld.png"));
        png_modified_at(&held_path, 1, 1000);
        png_modified_at(&unheld_path, 1, 1000);
        let mut cache = ImageCache::default();
        let held = cache.load(&held_path).unwrap();
        let unheld = Rc::downgrade(&cache.load(&unheld_path).unwrap());
        cache.drop_images_held_only_by_the_cache();
        assert!(unheld.upgrade().is_none());
        assert!(Rc::ptr_eq(&held, &cache.load(&held_path).unwrap()));
    }
}
