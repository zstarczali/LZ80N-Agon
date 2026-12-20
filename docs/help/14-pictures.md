## Pictures and other assets

Files built into the program: pictures, sprite patterns, sounds and music.

### `asset`

`asset name = "file"` puts a file into the program when it is compiled.

| File | Becomes | Used by |
|------|---------|---------|
| `image("x.png")` | a picture | `draw_image` |
| `"x.png"` | 16 x 16 sprite patterns | `sprite_load` |
| `"x.spr"` | raw sprite patterns, 256 bytes each | `sprite_load` |
| `"x.wav"` | a sample | `sample_play` |
| `"x.pt3"` | music | `music_play` |

```lua
asset sheet = "assets/sprites.png"
asset ship = image("assets/badge.png")
asset boom = "assets/boom.wav"
print(image_width(ship) > 0)    --> true
```

* Declared at the top level. The path is relative to the source file.
* The file is needed only when compiling: the program contains it.
* Pictures, samples and music are kept after the program, outside the 64 KB data segment. Sprite patterns are in it.

See also: `image`, `sprite_load`, `sample_play`, `music_play`

### `image("file.png")`

In an `asset` declaration: the PNG is a picture, not a sheet of sprite patterns. Transparent pixels of the PNG are not drawn.

```lua
asset badge = image("assets/badge.png")
draw_image(badge, 40, 30)
```

* At most 256 pixels wide and 255 high.
* The colours become the nearest ones of the machine.
* Interlaced PNG files cannot be converted on the machine: save them without it.

See also: `asset`, `draw_image`

### `draw_image(img, x, y)`

Draws a picture with its top left corner at (`x`, `y`).

| Parameter | Meaning |
|-----------|---------|
| `img` | the name of the asset |
| `x`, `y` | `sword`: it may hang off the screen at any edge |

```lua
asset ship = image("assets/badge.png")
sword x = -20
while not key(KEY_SPACE) do
    layer2_clear(0)
    draw_image(ship, x, 80)
    x += 1
    if x > 256 then x = -20 end
    layer2_flip()
end
```

* The first use sends the picture to the VDP, which takes a moment; after that it is one short command. Draw every picture once behind a title screen.
* Pictures without transparent pixels are drawn 2 to 3 times faster.

See also: `draw_image_part`, `asset`, `image_width`

### `draw_image_part(img, x, y, sx, sy, w, h)`

Draws a rectangle of a picture: one tile of a sheet, one step of an animation.

| Parameter | Meaning |
|-----------|---------|
| `x`, `y` | where it goes on the screen |
| `sx`, `sy` | its top left corner in the picture |
| `w`, `h` | its size |

```lua
asset tiles = image("assets/tiles.png")         -- 16 x 16 tiles
const PER_ROW = image_width(tiles) / 16

function tile(byte n, sword x, sword y)
    draw_image_part(tiles, x, y, word(n % PER_ROW) * 16, word(n / PER_ROW) * 16, 16, 16)
end
for i = 0, 7 do tile(i, sword(i) * 16, 100) end
```

* The part is clipped to the picture and to the screen.

See also: `draw_image`, `image_width`

### `image_width(img)`, `image_height(img)`

The size of a picture, known when compiling: it can be used for a `const`.

```lua
asset badge = image("assets/badge.png")
const X = (256 - image_width(badge)) / 2        -- in the middle
draw_image(badge, X, 10)
```

See also: `draw_image`, `const`
