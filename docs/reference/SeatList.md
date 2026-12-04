# Class `SeatList`

Every seat, sorted by name, as `wm.input.seats`.

Implements: <ReferenceIcon page="ReadonlyList" /> [`ReadonlyList<Seat>`](./ReadonlyList)

- Devices start on `seat0`, made when the first device appears. [`device:set_seat`](./InputDevice#set_seat) makes more.
- Empty while the config first runs. After a reload the seats are there.

## Methods

### `wm.input.seats:default() -> Seat?` {#default}

`seat0`, the seat devices go to unless [`device:set_seat`](./InputDevice#set_seat) moves them.

- nil until it exists, and once every device has moved off it.

```lua
local seat = wm.input.seats:default()
if seat then seat:focus(window) end
```

### `wm.input.seats:name(name: string) -> Seat?` {#name}

The seat with this name.

- nil when there is none.

```lua
local gaming_seat = wm.input.seats:name("gaming")
if gaming_seat then gaming_seat:focus(window) end
```
