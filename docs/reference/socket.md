# Socket

Hazel runs Lua chunks sent to a Unix socket, in the config's own Lua state. `hazel eval` and `hazel repl` use it, and so can any program.

```sh
hazel eval 'wm.windows:count()'
hazel eval 'local ids = {} for _, w in ipairs(wm.windows:all()) do ids[#ids + 1] = w.app_id end return ids'
echo 'return wm.outputs:get(1).name' | hazel eval
```

## The socket

The socket is `$XDG_RUNTIME_DIR/hazel-$WAYLAND_DISPLAY.sock`, with mode 0600 so only the same user can connect. Only the last part of `WAYLAND_DISPLAY` is used when it is a path.

When Hazel starts it removes a socket file left behind by a Hazel that is gone. If another Hazel still answers on that path, this one logs a warning and has no socket. The file is removed when Hazel exits.

## Sending a chunk

One chunk per connection: the client writes the chunk, shuts down its sending side and reads the reply until the connection closes. A chunk can be up to 4 MiB of UTF-8 text.

The chunk is tried as `return <chunk>` first, so an expression such as `wm.windows:count()` returns its value, as at the `lua` prompt. Otherwise it runs as statements.

It runs in the config's Lua state with a [budget](./instruction-budget) of its own, and appears as `socket` in tracebacks. Globals it sets stay for later chunks; locals end with it. `print` inside a chunk writes to Hazel's log, not to the reply, so return what you want to see. A reload replaces the state, so globals set by earlier chunks are gone after one.

When the last load of the config failed and none is running, every chunk gets an error back.

## The reply

The first line is `ok` or `error`. After `ok` come the returned values, separated by tabs:

- a string as it is;
- a plain table with its contents, three levels deep and 50 items each, named keys sorted, strings inside quoted, and a table that contains itself shown as `{ <cycle> }`;
- anything else through `tostring`, such as `Rect { x: 0, y: 0, width: 1920, height: 1080 }`.

After `error` comes the error message with its traceback.

## Commands

### `hazel eval [chunk]` {#eval}

Sends `chunk`, or standard input when there is no argument, and prints the reply without the `ok` line. It prints nothing when the chunk returns nothing, and an error goes to standard error.

It exits with 0 when the chunk ran, 1 on a Lua error and 2 when Hazel cannot be reached, for example when `WAYLAND_DISPLAY` or `XDG_RUNTIME_DIR` is not set.

### `hazel repl` {#repl}

Reads one chunk per line from standard input and prints each reply, as at the `lua` prompt. A line that leaves a chunk unfinished, such as `for i = 1, 3 do`, waits for more lines. The `>` and `>>` prompts show only when standard input is a terminal, so a script can be piped in.

It stops at the end of input, or with exit code 2 when Hazel stops answering.
