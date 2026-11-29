# Class `SeatClipboard`

A seat's clipboard, `seat.clipboard`: the CLIPBOARD selection, whoever owns it. The primary selection (middle-click paste) is not exposed.

Lua can read what a client copied, and can put text or any other data on the clipboard for clients to paste:

```lua
seat.clipboard:set({ ["text/plain;charset=utf-8"] = "copied by the config", ["text/plain"] = "copied by the config" })

local current_offer = seat.clipboard:current()
local offered_types = current_offer:mime_types()
```

## Methods

### `seat.clipboard:current() -> ClipboardOffer?` {#current}

What is on the clipboard now, or nil when it is empty. The offer only lists the mime types. Read the data with [`offer:read`](./ClipboardOffer#read).

### `seat.clipboard:set(contents: table) -> nil` {#set}

Hazel takes over this seat's clipboard and holds `contents`, `{ [mime_type] = data }` with Lua strings as data. Clients that paste get the data straight from Hazel, and it stays after the client that copied before has closed.

An empty table clears the clipboard. An empty mime type raises an error. Put text under both `text/plain;charset=utf-8` and `text/plain`, because clients differ in which one they ask for.

`set` fires [`changed`](#changed) too, later, with an offer whose `origin` is `"lua"`.

## Events

Listen with `seat.clipboard:on(name, fn)`. It returns a function that stops listening. `changed` is the only event, and any other name raises an error.

### `"changed" (offer: ClipboardOffer?)` {#changed}

Something new is on this seat's clipboard, or `offer` is nil when it was cleared. It fires from the main loop, never inside a client's request, so calling `set` from the handler is fine.

A copy in a client gives an offer with origin `"wayland"`, and `seat.clipboard:set` one with origin `"lua"`.

```lua
seat.clipboard:on("changed", function(offer)
	if offer == nil then return end
	local copied_by = offer.origin
	local type_count = #offer:mime_types()
end)
```
