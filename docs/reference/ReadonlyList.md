# Interface `ReadonlyList<T>`

A list you read by index: [`List`](./List), and the compositor's live collections, such as `wm.windows`. A live collection kept in a local stays up to date.

Implemented by:

- <ReferenceIcon page="List" /> [`List`](./List)
- <ReferenceIcon page="WindowList" /> [`WindowList`](./WindowList)
- <ReferenceIcon page="OutputList" /> [`OutputList`](./OutputList)
- <ReferenceIcon page="LayerList" /> [`LayerList`](./LayerList)
- <ReferenceIcon page="SeatList" /> [`SeatList`](./SeatList)
- <ReferenceIcon page="InputDeviceList" /> [`InputDeviceList`](./InputDeviceList)
- <ReferenceIcon page="DrawableList" /> [`DrawableList`](./DrawableList)

```lua
for index, window in ipairs(wm.windows) do
	print(index, window.app_id)
end
```

## Methods

### `list:to_list() -> List<T>` {#to_list}

Every element in a new [List](./List), in the list's order. Use it to sort, or to keep what a live collection holds now.

- Changing the new List changes nothing else.
- It doesn't follow later changes.

```lua
local by_title = wm.windows:to_list()
table.sort(by_title, function(a, b) return (a.title or "") < (b.title or "") end)
```

### `list:find(fn: fun(item: T): boolean) -> T?` {#find}

The first element `fn` returns true for. nil when there is none.

```lua
local terminal = wm.windows:find(function(window) return window.app_id == "foot" end)
```

### `list:filter(fn: fun(item: T): boolean) -> List<T>` {#filter}

A new [List](./List) of the elements `fn` returns true for, in order.

```lua
local shown = wm.windows:filter(function(window) return window.box.visible end)
```

### `list:map(fn: fun(item: T): U) -> List<U>` {#map}

A new [List](./List) of what `fn` returns for each element, in order.

- A nil result is left out.

```lua
print(table.concat(wm.outputs:map(function(output) return output.name end), ", "))
```

## Operators

### `list[index: integer] -> T?` {#index}

The element at `index`, counting from 1. `ipairs(list)` goes over the list this way.

- nil when out of range, including 0 and negative indexes.
- Setting an index of a live collection fails, and so does `table.insert(wm.windows, x)`.

### `#list -> integer` {#length}

The number of elements right now.
