# Class `SeatList`

The list of seats, `wm.input.seats`, sorted by name.

Implements: [`List<Seat>`](./List)

Hazel puts every input device on one seat named `seat0`, made when the first device appears. The config runs before any device is read, so on a fresh start the list is empty while the config runs. After a reload the seat is there.

## Methods

### `wm.input.seats:name(name: string) -> Seat?` {#name}

The seat with this name, or nil when there is none.

```lua
local main_seat = wm.input.seats:name("seat0")
if main_seat then main_seat:focus(window) end
```
