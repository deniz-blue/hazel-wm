use std::{fs, io, path::Path};

pub fn write_if_different(path: &Path, contents: &str) -> io::Result<bool> {
    if fs::read(path).is_ok_and(|current| current == contents.as_bytes()) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, contents)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    #[test]
    fn a_file_is_written_when_it_differs_and_left_alone_when_equal() {
        let dir = std::env::temp_dir().join(format!("hazel-typedefs-file-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("hazel/types.lua");

        assert!(write_if_different(&path, "---@meta\n").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "---@meta\n");

        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        fs::File::options().write(true).open(&path).unwrap().set_modified(long_ago).unwrap();
        assert!(!write_if_different(&path, "---@meta\n").unwrap());
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), long_ago);

        assert!(write_if_different(&path, "---@meta\n---@class Wm\n").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "---@meta\n---@class Wm\n");

        assert!(write_if_different(&path.join("types.lua"), "").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
