# Font

A table. Fields left out take the default.

- `family: string?`: a font family name, or `"sans-serif"`, `"serif"` or `"monospace"`. The default is `"sans-serif"`. Characters the family does not have come from other installed fonts
- `file: string?`: the path of a font file; used instead of `family`. A path that is not a font is an error when the text is drawn, and nothing is drawn
- `size: number?`: above 0, at most 1024, the default is 14. In logical pixels
- `weight: integer?`: 1 to 1000, the default is 400
