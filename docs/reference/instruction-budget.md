# Instruction budget

Each call from Hazel into the config, such as loading it, an event handler or a timer, may run [`wm.instruction_budget`](./Wm#instruction_budget) Lua instructions, 500000 by default. A loop that never ends is stopped instead of freezing the compositor:

```text
timer ran over its instruction budget of 500000 (wm.instruction_budget) and was stopped
```

- The error is logged with a traceback, and [`overrun`](./Wm#overrun) fires on `wm`.
- The handler or timer stays registered and runs again next time.

## Changing it

```lua
wm.instruction_budget = 2000000
```

Every load starts at the default again. Set it at the top of the config if loading needs more.
