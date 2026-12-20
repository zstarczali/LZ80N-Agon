## Drawing

Pixels, lines and shapes on the screen.

A colour is a `byte` made by `rgb`; the VDP shows 64 different ones. The picture is 256 x 192 pixels in the middle of the screen, or 320 x 240, 640 x 240 and 320 x 200 after `layer2_mode`. Pixel 0, 0 is the top left corner. A program that names a drawing function starts in the graphics mode.

### `rgb(r, g, b) -> byte`

Makes a colour from red, green and blue.

| Parameter | Meaning |
|-----------|---------|
| `r`, `g` | 0 to 7 |
| `b` | 0 to 3 |

```lua
const ORANGE = 0xF0
byte sky = rgb(1, 3, 3)
print(sky, rgb(7, 7, 3), rgb(7, 4, 0) == ORANGE)    --> 47 255 true
```

* The bits are `RRRGGGBB`, so a colour can be written as a number too.
* The VDP has 4 steps of each colour: `r` and `g` of 0-1, 2-3, 4-5 and 6-7 look the same.
* `0xE3` (bright pink) is `TRANSPARENT`.

See also: `palette`, `rgb9`, `TRANSPARENT`

### `plot(x, y, c)`

Draws one pixel.

```lua
layer2_clear(0)
for i = 1, 200 do
    plot(random(256), byte(random(192)), byte(random(255)) + 1)
end
```

* Every pixel is a command for the VDP: a line or a rectangle is much faster than many pixels.

See also: `point`, `hline`, `fill_rect`

### `point(x, y) -> byte`

The colour of a pixel.

```lua
layer2_clear(0)
plot(10, 20, 0xFF)
print(point(10, 20), point(11, 20))     --> 255 0
```

* The program asks the VDP and waits for the answer, so it is slow: keep a map of the level in an array and test that.

See also: `plot`

### `hline(x, y, len, c)`, `vline(x, y, len, c)`

A horizontal line to the right, and a vertical line downwards, `len` pixels long.

```lua
hline(0, 96, 256, rgb(7, 0, 0))
vline(128, 0, 192, rgb(0, 7, 0))
```

* Both are faster than `line`.

See also: `line`, `rect`

### `line(x0, y0, x1, y1, c)`

A line from (`x0`, `y0`) to (`x1`, `y1`), both ends included.

```lua
for i = 0, 15 do
    line(0, 0, word(i) * 17, 191, rgb(i / 2, 7, 1))
end
```

See also: `hline`, `triangle`

### `rect(x, y, w, h, c)`, `fill_rect(x, y, w, h, c)`

The outline of a rectangle, and a filled one. (`x`, `y`) is its top left corner, `w` and `h` its size.

```lua
byte hp = 70
rect(20, 10, 104, 12, 0xFF)                     -- a bar for the energy
fill_rect(22, 12, hp, 8, rgb(7, 1, 0))
fill_rect(22 + word(hp), 12, 100 - hp, 8, 0)
```

* The coordinates have no sign: a rectangle cannot start left of the screen or above it.

See also: `layer2_clear`, `hline`

### `circle(x, y, r, c)`, `fill_circle(x, y, r, c)`

A circle with its middle at (`x`, `y`) and the radius `r` (0 to 255): the outline, and filled.

```lua
fill_circle(128, 96, 40, rgb(7, 6, 0))
circle(128, 96, 44, 0xFF)
circle(-10, 96, 30, rgb(0, 7, 3))       -- partly off the screen
```

* It may hang off any edge of the screen: `x` and `y` are `sword`.
* In the 640 pixel mode a pixel is half as wide: use `ellipse` with twice the radius across.

See also: `ellipse`, `triangle`

### `ellipse(x, y, rx, ry, c)`, `fill_ellipse(x, y, rx, ry, c)`

An ellipse with the radius `rx` across and `ry` down: the outline, and filled.

```lua
fill_ellipse(128, 150, 60, 12, rgb(1, 1, 1))    -- a shadow
```

See also: `circle`

### `triangle(x0, y0, x1, y1, x2, y2, c)`

The outline of a triangle.

```lua
triangle(128, 20, 60, 160, 196, 160, 0xFF)
```

See also: `fill_triangle`, `line`

### `fill_triangle(x0, y0, x1, y1, x2, y2, c)`

A filled triangle, the corners in any order. They may be off the screen.

```lua
fill_triangle(128, 20, 60, 160, 196, 160, rgb(0, 5, 2))
```

See also: `triangle`

### `layer2_clear(c)`

Fills the picture with one colour.

```lua
layer2_clear(rgb(0, 1, 2))
```

See also: `cls`, `fill_rect`, `layer2_scroll`

