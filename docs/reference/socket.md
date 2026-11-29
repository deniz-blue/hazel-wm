# Socket

Hazel runs Lua chunks sent to the Unix socket `$XDG_RUNTIME_DIR/hazel-$WAYLAND_DISPLAY.sock` (mode 0600) in the config's Lua state, one chunk per connection: the client writes the chunk, shuts down its sending side and reads the reply. The reply is `ok` or `error` on its own line, then the returned values separated by tabs, or the error with its traceback. A chunk is tried as `return <chunk>` first, so `wm.windows:count()` returns its value, as in the `lua` prompt. Strings come back as they are, plain tables are shown with their contents (three levels deep, 50 items each), and anything else goes through `tostring`.

- `hazel eval '<lua>'`: sends the chunk, or standard input when there is no argument, prints the reply and exits 0, 1 on a Lua error, 2 when Hazel cannot be reached
- `hazel repl`: one chunk per line, waiting for more lines while a chunk is unfinished, as in the `lua` prompt
