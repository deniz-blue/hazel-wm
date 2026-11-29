# Animated values

Window properties take a plain value or an animated one. A plain value is one that never moves. Values are numbers, Points, Sizes, Rects and colours (`"#rrggbb"` or `"#rrggbbaa"`); a table with `x` and `y` is a Point, one with `width` and `height` a Size, one with all four a Rect. Colours blend in OKLab.

An animation gets its start when it is first assigned to a property: the property's drawn value at that moment, and for a spring also the speed the property was moving at, so an interrupted animation carries on smoothly. Assigning the same value to a second property shares its motion. Inside `Anim.mix`, `a` and `b` start from the property too, and an animated `t` starts from 0. Before it is assigned, a value reads as its target.

The compositor samples every value once per output frame, from the frame clock. `now()` and `settled()` read the same clock, so they give the same answer through a whole frame.

- `Anim.spring(to, options: { stiffness: number?, damping_ratio: number? }?) -> Animated`: `stiffness` defaults to 400, `damping_ratio` to 1 (no overshoot; below 1 bounces). Both above 0. `to` is plain
- `Anim.tween(to, ms: number, easing: "linear"|"ease_in"|"ease_out"|"ease_in_out"?) -> Animated`: `easing` defaults to `"ease_out"`. `to` is plain
- `Anim.throttle(value, ms: number) -> Animated`: `value` held, changing at most every `ms`, and once more when it settles
- `Anim.delay(value, ms: number) -> Animated`: `value` holds still for `ms` after it is assigned, then starts
- `Anim.mix(a, b, t) -> Animated`: `a` blended toward `b` by `t`, a number that is not clamped. `a` and `b` are the same kind
- `animated:now() -> value`: sampled at the current frame
- `animated:target() -> value`: where it ends; for a mix, the mix of the targets
- `animated:settled() -> boolean`
- arithmetic on animated values (`+`, `*`) is not there
