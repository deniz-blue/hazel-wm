# ClipboardOffer

- `offer.origin: "wayland"|"lua"`
- `offer.seat: Seat?`: nil when the seat is gone
- `offer:mime_types() -> string[]`
- `offer:is_current() -> boolean`
- `offer:read(mime_type: string, max_bytes: integer, callback: function(data: string?, err: string?)) -> nil`: always answers later, from the main loop. `err` is set when the type is not offered, the data is over `max_bytes`, or the clipboard changed before the data arrived
