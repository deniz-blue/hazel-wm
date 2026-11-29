# Interface `List<T>`

A generic list interface for the compositor's live collections. A list is not a table: `list[1]` and `#list` raise an error that points to `:get` and `:count`, and `table.insert(list, x)` fails too.

Implementers: [WindowList](./WindowList), [OutputList](./OutputList), [LayerList](./LayerList), [SeatList](./SeatList), [DrawableList](./DrawableList)

A list reads the compositor's state each time it is called, so one kept in a local stays current:

```lua
local windows = wm.windows
for index = 1, windows:count() do
	local listed = windows:get(index)
	print(index, listed.app_id)
end
```

## Methods

### `list:get(index: integer) -> T?` {#get}

Get an element of the list by its 1-based index. Returns nil when out of range, including for 0 and negative indexes.

The order is the list's own; each list's page says what it is. Windows, for one, come bottom of the stack first.

### `list:all() -> T[]` {#all}

Every element, in a new plain table, in the same order as `get`. Changing the table changes nothing else, and it does not follow later changes. Use it to loop with `ipairs` or to sort.

```lua
local by_title = wm.windows:all()
table.sort(by_title, function(a, b) return (a.title or "") < (b.title or "") end)
```

### `list:count() -> integer` {#count}

The number of elements right now.
