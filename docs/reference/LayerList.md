# LayerList

A List of Layer.

- `wm.layers:namespace(name: string) -> Layer[]`
- `wm.layers:depth(depth: "background"|"bottom"|"top"|"overlay") -> Layer[]`: any other depth is an error
- `wm.layers:on_output(name: string) -> Layer[]`
- `wm.layers:under(point: Point) -> Layer?`

## LayerList events

- `wm.layers:on("new_layer", function(layer: Layer) end)`: the only event here; the others are on each layer. After a reload it fires once for each layer that already exists, so per-layer listeners only need adding here
