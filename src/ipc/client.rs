use std::{
    ffi::OsStr,
    io::{self, BufRead, IsTerminal, Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    path::Path,
    process::ExitCode,
};

use mlua::Lua;

use super::{decode_reply, socket_path_for_display};

const LUA_ERROR_EXIT: u8 = 1;
const UNREACHABLE_EXIT: u8 = 2;

fn send_chunk(path: &Path, chunk: &str) -> Result<Result<String, String>, String> {
    let unreachable = |error: io::Error| format!("cannot reach hazel at {}: {error}", path.display());
    let mut stream = UnixStream::connect(path).map_err(unreachable)?;
    stream.write_all(chunk.as_bytes()).map_err(unreachable)?;
    stream.shutdown(Shutdown::Write).map_err(unreachable)?;
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).map_err(unreachable)?;
    decode_reply(&reply)
}

fn print_reply(reply: Result<String, String>) -> bool {
    match reply {
        Ok(text) if text.is_empty() => true,
        Ok(text) => {
            println!("{text}");
            true
        }
        Err(text) => {
            eprintln!("{text}");
            false
        }
    }
}

pub fn eval(display: Option<&OsStr>, chunk: Option<String>) -> ExitCode {
    let chunk = if let Some(chunk) = chunk { chunk } else {
        let mut chunk = String::new();
        if let Err(error) = io::stdin().read_to_string(&mut chunk) {
            eprintln!("could not read the chunk from stdin: {error}");
            return ExitCode::from(UNREACHABLE_EXIT);
        }
        chunk
    };
    run_chunk(display, &chunk)
}

pub fn run_chunk(display: Option<&OsStr>, chunk: &str) -> ExitCode {
    let sent = socket_path_for_display(display).and_then(|path| send_chunk(&path, chunk));
    match sent {
        Ok(reply) => {
            if print_reply(reply) { ExitCode::SUCCESS } else { ExitCode::from(LUA_ERROR_EXIT) }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(UNREACHABLE_EXIT)
        }
    }
}

pub fn is_incomplete_chunk(lua: &Lua, chunk: &str) -> bool {
    if lua.load(format!("return {chunk}")).into_function().is_ok() {
        return false;
    }
    matches!(lua.load(chunk).into_function(), Err(mlua::Error::SyntaxError { incomplete_input: true, .. }))
}

pub fn repl(display: Option<&OsStr>) -> ExitCode {
    let path = match socket_path_for_display(display) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(UNREACHABLE_EXIT);
        }
    };
    let syntax = Lua::new();
    let prompts = io::stdin().is_terminal();
    let prompt = |text: &str| {
        if prompts {
            print!("{text}");
            let _ = io::stdout().flush();
        }
    };
    let mut chunk = String::new();
    prompt("> ");
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        chunk.push_str(&line);
        chunk.push('\n');
        if is_incomplete_chunk(&syntax, &chunk) {
            prompt(">> ");
            continue;
        }
        match send_chunk(&path, &chunk) {
            Ok(reply) => {
                print_reply(reply);
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::from(UNREACHABLE_EXIT);
            }
        }
        chunk.clear();
        prompt("> ");
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unfinished_block_waits_for_more_lines() {
        let lua = Lua::new();
        assert!(is_incomplete_chunk(&lua, "function f()\n"));
        assert!(is_incomplete_chunk(&lua, "for i = 1, 3 do\n  print(i)\n"));
        assert!(is_incomplete_chunk(&lua, "x = [[\n"));
        assert!(!is_incomplete_chunk(&lua, "1 + 1\n"));
        assert!(!is_incomplete_chunk(&lua, "function f() end\n"));
        assert!(!is_incomplete_chunk(&lua, "this is not lua\n"));
    }
}
