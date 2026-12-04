# Class `MouseButtonSet`

The buttons held on a pointer, from [`pointer.buttons`](./Pointer#buttons). A [`Set<MouseButton>`](./Set).

```lua
if pointer.buttons:has(Button.Left) then print("dragging") end
if pointer.buttons.Right then print("right held") end
```

## Properties

### `buttons.Left: boolean` <Badge type="info" text="read only" /> {#Left}

Also `Right`, `Middle`, `Back` and `Forward`.

## Methods

`buttons:has(button)` takes a `Button.*` value or a Linux input code. [`buttons:to_list()`](./Set#to_list) gives [`MouseButton`](./MouseButton)s, in the order they were pressed.
