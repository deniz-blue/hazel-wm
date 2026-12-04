# Socket

These commands talk to the running Hazel over `$XDG_RUNTIME_DIR/hazel-$WAYLAND_DISPLAY.sock`. Run them in a terminal inside Hazel, or pass `--display` with Hazel's Wayland display.

Exit code 2 means Hazel can't be reached.

### `hazel eval [--display NAME] [chunk]` {#eval}

Runs `chunk`, or standard input when there is no argument, inside the running config and prints what it returns.

```sh
hazel eval 'wm.windows:count()'
echo 'return wm.outputs:get(1).name' | hazel eval
```

- An expression prints its value. Tables print three levels deep.
- `print` goes to Hazel's log. Return values instead.
- Globals stay for later chunks until the next reload.
- Errors go to standard error, with exit code 1.

### `hazel repl [--display NAME]` {#repl}

`hazel eval` for each line typed. A line that leaves a block open, such as `for i = 1, 3 do`, waits for the rest.

### `hazel reload [--display NAME]` {#reload}

Reloads the config.

### `hazel errors [--display NAME]` {#errors}

Prints when the config last loaded and every Lua error Hazel shows now, with its traceback. Exit code 1 while there are errors.

```text
load failed 0.3 s ago

load error, 1 time, last 0.3 s ago:
runtime error: /home/you/.config/hazel/main.lua:12: attempt to call a nil value (global 'bnid')
stack traceback:
	[C]: in global 'bnid'
	/home/you/.config/hazel/main.lua:12: in main chunk
```

### `hazel quit [--display NAME]` {#quit}

Quits Hazel.
