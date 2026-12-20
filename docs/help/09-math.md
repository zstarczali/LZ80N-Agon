## Math functions

Absolute value, limits, roots, angles and rounding.

### `abs(x)`

The value without its sign. The type stays the same.

```lua
sword d = 30 - 75
print(abs(d), abs(-1.5))        --> 45 1.5
```

* The difference of two bytes wraps around. For a distance use signed numbers: `abs(sword(a) - sword(b))`.

See also: `min`, `max`

### `min(a, b)`, `max(a, b)`

The smaller and the larger of two numbers.

```lua
byte hp = 250
print(min(word(hp) + 20, 255), max(3, 8))       --> 255 8
```

* Both numbers are brought to a common type first.

See also: `clamp`, `abs`

### `clamp(x, lo, hi)`

Keeps `x` between two limits: `lo` when it is below, `hi` when it is above.

```lua
sword x = 340
x = clamp(x, 0, 240)
print(x, clamp(-5, 0, 9))       --> 240 0
```

See also: `min`, `max`

### `sqrt(x)`

The square root, rounded down. Of a whole number the result is a `byte`, of a `fixed` a `fixed`.

```lua
sword dx = 30
sword dy = 40
print(sqrt(word(dx * dx + dy * dy)))    --> 50
print(sqrt(2.25))                       --> 1.5
```

* The sum of the squares must fit in a `word`: up to about 180 pixels in both directions. To see only which of two things is nearer, compare the squares and leave the root out.

See also: `atan2`, `abs`

### `sin(a) -> fixed`, `cos(a) -> fixed`

Sine and cosine of an angle, from -1 to 1. The angle is a `byte`: a full turn is 256 units.

| Degrees | 0 | 45 | 90 | 180 | 270 |
|---------|---|----|----|-----|-----|
| Angle | 0 | 32 | 64 | 128 | 192 |

```lua
byte a = 64
print(sin(a), cos(a), sin(192))         --> 1 0 -1
sword x = 100 + sword(cos(32) * 60)     -- 60 steps away at 45 degrees
print(x)                                --> 142
```

* An angle wraps around by itself: `a += 3` goes round for ever.
* On the screen `y` grows downwards, so growing angles turn clockwise.
* They are read from a table (about 0.6 KB, only in programs that use them): fast.

See also: `atan2`, `fixed`

### `atan2(y, x) -> byte`

The direction of the vector (`x`, `y`) as an angle: 0 is right, 64 is down on the screen, 128 left, 192 up.

```lua
sword px = 100                          -- the player
sword ex = 40                           -- an enemy
byte a = atan2(0, px - ex)
print(a, atan2(10, 0), atan2(0, -10))   --> 0 64 128
```

* `y` comes first. The parameters are `sword` or `fixed`.
* `x += cos(a) * speed` and `y += sin(a) * speed` then move that way.

See also: `sin`, `sqrt`

### `round(f) -> sword`

The nearest whole number of a `fixed`.

```lua
print(round(2.5), round(2.25), round(-1.75))    --> 3 2 -2
```

* `sword(f)` rounds down instead.

See also: `fixed`, `abs`
