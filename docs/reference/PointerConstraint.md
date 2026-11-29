# PointerConstraint

- `constraint:alive() -> boolean`
- `constraint:kind() -> "locked"|"confined"?`: nil once the client destroyed it
- `constraint:is_active() -> boolean`
- `constraint:activate() -> nil`
- `constraint:deactivate() -> nil`
- `constraint:pointer() -> Pointer`
- `constraint:window() -> Window?`
