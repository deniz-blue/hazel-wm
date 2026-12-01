use std::{
    fs,
    io,
    os::{
        fd::OwnedFd,
        unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::Instant,
};

use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};
use tracing::{info, warn};

use super::{MAXIMUM_CHUNK_BYTES, Request, encode_reply};
use crate::{
    core::{
        GlobalHazel, Hazel,
        fd_transfer::{read_limited, write_all},
    },
    lua::remote_chunk::run_remote_chunk,
};

pub struct ChunkSocket {
    path: PathBuf,
}

impl Drop for ChunkSocket {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Hazel {
    fn run_chunk_from_socket(&mut self, chunk: Vec<u8>) -> Result<String, String> {
        let chunk = String::from_utf8(chunk).map_err(|_| "the chunk is not UTF-8 text".to_owned())?;
        GlobalHazel::execute(self, |hazel| {
            if !hazel.lua.loaded {
                return Err("no config is loaded; the last load failed".to_owned());
            }
            run_remote_chunk(&hazel.lua.lua, &chunk)
        })
    }
}

fn answer(handle: &LoopHandle<'static, Hazel>, stream: UnixStream) -> io::Result<()> {
    let reply_stream = OwnedFd::from(stream.try_clone()?);
    let reply_handle = handle.clone();
    read_limited(handle, OwnedFd::from(stream), MAXIMUM_CHUNK_BYTES, move |hazel: &mut Hazel, chunk| {
        let reply = match chunk {
            Ok(request) => match Request::decode(request) {
                Request::Chunk(chunk) => hazel.run_chunk_from_socket(chunk),
                Request::Errors => hazel.compositor.lua_errors.borrow().report(Instant::now()),
            },
            Err(error) => Err(format!("the chunk could not be read: {error}")),
        };
        if let Err(error) = write_all(&reply_handle, reply_stream, encode_reply(&reply).into()) {
            warn!("could not answer on the chunk socket: {error}");
        }
    })
}

fn remove_stale_socket(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if UnixStream::connect(path).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, format!("another hazel answers on {}", path.display())));
    }
    fs::remove_file(path)
}

pub fn listen(handle: &LoopHandle<'static, Hazel>, path: &Path) -> io::Result<ChunkSocket> {
    remove_stale_socket(path)?;
    let listener = UnixListener::bind(path)?;
    let socket = ChunkSocket { path: path.to_owned() };
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    let connections = handle.clone();
    handle
        .insert_source(Generic::new(listener, Interest::READ, Mode::Level), move |_, listener, _| {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if let Err(error) = answer(&connections, stream) {
                            warn!("could not take a chunk from the socket: {error}");
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) => {
                        warn!("the chunk socket failed to accept: {error}");
                        break;
                    }
                }
            }
            Ok(PostAction::Continue)
        })
        .map_err(|error| io::Error::other(error.error))?;
    info!("Running Lua chunks sent to {}", path.display());
    Ok(socket)
}
