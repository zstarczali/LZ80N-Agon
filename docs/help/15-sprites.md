## Sprites

Small pictures that move over the screen without being drawn into it.

To show one: declare its patterns (`asset`), load them (`sprite_load`), turn the sprites on (`sprites_visible`), then give it a place and a pattern.

```lua
asset sheet = "assets/sprites.png"
sprite_load(0, sheet)
sprites_visible(true, false)
sprite[0].position(152, 120)
sprite[0].show(0)
vsync()
```

### `sprite[n]`

The sprite number `n`, 0 to 127: an object with fields and methods.

| Field | Meaning |
|-------|---------|
| `x`, `y` | the place (word, 0 to 511; 448 to 511 are -64 to -1). In `L2_256` the picture starts at 32, 32, in the other modes 0, 0 is the corner of the screen |
| `pattern` | the number of its picture |
| `visible` | shown or not |
| `mirror_x`, `mirror_y` | mirrored left-right, upside down |
| `rotate` | turned by 90 degrees |
| `scale` | 0 to 3: 1, 2, 4 or 8 times as big |
| `id` | its number; read only |

| Method | Meaning |
|--------|---------|
| `position(x, y)` | move it |
| `show(p)` | show it with the pattern `p` |
| `hide()` | hide it |
| `update()` | send the fields that were changed |
| `overlaps(other)` | is it over another sprite? |
| `compose(cols, rows)` | a big sprite of several |
| `attach(dx, dy, p)` | a part of the sprite before it |

```lua
asset sheet = "assets/sprites.png"
sprite_load(0, sheet)
sprites_visible(true, false)
sprite[3].x = 100
sprite[3].y = 90
sprite[3].scale = 1
sprite[3].mirror_x = true
sprite[3].visible = true
sprite[3].update()              -- the fields take effect now
print(sprite[3].x, sprite[3].id)    --> 100 3
```

* Changing a field shows nothing until `update()`. The methods `position`, `show` and `hide` send it by themselves.
* The changes are seen at the next `vsync()`. Only what changed is sent, so a sprite that stays costs nothing.

See also: `sprite_load`, `overlaps`, `sprites_visible`

### `position(x, y)`, `show(pattern)`, `hide()`, `update()`

Methods of a sprite.

```lua
asset sheet = "assets/sprites.png"
sprite_load(0, sheet)
sprites_visible(true, false)
byte step = 0
word x = 32
while not key(KEY_SPACE) do
    vsync()
    x += 1
    if x > 288 then x = 32 end
    step += 1
    sprite[0].position(x, 120)
    sprite[0].show(step / 8 % 2)        -- two pictures in turn
end
sprite[0].hide()
```

See also: `sprite`, `overlaps`

### `compose(cols, rows)`

Makes one big sprite: this one and the next `cols * rows - 1` sprites. Then use only the first: the others go with it.

```lua
sprites_visible(true, false)
sprite[0].compose(3, 2)             -- sprites 0 to 5: 48 x 32 pixels
sprite[0].position(100, 80)         -- the corner of the whole picture
sprite[0].show(0)                   -- patterns 0 to 5
sprite[0].mirror_x = true
sprite[0].update()                  -- all of it is mirrored
print(sprite[0].cols, sprite[0].rows)    --> 3 2
```

* The patterns follow each other row by row, as in a PNG just as wide as the big sprite. `show(6)` shows the next picture of 6 patterns.
* Every part is a sprite for the VDP: a big sprite that is never mirrored, turned or scaled is cheaper with `sprite_picture`.
* `scale`, `rotate`, `hide` and `overlaps` work on the whole too.
* `compose(1, 1)` makes an ordinary sprite again.

See also: `attach`, `sprite_picture`

### `attach(dx, dy, pattern)`

Makes the sprite a part of the one before it, at any place: `dx`, `dy` are -128 to 127 pixels from it.

```lua
sprites_visible(true, false)
sprite[0].position(100, 80)
sprite[0].show(0)
sprite[1].attach(0, -16, 1)         -- on top of sprite 0
sprite[0].position(120, 80)         -- both move
```

* The pattern is added to the pattern of the first sprite.
* It belongs to the nearest sprite before it that is not attached itself: number the parts right after it.

See also: `compose`

### `overlaps(other) -> bool`

`sprite[a].overlaps(sprite[b])`: do the squares of the two sprites touch? Transparent pixels count too.

```lua
for i = 0, 1 do
    sprite[i].position(100 + word(i) * 10, 100)
    sprite[i].show(0)
end
print(sprite[0].overlaps(sprite[1]))    --> true
sprite[1].position(140, 100)
print(sprite[0].overlaps(sprite[1]))    --> false
```

* The square is 16 pixels wide, or 32, 64, 128 with `scale`. A hidden sprite touches nothing.
* For a smaller area compare the coordinates yourself: see the collision in the recipes.

See also: `sprite_collision`, `sprite`

### `sprite_load(first, asset)`

Loads the patterns of a sheet, starting at the pattern number `first`.

```lua
asset sheet = "assets/sprites.png"
sprite_load(0, sheet)
sprites_visible(true, false)
```

* The PNG is cut into 16 x 16 pieces, from left to right and from top to bottom. Its sizes must be multiples of 16. There is place for 64 patterns.
* Transparent pixels of the PNG stay transparent.

See also: `asset`, `sprite`

### `sprite_picture(p, img)`

Makes a whole picture the pattern `p` (0 to 63): one sprite of any size up to 255 x 255.

```lua
asset ship = image("assets/badge.png")
sprite_picture(0, ship)
sprites_visible(true, false)
sprite[1].position(60, 40)
sprite[1].show(0)
vsync()
```

* Better than a block of small sprites: it costs the VDP one sprite on every line.
* `mirror_x`, `mirror_y`, `rotate` and `scale` have no effect on it, and `overlaps` still looks at a 16 x 16 square.

See also: `sprite_load`, `image`

### `sprites_visible(on, over_border)`

Turns all sprites on or off. Off when a program starts.

| Parameter | Meaning |
|-----------|---------|
| `on` | `true`: show them |
| `over_border` | not used on the Agon |

```lua
sprites_visible(true, false)
```

See also: `sprite`, `sprites_hardware`

### `sprites_hardware(on)`

`true` (the default): hardware sprites, which the VDP puts on the picture while it sends it to the monitor; they cost no drawing. `false`: software sprites, drawn into the picture.

```lua
sprites_hardware(true)
sprites_visible(true, false)
```

* Hardware sprites need VDP 2.13.1 or newer; an older one uses software sprites by itself.
* Very many sprites on the same lines can make the picture shake.

See also: `sprites_visible`, `sprite_picture`

### `sprite_collision() -> bool`

Do the squares of any two visible sprites touch?

```lua
sprites_visible(true, false)
if sprite_collision() then
    for i = 1, 8 do
        if sprite[0].overlaps(sprite[i]) then sprite[i].hide() end
    end
end
```

* It does not say which two: find them with `overlaps`.

See also: `overlaps`

### `Sprite`

The type (class) of `sprite[n]`. Use it for a parameter that takes any sprite.

```lua
function jump(Sprite s, word dy)
    s.position(s.x, s.y - dy)
end
sprite[2].position(50, 100)
jump(sprite[2], 30)
print(sprite[2].y)              --> 70
```

See also: `sprite`, `class`
