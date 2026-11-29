# Class `Layer`

A layer surface: a bar, wallpaper, launcher or notification placed with wlr-layer-shell, from [`wm.layers`](./LayerList).

The client asks for an output, a depth, anchors, margins, a size and an exclusive zone, and Hazel places the layer from those. The fields are read only: the client sets them and Lua reads them. `position`, `size` and `output:usable_area()` are the result of the placement.

A client that names no output gets the first one. With no outputs at all the layer is closed right away.

```lua
wm.layers:on("new_layer", function(layer)
	layer:on("first_content", function(layer)
		if layer.keyboard_interactivity == "exclusive" then
			seat:focus(layer)
		end
	end)
end)
```

Two `Layer` values for the same layer compare equal with `==`.

## Properties

### `layer.kind: "layer"` <Badge type="info" text="read only" /> {#kind}

Always `"layer"`. Windows read `"window"`, so code that gets either one, such as `seat:focused()`, can tell them apart.

### `layer.namespace: string` <Badge type="info" text="read only" /> {#namespace}

The name the client gave, such as `"waybar"` or `"wallpaper"`. Clients pick it themselves, so it is not unique. [`wm.layers:namespace`](./LayerList#namespace) finds layers by it.

### `layer.depth: "background" | "bottom" | "top" | "overlay"` <Badge type="info" text="read only" /> {#depth}

Which layer-shell layer it is in. From the front, Hazel draws `overlay` layers, then fullscreen windows, then `top` layers, then the other windows, then `bottom` and `background` layers.

### `layer.position: Point` <Badge type="info" text="read only" /> {#position}

The top-left corner, relative to the top-left of its output. 0,0 once it has closed.

### `layer.size: Size` <Badge type="info" text="read only" /> {#size}

The size the layer got after placement: the size of the buffer the client last committed. 0x0 once it has closed.

### `layer.output: Output?` <Badge type="info" text="read only" /> {#output}

The output the layer was created on, also after it is closed. nil once that output is gone.

### `layer.keyboard_interactivity: "none" | "exclusive" | "on_demand"` <Badge type="info" text="read only" /> {#keyboard_interactivity}

Whether the client wants keyboard input. `"none"` never wants it, `"exclusive"` wants all of it while shown (a launcher, for example), and `"on_demand"` wants it when the user picks the layer, by clicking it for example.

Hazel doesn't act on it by itself. Give the layer focus with `seat:focus(layer)` when it fits.

### `layer.anchor: { top: boolean, bottom: boolean, left: boolean, right: boolean }` <Badge type="info" text="read only" /> {#anchor}

The output edges the layer is attached to, as a new table. Anchored to two opposite edges with a requested size of 0 on that axis, it stretches between them.

```lua
local function is_top_bar(layer)
	local anchor = layer.anchor
	return anchor.top and anchor.left and anchor.right and not anchor.bottom
end
```

### `layer.margin: { top: integer, right: integer, bottom: integer, left: integer }` <Badge type="info" text="read only" /> {#margin}

The distance the client wants from each anchored edge, as a new table.

### `layer.exclusive_zone: integer` <Badge type="info" text="read only" /> {#exclusive_zone}

The protocol value. Above 0 reserves that many pixels along an edge, which `output:usable_area()` then leaves out. 0 moves the layer out of the way of other layers' reserved space, and -1 ignores it.

### `layer.exclusive_edge: "top" | "bottom" | "left" | "right" | nil` <Badge type="info" text="read only" /> {#exclusive_edge}

Only what the client set with `set_exclusive_edge`; nil when it did not. Without it the zone applies to the edge the anchors imply: the single anchored edge, or the one opposite the missing edge when three are anchored; none with zero, two or four anchors.

### `layer.requested_size: Size` <Badge type="info" text="read only" /> {#requested_size}

The size the client asked for. 0 on an axis means stretch between the anchors. [`size`](#size) is what the layer got.

### `layer.has_content: boolean` <Badge type="info" text="read only" /> {#has_content}

True once the layer has committed a buffer. It turns true just before [`first_content`](#first_content) fires and stays true.

## Methods

### `layer:close() -> nil` {#close}

Asks the client to close the layer. It goes away when the client destroys it, and then [`closed`](#closed) fires.

```lua
wm.input:on("key", function(event)
	if event.state == "Pressed" and event.raw_key == Key.Escape then
		for _, launcher in ipairs(wm.layers:namespace("launcher")) do launcher:close() end
	end
end)
```

### `layer:on(event: string, fn: function) -> function` {#on}

Listens for one of the [events](#events) of this layer. The returned function stops listening. An unknown event name raises an error that lists the known ones. Listeners are dropped after [`closed`](#closed).

## Events

Listen with `layer:on(name, fn)`, which returns a function that stops listening. Every handler gets the layer.

### `"first_content" (layer: Layer)` {#first_content}

The first buffer arrived. `position` and `size` are known from here on.

### `"changed" (layer: Layer)` {#changed}

The layer's anchor, exclusive zone, exclusive edge, margin, requested size, keyboard interactivity, depth, `position` or `size` differs from what Lua last saw (from `first_content` or the previous `changed`). One event covers all of them; compare the fields yourself to see which.

It fires after the layers are placed, so `position`, `size` and `output:usable_area()` are already the new ones. A layer that another layer or an output change moved gets one too.

`size` is the size of the buffer the client last committed, so a change that resizes the layer usually fires twice: once when Hazel places it, once when the client draws at the new size.

```lua
wm.layers:on("new_layer", function(layer)
	local last_zone = layer.exclusive_zone
	layer:on("changed", function(layer)
		if layer.exclusive_zone ~= last_zone then
			last_zone = layer.exclusive_zone
			print(layer.namespace, "now reserves", last_zone)
		end
	end)
end)
```

### `"closed" (layer: Layer)` {#closed}

The layer is already gone from `wm.layers` and from `output:usable_area()`. `layer.output` still answers; `position` and `size` are 0. Its listeners go after this event.
