# SeatClipboard

`seat.clipboard`: the seat's CLIPBOARD selection, whoever owns it. Primary selection is not exposed.

- `seat.clipboard:current() -> ClipboardOffer?`
- `seat.clipboard:set(contents: table) -> nil`: the compositor owns this seat's clipboard with these contents, `{ [mime_type] = data }` with Lua strings as data. An empty table clears it

## SeatClipboard events

- `seat.clipboard:on("changed", function(offer: ClipboardOffer?) end)`: a new owner on that seat, or `nil` when its selection was cleared. Fires from the main loop, never inside a protocol request; `set` from the handler is fine. A `set` from Lua fires it too, with origin `"lua"`
