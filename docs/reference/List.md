# Class `List<T>` <Badge type="tip" text="storable in data" />

A plain Lua table, numbered from 1, with [ReadonlyList](./ReadonlyList)'s methods.

Implements: <ReferenceIcon page="ReadonlyList" /> [`ReadonlyList<T>`](./ReadonlyList)

- It can be changed like any table: `list[i] = x`, `table.insert`, `table.remove`, `table.sort`.
- Kept in [data](./DataOwner#data), it is still a List after a reload.

## Constructors

### `List(items: T[]?) -> List<T>` {#new}

Makes the table `items` a List and returns that same table. Without `items`, a new empty List.

- It replaces any metatable `items` had.

```lua
wm.data.launched = wm.data.launched or List()
table.insert(wm.data.launched, "foot")
local foot = wm.data.launched:find(function(app) return app == "foot" end)
```