### `layer2_flip()`

Shows the picture drawn so far, and goes on drawing into a second, hidden one. So nobody sees the drawing itself, and nothing flickers.

```lua
byte x = 0
while not key(KEY_SPACE) do
    layer2_clear(0)
    fill_circle(x, 96, 12, rgb(7, 3, 0))
    x += 2
    layer2_flip()
end
```

* The hidden picture is the one before the last: draw everything in every round, or clear first.
* The swap waits for the next frame. A program with `layer2_flip` uses the double-buffered version of its screen mode; `L2_640` has none, and draws straight onto the screen.
* Call it **before** `vsync()`, not right after it: see `vdu_batch` for the fastest loop.

See also: `vsync`, `vdu_batch`, `vdp_sync`

### `layer2_mode(m)`

Changes the size of the picture.

| Mode | Size |
|------|------|
| `L2_256` | 256 x 192 in the middle of 320 x 240 (the default) |
| `L2_320` | 320 x 240 |
| `L2_640` | 640 x 240, no double buffering |
| `L2_200` | 320 x 200, 70 frames a second, 25 rows of text |

```lua
layer2_mode(L2_320)
fill_rect(0, 0, layer2_width(), 20, rgb(0, 0, 2))
print(layer2_width())           --> 320
```

* Every drawing function works in every mode; shapes are clipped to the size.
* Changing the mode of a picture on the screen: draw everything again afterwards.

See also: `layer2_width`, `palette`

### `layer2_width() -> word`, `layer2_height() -> word`

The size of the picture in the mode of now: 256, 320 or 640, and 192, 240 or 200.

```lua
word middle = layer2_width() / 2
print(middle, layer2_height())      --> 128 192
```

See also: `layer2_mode`

### `layer2_visible(on)`

Accepted and does nothing: the screen of the Agon is always shown.

```lua
layer2_visible(true)
```

See also: `layer2_clear`

### `layer2_scroll(dx, dy)`

Moves the whole picture `dx` pixels to the right (left when negative) and `dy` down (up). The VDP moves it, which is much faster than drawing it again.

```lua
while not key(KEY_SPACE) do
    layer2_scroll(-2, 0)
    vline(254, 0, 192, byte(random(256)))           -- what comes in
    vline(255, 0, 192, byte(random(256)))
    vsync()
end
```

* The strip that comes in has the colour of the last `layer2_clear`.
* `dx` and `dy` are -128 to 127. Text on the screen moves too.
* With `layer2_flip` only the hidden picture moves.

See also: `band_scroll`, `draw_image_part`

### `band_scroll(y, h, dx)`

Moves only the rows `y` to `y + h - 1`, `dx` pixels to the right (left when negative). Several bands with different speeds make a landscape with depth.

```lua
layer2_mode(L2_320)
while not key(KEY_SPACE) do
    band_scroll(40, 40, -1)                         -- far hills: slow
    band_scroll(80, 60, -3)                         -- near trees: fast
    vsync()
end
```

* Then draw only the strip that came in. `examples/christmas.lz80n` moves five bands this way.

See also: `layer2_scroll`, `draw_image_part`

### `vdu_batch(on)`, `vdu_flush()`

`vdu_batch(true)` collects the drawing commands and sends them to the VDP in one piece, which it carries out about 2.5 times faster. `vdu_flush()` sends what is collected so far.

```lua
vdu_batch(true)
vdp_sync(false)
byte x = 0
while not key(KEY_SPACE) do
    layer2_clear(0)
    fill_rect(x, 80, 24, 24, rgb(7, 2, 0))
    x += 2
    layer2_flip()           -- the commands and the swap go together
    vsync()
end
```

* They are sent by `layer2_flip()`, `vsync()`, `vdu_flush()`, and when 2 KB have come together.
* This is the loop of a fast game: send the sprites' moves before `layer2_flip()` too.

See also: `vdp_sync`, `layer2_flip`

### `vdp_sync(on)`

With `false`, `vsync()` waits for the frame only, not for the VDP to finish drawing. The program makes the next picture while the VDP draws this one. `true` is the default.

```lua
vdp_sync(false)
fill_rect(0, 0, 50, 50, 0xFF)
vsync()
```

See also: `vdu_batch`, `vsync`

### Drawing constants

| Name | Meaning |
|------|---------|
| `TRANSPARENT` | `0xE3`, drawn as black; transparent in `.spr` files |
| `L2_256` | 256 x 192 for `layer2_mode` |
| `L2_320` | 320 x 240 |
| `L2_640` | 640 x 240 |
| `L2_200` | 320 x 200 |

See also: `layer2_mode`, `rgb`
