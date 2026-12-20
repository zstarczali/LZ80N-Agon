## Text on the screen

Printing, the print position and the 16 text colours.

A program without graphics prints in the screen mode MOS is in (usually 60 rows of 80 characters). A program with graphics has 30 rows of 40 characters, or of 80 in the 640 pixel mode.

### `print(a, b, ...)`

Prints values with a space between them, then goes to a new line.

```lua
byte lives = 3
print("Lives:", lives)          --> Lives: 3
print(1.5, -7, true, "ok")      --> 1.5 -7 true ok
```

* It takes numbers, `bool` values and texts, any number of them. `print("")` prints an empty line.
* Each value is calculated in its own type: with `byte m = 20`, `print(m * 13)` shows 4. Write `word(m) * 13` for 260.
* A long line goes on in the next row. At the bottom the text scrolls up.
* It shows the characters 32 to 126; there are no accented letters.

See also: `write`, `at`, `ink`, `str`

### `write(a, b, ...)`

Prints values without spaces between them, and stays in the line.

```lua
write("Score ")
write(120, "/", 500)
print("!")                      --> Score 120/500!
```

* A shorter number leaves the end of a longer one on the screen. Write a space after it: `write(hp, " ")`.

See also: `print`, `at`

### `at(row, col)`

Sets where the next `print` or `write` starts.

| Parameter | Meaning |
|-----------|---------|
| `row` | from the top, 0 is the first |
| `col` | from the left, 0 is the first |

```lua
cls()
at(10, 12)
ink(BRIGHT_YELLOW)
write("GAME OVER")
```

* The **row comes first**, unlike the `x, y` of the drawing functions.
* A character is 8 x 8 pixels. The graphics modes have 30 rows, `L2_200` has 25.

See also: `write`, `cls`

### `ink(c)`

Sets the colour of the text printed from now on, 0 to 15.

```lua
for c = 1, 15 do
    ink(c)
    write("colour ", c, " ")
end
ink(WHITE)
```

* Text already on the screen keeps its colour.
* The numbers have names: see the table of colours below.

See also: `print`, `border`, `BLACK`

### `cls()`

Clears the text and puts the print position to the top left corner.

```lua
cls()
print("a clean screen")
```

* It clears the whole screen, the picture of a graphics mode too.

See also: `at`, `layer2_clear`

### `border(c)`

Does nothing on the Agon, which has no border colour. It is accepted so that programs of other machines compile.

```lua
border(BLUE)
print("hello")
```

See also: `ink`, `BLACK`

### Text colours

| Name | Value |
|------|-------|
| `BLACK` | 0 |
| `BLUE` | 1 |
| `RED` | 2 |
| `MAGENTA` | 3 |
| `GREEN` | 4 |
| `CYAN` | 5 |
| `YELLOW` | 6 |
| `WHITE` | 7 |
| `BRIGHT_BLACK` | 8, dark grey |
| `BRIGHT_BLUE` | 9 |
| `BRIGHT_RED` | 10 |
| `BRIGHT_MAGENTA` | 11 |
| `BRIGHT_GREEN` | 12 |
| `BRIGHT_CYAN` | 13 |
| `BRIGHT_YELLOW` | 14 |
| `BRIGHT_WHITE` | 15 |

* These are for `ink`. The drawing functions take an 8-bit colour from `rgb` instead.

See also: `ink`, `rgb`
