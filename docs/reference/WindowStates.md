# WindowStates

State names: `maximized`, `fullscreen`, `resizing`, `activated`, `tiled_left`, `tiled_right`, `tiled_top`, `tiled_bottom`, `suspended`.

- `states:has(name: string) -> boolean`
- `states:list() -> string[]`
- `states:set(name: string, enabled: boolean) -> nil`
