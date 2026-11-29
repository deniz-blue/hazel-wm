# Class `ClipboardOffer`

One thing put on a seat's clipboard, from [`seat.clipboard:current()`](./SeatClipboard#current) or the [`changed`](./SeatClipboard#changed) event.

An offer stays the same thing after the clipboard moves on: [`is_current`](#is_current) turns false, and reading it fails.

This keeps the last 20 texts copied in clients, newest first:

```lua
local clipboard_history = {}

local function offers_type(offer, wanted_type)
	for _, mime_type in ipairs(offer:mime_types()) do
		if mime_type == wanted_type then return true end
	end
	return false
end

seat.clipboard:on("changed", function(offer)
	if not offer or offer.origin ~= "wayland" then return end
	if not offers_type(offer, "text/plain;charset=utf-8") then return end
	offer:read("text/plain;charset=utf-8", 64 * 1024, function(text)
		if not text then return end
		table.insert(clipboard_history, 1, text)
		clipboard_history[21] = nil
	end)
end)
```

## Properties

### `offer.origin: "wayland" | "lua"` <Badge type="info" text="read only" /> {#origin}

`"wayland"` when a client copied it, `"lua"` when it came from [`seat.clipboard:set`](./SeatClipboard#set).

### `offer.seat: Seat?` <Badge type="info" text="read only" /> {#seat}

The seat whose clipboard it is on, or nil when that seat is gone.

## Methods

### `offer:mime_types() -> string[]` {#mime_types}

The types the data is offered in, such as `text/plain;charset=utf-8` or `image/png`, in a new table. For an offer from Lua they are sorted.

### `offer:is_current() -> boolean` {#is_current}

Whether this offer is still what is on its seat's clipboard.

### `offer:read(mime_type: string, max_bytes: integer, callback: function(data: string?, err: string?)) -> nil` {#read}

Asks for the data in one of the offered types. `callback` always runs later, from the main loop, never before `read` returns, with the data as a Lua string or with `err`.

`err` is set when:

- the type is not one of the offered ones;
- the data is longer than `max_bytes`;
- the offer is not current any more, or the clipboard changed before the data arrived.

The data of a client's offer comes from that client, so it can take a moment. The data of a Lua offer is already in Hazel.
