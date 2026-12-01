use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub mod client;
pub mod server;

pub const MAXIMUM_CHUNK_BYTES: usize = 4 * 1024 * 1024;
const OK_LINE: &str = "ok\n";
const ERROR_LINE: &str = "error\n";
const ERRORS_REQUEST: &[u8] = b"errors\n";

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Chunk(Vec<u8>),
    Errors,
}

impl Request {
    pub fn encode(&self) -> &[u8] {
        match self {
            Self::Chunk(chunk) => chunk,
            Self::Errors => ERRORS_REQUEST,
        }
    }

    pub fn decode(bytes: Vec<u8>) -> Self {
        if bytes == ERRORS_REQUEST { Self::Errors } else { Self::Chunk(bytes) }
    }
}

pub fn socket_path_for(runtime_dir: &Path, wayland_display: &OsStr) -> PathBuf {
    let display = Path::new(wayland_display).file_name().unwrap_or(wayland_display);
    runtime_dir.join(format!("hazel-{}.sock", display.to_string_lossy()))
}

pub fn socket_path_for_display(wayland_display: Option<&OsStr>) -> Result<PathBuf, String> {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    let wayland_display = wayland_display.ok_or("WAYLAND_DISPLAY is not set; pass --display with the name of Hazel's Wayland display")?;
    Ok(socket_path_for(Path::new(&runtime_dir), wayland_display))
}

pub fn socket_path_from_environment() -> Result<PathBuf, String> {
    socket_path_for_display(std::env::var_os("WAYLAND_DISPLAY").as_deref())
}

pub fn encode_reply(reply: &Result<String, String>) -> Vec<u8> {
    match reply {
        Ok(text) => [OK_LINE, text].concat().into_bytes(),
        Err(text) => [ERROR_LINE, text].concat().into_bytes(),
    }
}

pub fn decode_reply(bytes: &[u8]) -> Result<Result<String, String>, String> {
    let text = String::from_utf8_lossy(bytes);
    if let Some(rest) = text.strip_prefix(OK_LINE) {
        Ok(Ok(rest.to_owned()))
    } else if let Some(rest) = text.strip_prefix(ERROR_LINE) {
        Ok(Err(rest.to_owned()))
    } else {
        Err(format!("hazel sent a reply this client does not understand: {text:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_is_named_after_the_wayland_display() {
        let path = socket_path_for(Path::new("/run/user/1000"), OsStr::new("wayland-1"));
        assert_eq!(path, Path::new("/run/user/1000/hazel-wayland-1.sock"));
        let absolute = socket_path_for(Path::new("/run/user/1000"), OsStr::new("/tmp/elsewhere/wayland-2"));
        assert_eq!(absolute, Path::new("/run/user/1000/hazel-wayland-2.sock"));
    }

    #[test]
    fn replies_round_trip() {
        for reply in [Ok("1\t2".to_owned()), Err("boom\nstack traceback:".to_owned()), Ok(String::new())] {
            assert_eq!(decode_reply(&encode_reply(&reply)).unwrap(), reply);
        }
        assert!(decode_reply(b"what").is_err());
    }

    #[test]
    fn the_errors_request_is_not_a_lua_chunk_and_round_trips() {
        assert!(mlua::Lua::new().load(ERRORS_REQUEST).into_function().is_err());
        for request in [Request::Errors, Request::Chunk(b"return 1".to_vec()), Request::Chunk(b"errors".to_vec())] {
            assert_eq!(Request::decode(request.encode().to_vec()), request);
        }
    }
}
