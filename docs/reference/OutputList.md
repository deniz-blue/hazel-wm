# OutputList

`pairs(wm.outputs)` yields `name, output`.

A List of Output.

- `wm.outputs:name(name: string) -> Output?`
- `wm.outputs:under(point: Point) -> Output[]`
- `wm.outputs:add_virtual(name: string, size: Size) -> Output`: only under the nested (winit) backend; an output with no monitor behind it, placed right of the others and drawn by the same renderer. `size` is 1x1 to 16384x16384 and the name must be new. It can be shot with `wm:screenshot(path, output)`. The tty backend raises

## OutputList events

- `wm.outputs:on("added", function(output: Output) end)`
- `wm.outputs:on("changed", function(output: Output) end)`
- `wm.outputs:on("removed", function(output: Output) end)`: runs before the output is taken away, so its windows and `area` can still be asked about. Only virtual outputs are removed today: the tty backend does not handle unplugging
