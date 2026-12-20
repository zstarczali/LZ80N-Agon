## Palettes

Changing colours without drawing anything again.

### `palette(layer, index, colour)`

Gives the colour number `index` another colour, made by `rgb`.

| Parameter | Meaning |
|-----------|---------|
| `layer` | `PAL_LAYER2`: the Agon has one palette for everything |
| `index` | 0 to 63 |
| `colour` | the new colour, from `rgb` |

```lua
fill_rect(50, 50, 100, 60, rgb(2, 0, 0))     -- this is the entry 16
byte phase = 0
while not key(KEY_SPACE) do
    vsync()
    palette(PAL_LAYER2, 16, rgb(phase / 8, 0, 3))   -- the box changes colour
    phase = (phase + 1) & 63
end
```

* Everything drawn with that number changes at once: for flashes, fades, flowing water.
* The entry of a colour is `(c & 0xC0) >> 2 | (c & 0x18) >> 1 | c & 3`.

See also: `palette9`, `rgb`, `PAL_LAYER2`

### `palette9(layer, index, colour)`

The same with a 9-bit colour from `rgb9`, which has 8 steps of blue too.

```lua
palette9(PAL_LAYER2, 20, rgb9(1, 2, 5))
```

* The VDP shows 4 steps of each, so on the Agon `palette` does as well.

See also: `rgb9`, `palette`

### `rgb9(r, g, b) -> word`

A 9-bit colour for `palette9`: red, green and blue from 0 to 7.

```lua
print(rgb9(7, 7, 7), rgb9(0, 0, 1))     --> 511 1
```

See also: `palette9`, `rgb`

### `palette_select(layer, second)`

Accepted and does nothing: the Agon has one palette.

```lua
palette_select(PAL_LAYER2, false)
```

See also: `palette`

### Palette names

| Name | Meaning |
|------|---------|
| `PAL_LAYER2` | the picture |
| `PAL_SPRITES` | the sprites |
| `PAL_TEXT` | the text |
| `PAL_ULA` | the ULA screen |
| `PAL_LAYER2_2` | the second palette of the picture |
| `PAL_SPRITES_2` | the second palette of the sprites |
| `PAL_TEXT_2` | the second palette of the text |
| `PAL_ULA_2` | the second palette of the ULA screen |

* On the Agon all of them mean the same palette.

See also: `palette`, `palette_select`
