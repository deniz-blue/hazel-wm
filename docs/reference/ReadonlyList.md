# Interface `ReadonlyList<T>`

One of the compositor's live collections, such as `wm.windows`. A list kept in a local stays up to date.

Implemented by:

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

### `list:all() -> T[]` {#all}

Every element, in a new plain table, in the list's order. Use it to sort, or to keep what the list holds now.

- Changing the table changes nothing else.
- The table doesn't follow later changes.

```lua
local by_title = wm.windows:all()
table.sort(by_title, function(a, b) return (a.title or "") < (b.title or "") end)
```

## Operators

### `list[index: integer] -> T?` {#index}

The element at `index`, counting from 1. `ipairs(list)` goes over the list this way.

- nil when out of range, including 0 and negative indexes.
- A list can't be assigned to, and `table.insert(list, x)` fails.

### `#list -> integer` {#length}

The number of elements right now.
