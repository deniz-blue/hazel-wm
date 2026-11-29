# Seat

- `seat.name: string`
- `seat.clipboard: SeatClipboard`
- `seat:pointer() -> Pointer?`
- `seat:keyboard() -> Keyboard?`
- `seat:focused() -> Window|Layer|nil`: what this seat's keyboard is focused on
- `seat:focus(target: Window|Layer|nil) -> nil`: nil clears this seat's keyboard focus. Each seat has its own focus, so several windows can be focused at once; a hidden window cannot be focused
