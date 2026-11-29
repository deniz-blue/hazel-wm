# Output

- `output.name: string`
- `output.description: string`
- `output.properties: table`: `make`, `model`, `size`, `subpixel`
- `output.mode: OutputMode`: assigning one of `output:modes()` switches to it
- `output:modes() -> OutputMode[]`
- `output.transform: "normal"|"90"|"180"|"270"|"flipped"|"flipped_90"|"flipped_180"|"flipped_270"`: settable
- `output.position: Point`: settable; setting it fires `changed`
- `output.scale: number`: settable, 0.25 to 8
- `output:size() -> Size`: current mode, in physical pixels
- `output:area() -> Rect`: in the global layout
- `output:usable_area() -> Rect`: shortcut for `area` minus the exclusive zones of the layers on this output. It is what you get from `wm.layers:on_output(name)` by subtracting each layer's `exclusive_zone` plus the margin on its exclusive edge
- `output.drawables: DrawableList`: drawables drawn on this output and anchored to its box (`output:area()`, not the usable area). They go when the output does
- `output:remove() -> nil`: removes a virtual output; any other output raises
