# Class `LayerList`

Every layer surface on every output, as [`wm.layers`](./Wm). Layer surfaces are bars, wallpapers, launchers and notifications made with wlr-layer-shell.

Implements: [`List<Layer>`](./List)

`all()` and `get()` go output by output. A layer is in the list from the moment the client creates it, before it has content, until it closes. The lookups below return new plain tables.

```lua
for _, bar in ipairs(wm.layers:namespace("waybar")) do
	print(bar.output and bar.output.name, bar.size)
end
```

## Methods

### `wm.layers:namespace(name: string) -> Layer[]` {#namespace}

The layers whose namespace is exactly `name`. Clients pick their own namespace, so several layers can share one, and the table can be empty.

### `wm.layers:depth(depth: "background" | "bottom" | "top" | "overlay") -> Layer[]` {#depth}

The layers at one depth, on every output. Any other depth raises an error.

```lua
local has_overlay = #wm.layers:depth("overlay") > 0
```

### `wm.layers:on_output(name: string) -> Layer[]` {#on_output}

The layers on the output called `name`. An unknown name gives an empty table.

```lua
local layers_here = wm.layers:on_output(output.name)
```

### `wm.layers:under(point: Point) -> Layer?` {#under}

The layer at `point`, in global coordinates, looking from the front: `overlay` first, then `top`, `bottom` and `background`. nil when no layer is there. Windows are not considered, so a layer under a window still counts; use `wm.input:target_under` for what the pointer would hit.

```lua
local under_pointer = wm.layers:under(pointer:position())
```

### `wm.layers:on(event: "new_layer", fn: function) -> function` {#on}

Listens for [`new_layer`](#new_layer), the only event here; the others are on each layer. Any other name raises an error. The returned function stops listening.

## Events

Listen with `wm.layers:on(name, fn)`, which returns a function that stops listening.

### `"new_layer" (layer: Layer)` {#new_layer}

A client created a layer surface. It has no content and no size yet; wait for [`first_content`](./Layer#first_content) for those.

After a reload it fires once for each layer that already exists, so per-layer listeners only need adding here. `test/arrange.lua` re-tiles an output whenever a layer on it appears, changes or goes:

```lua
wm.layers:on("new_layer", function(layer)
	local function refresh()
		print("layers changed on", layer.output and layer.output.name)
	end
	layer:on("first_content", refresh)
	layer:on("changed", refresh)
	layer:on("closed", refresh)
end)
```
