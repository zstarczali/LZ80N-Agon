## Variables, constants, arrays

How to declare them, where they are visible and what they start with.

### Variables

The type, then the name, and a value if you like: `byte lives = 3`. Without a value a variable starts at 0 (`false`, `""`).

```lua
byte lives = 3
word score
sword dx = -2
lives -= 1
print(lives, score, dx)     --> 2 0 -2
```

* Outside functions a variable is **global**: every function sees it.
* Inside a function, an `if` or a loop it is **local**: it exists up to the `end` of that block, and starts again each time the block is entered.

See also: `var`, `const`, `far`

### `var`

Declares a variable that takes its type from the value.

```lua
var x = 1000            -- word
var name = "Bob"        -- string
var half = 0.5          -- fixed
print(x, name, half)    --> 1000 Bob 0.5
```

* Write the type when it matters: `var n = 5` is a `byte`, so it cannot count past 255.

See also: `byte`, `word`

### `const`

A name for a value known when compiling. It takes no memory.

```lua
const ROWS = 24
const CELLS = ROWS * 32
const GRAVITY = 0.25
const TITLE = "SPACE RACE"
byte map[CELLS]
print(TITLE, CELLS, GRAVITY)    --> SPACE RACE 768 0.25
```

* The value may be calculated from other constants.
* A whole constant takes the type of the place where it is used, and must fit into it.

See also: `var`, `asset`

### Arrays

Many values of one type under one name: `byte map[256]` has the elements `map[0]` to `map[255]`.

```lua
byte heights[] = {20, 45, 80}       -- the size comes from the list
word scores[10] = {500, 400}        -- the rest is 0
string menu[] = {"Start", "Quit"}
scores[2] = heights[1] * 3
print(scores[0], scores[2], scores[9], menu[1])     --> 500 135 0 Quit
```

* The size is a constant. The first index is 0.
* Indexes are **not checked** while the program runs: writing past the end changes other variables. A constant index is checked when compiling.
* The values of a list are constants. The list of a global array is part of the program and takes no time; a local array is filled again each time.
* A whole array cannot be assigned: use a loop or `dma_copy`.
* Structs: one list for each element, `Vec p[] = {{1, 2}, {3, 4}}`.

See also: `far`, `dma_copy`, `struct`

### Arrays with more dimensions

One size for each dimension, at most 4. `grid[y][x]` is row `y`, column `x`.

```lua
byte grid[3][4] = {{1, 2}, {5, 6, 7, 8}}
grid[2][3] = grid[1][0] + 1
byte sum = 0
for y = 0, 2 do
    for x = 0, 3 do sum += grid[y][x] end
end
print(sum)          --> 35
```

* Short rows are filled with zeros. One flat list works too, row after row.
* Only the first size may be left out: `byte t[][2] = {{1, 2}, {3, 4}}`.
* The elements are stored row by row. A fast inner loop goes along the last index.

See also: `far`, `addr`

### `far`, `noinit`

A `far` array lives outside the 64 KB data segment, in the rest of the Agon's memory: levels, maps and big tables.

```lua
far byte level[22][720]         -- 15840 bytes
far noinit byte buffer[30000]   -- not cleared at the start
level[3][700] = 7
level[3][700] += 1
buffer[29999] = level[3][700]
print(buffer[29999])            --> 8
```

* Declared at the top level, at most 64 KB for one array.
* Elements: numbers, `bool`, `string` and structs. The arrays go up to `$0AF000`, after the program.
* One element at a time: no `addr()`, no passing to a function, no whole row.
* A struct element is copied out and back (`Enemy e = enemies[i]`), or used field by field (`enemies[i].x += 1`).
* `noinit` after `far` leaves out the clearing at the start: the elements hold garbage until they are written. Such an array has no list of values.
* An access costs only a few cycles more than an ordinary array.

See also: `addr`, `file_read`
