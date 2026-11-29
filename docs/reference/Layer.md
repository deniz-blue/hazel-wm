# Layer

Fields are read only. Only `close` and `on` are methods.

- `layer.kind: "layer"`
- `layer.namespace: string`
- `layer.depth: "background"|"bottom"|"top"|"overlay"`
- `layer.position: Point`
- `layer.size: Size`
- `layer.output: Output?`: the output the layer was created on, also after it is closed; nil once that output is gone
- `layer.keyboard_interactivity: "none"|"exclusive"|"on_demand"`
- `layer.anchor: { top: boolean, bottom: boolean, left: boolean, right: boolean }`
- `layer.margin: { top: integer, right: integer, bottom: integer, left: integer }`
- `layer.exclusive_zone: integer`: the protocol value: above 0 reserves that many pixels, 0 moves out of the way of reserving layers, -1 ignores them
- `layer.exclusive_edge: "top"|"bottom"|"left"|"right"|nil`: only what the client set with `set_exclusive_edge`; nil when it did not. Without it the zone applies to the edge the anchors imply: the single anchored edge, or the one opposite the missing edge when three are anchored; none with zero, two or four anchors
- `layer.requested_size: Size`: what the client asked for; 0 in a dimension means stretch between the anchors. `size` is what the layer got after arrangement
- `layer.has_content: boolean`: the layer has committed a buffer
- `layer:close() -> nil`
- `layer:on(event: string, fn: function) -> function`: the events below; the returned function stops listening

## Layer events

Every handler gets the layer.

- `layer:on("first_content", function(layer: Layer) end)`: the first buffer arrived
- `layer:on("changed", function(layer: Layer) end)`: the layer's anchor, exclusive zone, exclusive edge, margin, requested size, keyboard interactivity, depth, `position` or `size` differs from what Lua last saw (from `first_content` or the previous `changed`). One event for all of them; compare the fields yourself to see which. Fires after the layers are arranged, so `position`, `size` and `output:usable_area()` are already the new ones. A layer that another layer or an output change moved gets one too. `size` is the size of the buffer the client last committed, so a change that resizes the layer usually fires twice: once when the compositor applies it, once when the client draws at the new size
- `layer:on("closed", function(layer: Layer) end)`: the layer is already gone from `wm.layers` and from `output:usable_area()`. `layer.output` still answers; `position` and `size` are 0. Its listeners go after this event

Placement stays in Rust: smithay arranges the layers, and `position`, `size` and `output:usable_area()` are its result. The properties above are the inputs.
