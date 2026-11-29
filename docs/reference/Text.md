# Text

- `Text.measure(text: string, font: Font, max_width: number?, options: { wrap: boolean? }?) -> TextMetrics`: lays `text` out the way a text drawable would, at scale 1, without drawing. Line breaks and tabs count as spaces, and text past 2048 characters is cut. With `max_width` the text is cut with an ellipsis ("…") until it fits, or with `wrap = true` broken into lines no wider than `max_width`: between words where it can, inside a word that is wider than `max_width` on its own
