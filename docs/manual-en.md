# LZ80N Programmer's Manual

> The simplicity of Lua. The power of the eZ80.

LZ80N is a statically typed, Lua-inspired programming language for the
**Agon Light** and the **Agon Console8**. The compiler `lz80nc` translates
LZ80N source code into native eZ80 machine code and writes a MOS executable
(`.bin`) that runs directly on the Agon or in an emulator. There is no
interpreter, no virtual machine and no garbage collector: what you write
becomes eZ80 instructions.

This manual describes the language and its libraries as implemented in
version 1.10.2 (see [`CHANGELOG.md`](../CHANGELOG.md)). A Hungarian translation is in [`manual-hu.md`](manual-hu.md).
The compact technical specification is [`spec.md`](spec.md).

**New in 1.10.0:**

* composed sprites: `compose` and `attach` (16.2)
* the second joystick, `kempston(1)`, and the second button, `JOY_FIRE2` (12)
* a library module is only added when the program uses it: a comment with the
  word "sprite" no longer makes the program bigger

---

## Contents

1. [Getting started](#1-getting-started)
2. [A first program](#2-a-first-program)
3. [Source code basics](#3-source-code-basics)
4. [Types, variables and constants](#4-types-variables-and-constants)
5. [Expressions and operators](#5-expressions-and-operators)
6. [Control flow](#6-control-flow)
7. [Functions](#7-functions)
8. [Structs and classes](#8-structs-and-classes)
9. [Strings](#9-strings)
10. [Fixed point numbers and math](#10-fixed-point-numbers-and-math)
11. [Text output](#11-text-output)
12. [Input: keyboard and joystick](#12-input-keyboard-and-joystick)
13. [Time and random numbers](#13-time-and-random-numbers)
14. [Graphics](#14-graphics)
15. [Palettes](#15-palettes)
16. [Sprites and assets](#16-sprites-and-assets)
17. [Sound and music](#17-sound-and-music)
18. [The frame interrupt](#18-the-frame-interrupt)
19. [Memory, far arrays and files](#19-memory-far-arrays-and-files)
20. [Inline assembly](#20-inline-assembly)
21. [Writing fast code](#21-writing-fast-code)
22. [How a program runs](#22-how-a-program-runs)
23. [Limitations and roadmap](#23-limitations-and-roadmap)
24. [Reference tables](#24-reference-tables)
25. [The compiler and the IDE on the Agon](#25-the-compiler-and-the-ide-on-the-agon)

---

## 1. Getting started

### 1.1 What you need

* **lz80nc**, the compiler. It assembles the generated code with its
  built-in eZ80 assembler and writes the MOS executable. (Building it from
  source: see `README.md`.)
* Or the compiler and the IDE on the Agon itself (chapter 25).
* An **Agon Light**, **Agon Light 2** or **Agon Console8** with MOS 3, or an
  Agon emulator (for example the Fab Agon Emulator).

The program runs in the eZ80's ADL (24-bit) mode and uses MOS and the VDP
for the screen, the keyboard, sound and files.

### 1.2 Compiling a program

```sh
lz80nc examples/hello.lz80n            # writes hello.asm and hello.bin
lz80nc game.lz80n -o build/game.bin    # choose the output file
lz80nc game.lz80n -S                   # stop after the assembly (.asm)
lz80nc game.lz80n -O0                  # no peephole optimisation
lz80nc game.lz80n --sym                # also write a symbol file (.sym)
lz80nc --export-selfhost /path/lz80n   # the compiler and the IDE for the Agon (25)
```

Errors are reported as `file:line:column: error: message`. The compiler
stops at the first syntax error; it reports the other errors (types,
names) together.

### 1.3 Running

* **Agon**: copy the `.bin` file to the SD card, then at the MOS prompt
  `load hello.bin` and `run` (or put it in the `bin` folder and type its
  name).
* **Emulator**: start the emulator with the folder of the `.bin` as its SD
  card, then the same commands.

When the program ends it returns to MOS.

### 1.4 Project layout

```
compiler/      the Rust compiler (lexer, parser, code generator, runtime, assembler, tests)
docs/          this manual, the specification, the design document
examples/      runnable example programs (.lz80n) and their assets
benchmarks/    typical tasks timed on the Agon
selfhost/      the compiler and the IDE written in LZ80N, for the Agon
```

---

## 2. A first program

```lua
-- hello.lz80n
function square(byte x) -> word
    return x * x
end

ink(BRIGHT_YELLOW)
print("Hello, Agon!")
ink(WHITE)
for i = 1, 10 do
    print(i, square(i))
end
```

Some things to notice:

* There is no `main` function. The statements at the top level, in source
  order, form the main program. Functions can be declared anywhere in the
  file, before or after their use.
* Every variable has a type (`byte`, `word` …). The loop variable `i` gets
  its type from the bounds.
* `x * x` is calculated as a `word` because the function returns a `word`.
  The result is not cut to 8 bits.
* `print` writes text to the screen through the VDP, in the screen mode
  MOS is in.

When the main program ends, the program returns to MOS and the screen stays
as it is.

---

## 3. Source code basics

### 3.1 Comments

```lua
-- a line comment
--[[ a block comment,
     several lines long ]]
```

### 3.2 Layout

Newlines and indentation do not matter. Blocks end with `end`. Statements
need no separators:

```lua
if x > 10 then x = 0 end
```

### 3.3 Literals

| Literal | Examples | Type |
|---------|----------|------|
| decimal integer | `42`, `65_535` | integer constant |
| hexadecimal | `0x7F`, `$7F` | integer constant |
| binary | `0b1010_0001` | integer constant |
| decimal fraction | `1.5`, `0.25`, `-0.1` | `fixed` |
| character | `'A'`, `'\n'`, `'\''` | integer constant (ASCII code) |
| string | `"Hello\n"` | string |
| boolean | `true`, `false` | `bool` |

The `_` character can separate digits. String escapes are `\n \t \\ \" \0`.
Character literals support `\n \t \\ \' \0`. A string literal can be up to 255
characters long.

### 3.4 Names

Names consist of letters, digits and `_`, and do not start with a digit. Type
names (structs and classes) start with an upper-case letter. Upper and lower
case are different: `score` and `Score` are two names.

### 3.5 Reserved words

The following names cannot be used for variables, constants, functions,
parameters, loop variables, types or assets. The compiler reports
`` `name` is a reserved name ``.

**Keywords**

`and` `or` `not` `if` `then` `elseif` `else` `end` `while` `do` `for`
`function` `return` `break` `const` `var` `true` `false` `asm` `struct`
`class` `asset` `interrupt` `far` `include`

**Type names and `self`**

`bool` `byte` `sbyte` `word` `sword` `fixed` `long` `fixed16` `string`, and `self` (the object
inside a method).

**Built-in functions** (implemented by the compiler)

`print` `write` `at` `ink` `cls` `border` `vsync` `pause` `frames` `key` `kempston` `any_key` `wait_key` `cpu_speed` `random` `seed` `memory` `addr` `dma_copy` `dma_fill` `plot` `point` `hline` `layer2_clear` `layer2_flip` `sprite_load` `sprite_picture` `ay_write` `note_period` `abs` `min` `max` `clamp` `sqrt` `sin` `cos` `atan2` `round` `len` `sub` `find` `val` `asc` `chr` `str` `upper` `lower` `draw_image` `draw_image_part` `image_width` `image_height` `layer2_mode` `layer2_width` `layer2_height` `sample_play` `sample_loop` `sample_stop` `sample_playing` `music_play` `music_once` `music_stop` `music_playing` `nextreg` `port`

(`nextreg` and `port` are only reserved: they do nothing on the Agon.)

**Standard library names** (functions, types and constants written in LZ80N).
They are reserved in **every** program, even one that does not use the
module, so a name never changes meaning when a program starts to use it:

| Module | Names |
|--------|-------|
| sprite | `Sprite` `sprite` `sprites_visible` `sprites_hardware` `sprite_collision` |
| graphics | `layer2_visible` `rgb` `vline` `line` `rect` `fill_rect` `circle` `fill_circle` `ellipse` `fill_ellipse` `triangle` `fill_triangle` `layer2_scroll` `band_scroll` `vdu_batch` `vdu_flush` `vdp_sync` `TRANSPARENT` `L2_256` `L2_320` `L2_640` `L2_200` |
| palette | `palette` `palette9` `palette_select` `rgb9` `PAL_LAYER2` `PAL_SPRITES` `PAL_TEXT` (and the other `PAL_` names) |
| sound | `sound_reset` `sound_mix` `tone` `noise` `volume` `sound_off` `beep` `play` `play_loop` `playing` `sound_tick` `sound_wave` |
| file | the names starting with `file_` and `FILE_` |
| copper | `copper_begin` `copper_wait` `copper_move` `copper_start` `copper_stop` (reserved, not available on the Agon) |

Names starting with **`snd_`** are reserved for the sound module's internal
variables and functions, names starting with **`l2_`** for the graphics
module's helpers.

**Built-in constants** (they already exist, so declaring them again as
globals is an error): `BLACK` … `WHITE`, `BRIGHT_BLACK` … `BRIGHT_WHITE`, `KEY_…`, `JOY_…`,
`NOT_FOUND`, `MHZ_3` `MHZ_7` `MHZ_14` `MHZ_28` (for `cpu_speed`),
`TARGET_AGON`, `TARGET_NEXT`.

**One namespace.** Functions, types and global variables share one set of
names: a variable cannot have the name of a function or a type.

**Free inside a struct or class.** Field and method names belong to their
type, so they may be any name except keywords: a class can have a field
`line` or a method `update()`.

### 3.6 Several source files: `include`

A program can be split into several files. `include "file"` pastes another
source file in, at the top level of the including file:

```lua
-- game.lz80n
include "lib/screen.lz80n"     -- title(), status()
include "lib/enemies.lz80n"    -- the Enemy class

title("My game")
```

* The path is relative to the file that contains the `include` (so a file
  in `lib/` includes its neighbours as `include "other.lz80n"`).
* Every file is included **once**: a second `include` of the same file is
  skipped. Files can therefore include what they need themselves, and two
  files may even include each other.
* `include` is allowed only at the top level of a file, not inside a
  function, class or block. The included file may contain anything a
  program can: functions, classes, globals, constants, assets and top-level
  statements (these run where the `include` stands).
* Asset paths (`asset x = "..."`) are relative to the file that declares
  the asset.
* Everything ends up in one program with one namespace: a name declared in
  one file is visible in all files after it, and the same name declared in
  two files is an error. Errors name the file they are in:
  `lib/enemies.lz80n:12:5: error: ...`
* The example `modules.lz80n` uses `lib/screen.lz80n` and `lib/ball.lz80n`.

---

## 4. Types, variables and constants

### 4.1 Basic types

| Type | Size | Range | Notes |
|------|------|-------|-------|
| `bool` | 1 byte | `false` / `true` | not interchangeable with numbers |
| `byte` | 1 | 0 … 255 | unsigned |
| `sbyte` | 1 | -128 … 127 | signed |
| `word` | 2 | 0 … 65535 | unsigned |
| `sword` | 2 | -32768 … 32767 | signed |
| `fixed` | 2 | -128 … 127.996 | 8.8 fixed point, step 1/256 |
| `long` | 4 | -2 147 483 648 … 2 147 483 647 | signed 32-bit (10.4) |
| `fixed16` | 4 | -32768 … 32767.99998 | 16.16 fixed point, step 1/65536 (10.4) |
| `string` | 65 | 0 … 64 characters | text value |

Choose the smallest type that is big enough: 8-bit operations are the
fastest.

### 4.2 Variables

```lua
byte lives = 3
word score            -- no initial value: 0
sword dx = -2
bool alive = true
var x = 1000          -- type inferred from the value: word
```

* Variables declared outside functions are **global** and visible
  everywhere.
* Variables declared inside a block (function, `if`, loop …) are **local**
  to that block.
* Scalar variables without an initial value start at 0.

### 4.3 Constants

```lua
const SPEED = 2
const GRAVITY = 0.25        -- fixed constant
const TITLE = "SPACE RACE"  -- string constant
```

Constants are compile-time values. They take no memory, and expressions made
of constants are calculated by the compiler. An integer constant takes the
type of the place where it is used, and must fit into it.

### 4.4 Arrays

```lua
byte map[256]
word scores[10]
string names[4]
Enemy enemies[8]      -- array of structs (see chapter 8)

map[5] = 1
scores[i] += 10
```

* The size is a constant expression. Indexes start at 0.
* Arrays without an initialiser start filled with zeros (strings empty).
* Indexes are **not checked at run time**, which keeps the code fast.
  Constant indexes are checked at compile time.
* A whole array cannot be assigned at once. Use a loop or `dma_copy`.

**Multi-dimensional arrays** have one size per dimension (at most 4):

```lua
byte grid[24][32]                 -- 24 rows of 32
grid[y][x] = 1
grid[y][x + 1] += grid[y][x]
word table[4][3] = {{1, 2, 3}, {4, 5, 6}}   -- rows as nested lists
byte flat[2][3] = {1, 2, 3, 4, 5, 6}        -- or one flat list, row by row
string names[][2] = {{"Ann", "Bob"}, {"Cid"}}   -- [] : number of rows from the list
Enemy wave[3][8]                  -- structs too
struct Map
    byte cells[16][16]            -- and in struct fields
end
```

* The elements are stored row by row (the last index changes fastest), so
  `grid[y][x]` is at `y * 32 + x`.
* `grid[y]` alone is a row, which can only be indexed further.
* Only the first size may be `[]`. Short rows in a nested list are padded
  with zeros.

### 4.5 Array initialisers

```lua
byte heights[] = {20, 45, 80, 120}        -- [] : the size comes from the list
word scores[10] = {500, 400, 300}         -- the remaining elements are 0
sbyte dx[] = {-1, 0, 1}
fixed speed[] = {0.5, 1, -1.25}
bool solid[] = {true, false, true}
byte keys[] = {'Q', 'A', 'O', 'P'}
string menu[] = {"Start", "Options", "Quit"}
const N = 3
word table[] = {N * 100, N * 200}         -- constant expressions are fine
```

* The values must be **compile-time constants** of the element type
  (numbers, characters, named constants, constant expressions; string
  literals and string constants for `string` arrays).
* Fewer values than elements: the rest is 0 (or `""`). More values than
  elements is an error.
* **Global** arrays: the values are part of the program file. Initialising
  costs no code and no time.
* **Local** arrays (inside a function): the values are copied in (one
  `LDIR`) every time the declaration runs, so each call starts with the
  original table.
* Arrays of structs take one `{...}` list per element, also of constants
  (8.3).

### 4.6 Conversions (casts)

A value can always be **widened** implicitly: `byte` → `word`, `sbyte` →
`sword`, any integer → `long`, `fixed` → `fixed16`. **Narrowing** must be written explicitly:

```lua
word w = 1000
byte b = byte(w)        -- 232: keeps the low 8 bits
sword s = sword(w)
fixed f = fixed(b)      -- integer -> fixed
sword n = sword(f)      -- fixed -> integer (rounds down)
```

Signedness changes of the same width (`word` ↔ `sword`, `byte` ↔ `sbyte`)
are implicit.

---

## 5. Expressions and operators

### 5.1 Operators

| Precedence (low → high) | Operators |
|---|---|
| 1 | `or` |
| 2 | `and` |
| 3 | `==  ~=  !=  <  <=  >  >=` |
| 4 | `\|` (bitwise or) |
| 5 | `~` (bitwise xor) |
| 6 | `&` (bitwise and) |
| 7 | `<<  >>` |
| 8 | `..` (string concatenation) |
| 9 | `+  -` |
| 10 | `*  /  %` |
| 11 | unary `-  not  ~` |

`~=` and `!=` both mean "not equal". Unary `~` is bitwise NOT, binary `~`
is XOR (as in Lua 5.3).

Compound assignments: `+=  -=  *=  /=  %=  &=  |=  <<=  >>=`.
`a[i] /= 2` means `a[i] = a[i] / 2`.

### 5.2 How arithmetic works

* **Integer arithmetic wraps around.** `byte b = 250  b += 10` gives 4.
  There are no overflow errors.
* **The destination decides the width.** An expression is calculated at the
  width of the variable, parameter or return value that receives it:

  ```lua
  byte a = 200
  byte b = 100
  word sum = a + b        -- 300: calculated in 16 bits
  byte low = a + b        -- 44: calculated in 8 bits
  ```

* **Signedness**: an operation is signed if any operand or the destination
  is signed.
* **Division** truncates toward zero; `%` has the sign of the dividend.
  Division by a constant 0 is a compile error. At run time, an unsigned
  `x / 0` gives the largest value (255 in 8 bits, 65535 in 16); the result
  of a signed one is of no use.
* Shifts: `>>` is arithmetic (keeps the sign) for signed types and logical
  for unsigned types.

### 5.3 Conditions are `bool`

Conditions must be `bool` values. Lua's and C's "0 is false" rule is
deliberately not used:

```lua
if count ~= 0 then ... end      -- correct
if count then ... end           -- error: condition must be bool
```

`and` and `or` short-circuit: the right side is only evaluated when needed.

---

## 6. Control flow

```lua
if hp == 0 then
    game_over()
elseif hp < 10 then
    ink(RED)
else
    ink(GREEN)
end

while not key(KEY_SPACE) do
    vsync()
end

for i = 0, 9 do ... end          -- 0, 1, ..., 9 (both ends included)
for i = 10, 0, -2 do ... end     -- 10, 8, ..., 0
for x = left, right do ... end   -- variable bounds

while true do
    if done then break end
end
```

`for` loops:

* The loop variable is a new local variable. Its type comes from the bounds.
* The end value is evaluated **once**, before the loop starts.
* The step must be a non-zero constant.
* A loop never "runs over": `for i = 0, 255` on a `byte` runs exactly 256
  times, and `for i = 3, 2` does not run at all.
* A bound of type `long` (or a constant beyond `word`) makes the loop count
  in `long`: `for i = 0, 1000000, 1000 do`.
* `break` leaves the innermost loop.

---

## 7. Functions

```lua
function add(byte a, byte b) -> word
    return a + b
end

function clear_line(byte row)
    at(row, 0)
    write("                                        ")
end

word total = add(200, 100)       -- 300
clear_line(5)
```

* Parameters are written with their types. The return type follows `->`.
  A function without `->` returns nothing.
* Numbers and `bool` values are passed **by value**.
* **Structs, classes and strings are passed by reference**: the function
  works on the caller's variable and can change it (like tables in Lua).
* A function can return a `string` (`-> string`) or a struct (`-> Vec`, 8.3).

### 7.1 Recursion

A function may call itself, directly or through other functions:

```lua
function factorial(word n) -> word
    if n <= 1 then return 1 end
    return n * factorial(n - 1)
end

function hanoi(byte n, byte from, byte to, byte via)
    if n == 0 then return end
    hanoi(n - 1, from, via, to)
    hanoi(n - 1, via, to, from)
end
```

How it works, and what it costs:

* To make calls fast, every function's parameters and local variables live
  at **fixed memory addresses** (static frames). Before a call that can come
  back to the caller (the callee is the caller itself, or can call it
  again), the caller copies its frame onto the stack, and restores it after
  the call. Ordinary calls do not pay anything for this.
* The cost of a recursive call grows with the caller's frame: a few cycles
  per byte of parameters and locals. Keep big local arrays out of recursive
  functions (make them global).
* The stack has 4 KB in the data segment. Recursion that goes too deep
  stops the program with "stack overflow (recursion too deep)" and returns
  to MOS instead of corrupting memory.
* A function cannot be used both by the main program and by the frame
  interrupt's handler (chapter 18): the interrupt could arrive while the
  main program is inside it. The compiler reports this as an error.

The example `recursion.lz80n` draws a fractal tree and solves the Towers of
Hanoi.

---

## 8. Structs and classes

### 8.1 Structs

```lua
struct Vec2
    sbyte x
    sbyte y
end

struct Player
    word x
    word y
    Vec2 speed           -- nested struct
    byte health = 100    -- default value
    byte items[8]        -- array field
end

Player p
p.x = 120
p.speed.x = -1
```

* Fields are stored **packed**, in declaration order, without padding.
* A struct variable owns its memory. `a = b` copies the whole struct.
* Default values (`= 100`) must be integer constants, and only `byte`,
  `sbyte`, `word`, `sword` and `long` fields can have one: set the others in
  `init` (8.3) or in a `{...}` list. They are stored each time the
  declaration runs: globals at that point in the main program, locals every
  time the block is entered. An ordinary array of structs with defaults can
  have at most 16 elements (a `far` array any number, 19.1).

### 8.2 Classes

A class is a struct with functions (methods):

```lua
class Ball
    byte x = 16
    byte y = 12
    Vec2 vel

    function move() -> bool
        self.x += self.vel.x
        self.y += self.vel.y
        return self.x > 38
    end

    function draw()
        at(self.y, self.x)
        write("o")
    end
end

Ball balls[3]
balls[0].vel.x = 1
if balls[0].move() then balls[0].vel.x = -1 end
balls[0].draw()
```

* Inside a method, `self` is the object. Fields are always accessed as
  `self.field`.
* A method call `obj.method(...)` is a direct `CALL`: there are no virtual
  functions and no extra cost.

### 8.3 Struct values: lists, constructors, results

A struct value can be written as a `{...}` list of its fields, in
declaration order, or made by a **constructor**, the type name called like
a function:

```lua
struct Vec
    sword x
    sword y
end

Vec a = {3, 4}                  -- fields in order; missing ones: default / 0
Vec b = Vec(10, 20)             -- constructor
a = {a.y, a.x}                  -- values may be any expressions
Vec pts[] = {{1, 2}, {3, 4}, {5}}   -- arrays of structs: one list per element

function add(Vec p, Vec q) -> Vec    -- functions return struct values
    return Vec(p.x + q.x, p.y + q.y)
end

Vec c = add(a, {1, 1})          -- lists and constructors work as arguments
var d = add(c, c)               -- `var` takes the type from the value
```

* A class with an `init` method is built by it: `Ship(10, 20)` first stores
  the field defaults, then calls `init(10, 20)` on the new object. Without
  `init`, the arguments go to the fields in order.
* Nested structs and array fields take nested lists:
  `Pix p = {{1, 2}, rgb(7, 0, 0)}`.
* A list made of constants costs nothing at load time (globals) or one
  `LDIR` (locals); other lists and constructors are built field by field.
* A function returning a struct fills a static buffer and the caller copies
  it at once, so the result is a value of its own.
* A struct value can be stored, returned and passed; using one directly
  in an expression (`add(a, b).x`) needs a variable first.

### 8.4 Inheritance

```lua
class Shape
    Vec pos
    byte colour = 255
    function init(sword x, sword y)
        self.pos = Vec(x, y)
    end
    function move() ... end
    function draw() ... end
end

class Ball extends Shape
    byte radius = 6                 -- new fields come after the parent's
    function init(sword x, sword y, byte r)
        super.init(x, y)            -- the parent's version
        self.radius = r
    end
    function draw()                 -- overrides Shape.draw
        fill_circle(self.pos.x, self.pos.y, self.radius, self.colour)
    end
end

Ball b = Ball(100, 50, 8)
b.move()                            -- inherited
b.draw()                            -- Ball's own
```

* A derived class has all the fields of its parent first, at the same
  offsets, then its own; methods are inherited unless redefined.
* `super.m(...)` calls the parent's method on `self`; `Shape.m(obj, ...)`
  calls a given class's method explicitly.
* A `Ball` can be passed where a `Shape` is expected and assigned to a
  `Shape` variable (only the `Shape` part is copied).
* Methods are bound when compiling (**no virtual dispatch**): a function
  taking a `Shape` calls `Shape`'s methods even when it is given a `Ball`.
  Inside `Ball`'s own methods, `self.draw()` is `Ball.draw`. This keeps
  every call a direct `CALL`.
* The parent must be declared before the derived class.

The example `inherit.lz80n` shows all of these.

---

## 9. Strings

```lua
string name = "Agon"
string s = "Hello, " .. name .. "! Score: " .. 42
print(s)                          -- Hello, Agon! Score: 42
if find(s, "Agon") ~= NOT_FOUND then print(upper(name)) end
```

### 9.1 How strings are stored

* A `string` variable holds **up to 64 characters**: a length byte followed
  by the text (65 bytes in total).
* There is no heap and no garbage collector. Every string variable has its
  own fixed storage.
* A longer result is **cut at 64 characters**; this is not an error.
* Assignment copies the text. `s = "x" .. s` is safe.
* String **literals and constants** can be up to 255 characters, so long
  texts and tunes can be printed or played directly. When one is stored in
  a variable, its first 64 characters are kept.

### 9.2 Operations

* `..` joins strings. Numbers, `fixed` values and `bool` values are
  converted to text automatically: `"x=" .. x`.
* `==  ~=  <  <=  >  >=` compare strings in dictionary (byte) order.
* Positions start at **0**.

| Function | Result | Description |
|----------|--------|-------------|
| `len(s)` | byte | number of characters |
| `sub(s, from, count)` | string | part of `s`; cut at the end of `s` |
| `find(s, t)` | byte | first position of `t` in `s`, or `NOT_FOUND` (255) |
| `val(s)` | sword | the number at the start of `s`: `"-45"` → -45, `"7up"` → 7, `""` → 0 |
| `str(x)` | string | a number, `fixed` or `bool` value as text |
| `asc(s, i)` | byte | character code at position `i` (0 outside the string) |
| `chr(c)` | string | a one-character string |
| `upper(s)`, `lower(s)` | string | upper / lower case (ASCII letters) |

### 9.3 String functions

```lua
function greet(string who) -> string
    return "Hi " .. who .. "!"
end

function shout(string s)       -- by reference: changes the caller's string
    s = upper(s)
end

string n = "bob"
shout(n)
print(greet(n))                -- Hi BOB!
```

---

## 10. Fixed point numbers and math

### 10.1 Why `fixed` and not floating point

The eZ80 has no floating point unit. A software float operation costs
hundreds or thousands of clock cycles. LZ80N therefore has a 16-bit
**8.8 fixed point** type: 8 bits of whole number and 8 bits of fraction.
This is what games use for smooth movement, speeds and gravity.

```lua
fixed y = 10
fixed vy = 0
const G = 0.2

vy = vy + G        -- falling speed grows
y = y + vy
plot(100, byte(y), 255)
```

### 10.2 Rules

* A number with a decimal point is `fixed`: `1.5`, `-0.25`. Values are
  rounded to 1/256: `0.1` is stored as 26/256 = 0.1016.
* Integer **constants** fit in automatically: `f + 1`, `f > 2`,
  `fixed v = 0`.
* Integer **variables** must be converted: `f + fixed(n)`. Exceptions, because
  they are exact and cheap: `fixed * integer`, `integer * fixed` and
  `fixed / integer`.
* `fixed * fixed` and `fixed / fixed` call fast runtime routines. Results are
  truncated toward zero.
* Conversions: `fixed(n)`, `sword(f)` / `byte(f)` (round down),
  `round(f)` → `sword` (halves round up).
* `print` shows up to two decimals: `1.5`, `-0.38`, `3`.

### 10.3 Math functions

| Function | Types | Description |
|----------|-------|-------------|
| `abs(x)` | any number | absolute value |
| `min(a, b)`, `max(a, b)` | any numbers | smaller / larger |
| `clamp(x, lo, hi)` | any numbers | limit `x` to `lo … hi` |
| `sqrt(x)` | integer → `byte`, `fixed` → `fixed` | square root (rounded down) |
| `sin(a)`, `cos(a)` | `byte` angle → `fixed` | sine / cosine from a table |
| `atan2(y, x)` | `sword` or `fixed` → `byte` angle | direction of the vector (x, y) |
| `round(f)` | `fixed` → `sword` | rounding |

**Angles are bytes**: a full turn is 256 units (64 = 90°, 128 = 180°). An
angle therefore wraps around for free: `angle += 3`. `atan2` returns 0 for the
+x direction and 64 for +y.

```lua
byte a = 0
while true do
    vsync()
    byte x = 128 + byte(sword(cos(a) * 60))
    byte y = 96 + byte(sword(sin(a) * 60))
    plot(x, y, rgb(7, 7, 0))
    a += 1
end
```

The sine and arctangent tables (about 0.6 KB) are only included in the
program when `sin`, `cos` or `atan2` is used.

### 10.4 32-bit numbers: `long` and `fixed16`

When 16 bits are not enough:

| Type | Size | Range | Use |
|------|------|-------|-----|
| `long` | 4 bytes | -2 147 483 648 … 2 147 483 647 | big scores, counters, products |
| `fixed16` | 4 bytes | -32768 … 32767.99998, step 1/65536 | precise positions and physics |

```lua
long score = 0
score += long(level) * 25000         -- widen before multiplying
long f = 1
for i = 2, 12 do
    f *= i                           -- 479001600
end

fixed16 x = 4
fixed16 vy = -3.5
vy += 0.05                           -- small steps add up precisely
plot(byte(x), byte(y), c)
```

* Integers (`byte` … `sword`) widen to `long` automatically; `fixed`
  widens to `fixed16`. The other directions need a conversion: `long(f)`,
  `fixed16(n)`, `word(l)`, `byte(l)`, `fixed(f16)`. Fixed point to integer
  rounds down.
* All operators work on `long` (`+ - * / % & | ~ << >>`, comparisons;
  `>>` keeps the sign). `fixed16` has `+ - * / %` and comparisons;
  `fixed16 * integer` and `fixed16 / integer` are exact.
* `print`, `write`, `str()` and `..` show `long` in full and `fixed16` with
  up to four decimals. `abs`, `min`, `max` and `clamp` work too.
* `long` and `fixed16` can be variables, array elements (with
  initialisers), `far` array elements, struct fields, parameters and return
  values. A `for` loop counts in `long` when a bound is a `long`
  (`fixed16` loops need `while`).
* Speed: addition and comparison take a few dozen cycles; multiplication
  and division are runtime routines (the multiplication uses the eZ80's
  `MLT`), much faster when both values fit in 16 bits. Prefer 16-bit types
  where they fit.
* A number with a decimal point is `fixed` when it fits in 8.8, otherwise
  `fixed16`. Assigned to a `fixed16`, it keeps all its precision.
* The 32-bit routines work on the stack, so the frame interrupt's handler
  may use `long` too.

The example `bignum.lz80n` uses both types.

---

## 11. Text output

Text goes to the screen through the VDP (VDU commands). A program that does
not use graphics prints in the screen mode MOS is in (usually mode 0:
80 × 60 characters); a program that uses graphics (chapter 14) switches to
a graphics mode, which has 30 rows of 40 or 80 characters.

| Call | Description |
|------|-------------|
| `print(a, b, …)` | print values separated by spaces, then a new line |
| `write(a, b, …)` | print values without separators and without a new line |
| `at(row, col)` | set the print position |
| `ink(c)` | text colour 0–15 |
| `cls()` | clear the screen, cursor to 0,0 |

```lua
cls()
at(2, 4)
ink(BRIGHT_CYAN)
write("SCORE ")
ink(BRIGHT_WHITE)
write(score)
print("")                 -- new line
print("x =", x, "fixed:", 1.5, "ok:", true)
```

* `print` and `write` accept numbers, `fixed` values, `bool` values and
  strings. `\n` starts a new line; the other characters below 32, and those
  above 126 (accented letters too), are shown as `?`.
* A line longer than the screen continues on the next line. At the bottom
  of the screen the text scrolls up.
* Colours: `BLACK BLUE RED MAGENTA GREEN CYAN YELLOW WHITE` (0–7) and
  `BRIGHT_BLACK` … `BRIGHT_WHITE` (8–15).
* In the graphics modes the text is drawn over the graphics; with double
  buffering (`layer2_flip`) it is kept and drawn again into every new
  picture.
* `print` evaluates each argument at its own type: with `byte m = 20`,
  `print(m * 13)` prints 4 (wrap-around in 8 bits). Use `word(m) * 13` for
  260.

---

## 12. Input: keyboard and joystick

```lua
if key(KEY_O) then x -= 1 end
if key(KEY_P) then x += 1 end
if key(KEY_SPACE) then fire() end

byte j = kempston()
if j & JOY_FIRE ~= 0 then fire() end
if j & JOY_LEFT ~= 0 then x -= 1 end
```

| Call | Description |
|------|-------------|
| `key(KEY_x)` → bool | is the key held down |
| `kempston([n])` → byte | joystick bits (`JOY_RIGHT`, `JOY_LEFT`, `JOY_DOWN`, `JOY_UP`, `JOY_FIRE`, `JOY_FIRE2`); `n`: 0 = the first joystick (the default), 1 = the second |
| `any_key()` → bool | is any key held down |
| `wait_key()` | wait until all keys are released, then wait for a key press |

Key constants: `KEY_A` … `KEY_Z`, `KEY_0` … `KEY_9`, `KEY_SPACE`,
`KEY_ENTER`, `KEY_CAPS` (Shift), `KEY_SYM` (Ctrl). `key` reads MOS's
keyboard map, so several keys can be held at once.

`kempston()` combines joystick port 1 of the Console8 (up, down, left,
right, either fire button) with the cursor keys and SPACE, so a game works
with both. `kempston(1)` reads joystick port 2 alone. The second button sets
`JOY_FIRE2` and `JOY_FIRE` too, so test `JOY_FIRE2` first when it does something else.

---

## 13. Time and random numbers

| Call | Description |
|------|-------------|
| `vsync()` | wait for the next frame (60 per second) |
| `pause(n)` | wait `n` frames |
| `frames()` → word | frame counter (MOS's clock: one per frame) |
| `random(n)` → word | random number 0 … n-1; `random(0)` gives a full 16-bit value |
| `seed(w)` | start the random sequence from `w` (same seed → same sequence) |

A typical game loop:

```lua
while true do
    vsync()          -- once per frame
    read_input()
    move_things()
    draw()
end
```

`vsync()` also hands the frame's work to the library: sprite changes are
shown, and the sound driver plays (chapter 17). In the graphics modes it
first waits until the VDP has drawn everything sent before, so the next
picture starts at the beginning of a frame (not with `vdp_sync(false)`,
14.3).

Measuring time:

```lua
word t = frames()
do_work()
print("took", (frames() - t) * 50 / 3, "ms")
```

`border(c)` and `cpu_speed(s)` are accepted and do nothing: the Agon has
no border colour, and the eZ80 runs at 18.432 MHz.

---

## 14. Graphics

The graphics functions draw through the VDP. When a program uses one of
them it starts in a 64-colour graphics mode. A colour is an 8-bit
`RRRGGGBB` value (`rgb(r, g, b)`); the VDP shows its top two bits of red and
green and both bits of blue (RRGGBB). `TRANSPARENT` (`$E3`) draws black.

The compiler looks for the names in the text of the program, comments
included: the words `point`, `rect`, `circle`, `sprite` or `palette`
anywhere (even in a name like `points`) bring their module in, and the
graphics and sprite ones switch a text program to the graphics mode.

| Call | Description |
|------|-------------|
| `layer2_clear(c)` | fill the screen with colour `c` |
| `plot(x, y, c)` | draw a pixel |
| `point(x, y)` → byte | read a pixel (asks the VDP) |
| `hline(x, y, len, c)` | horizontal line |
| `vline(x, y, len, c)` | vertical line |
| `line(x0, y0, x1, y1, c)` | line between two points |
| `rect(x, y, w, h, c)` | rectangle outline |
| `fill_rect(x, y, w, h, c)` | filled rectangle |
| `rgb(r, g, b)` → byte | build a colour: r, g 0–7, b 0–3 |
| `circle(x, y, r, c)` | circle outline |
| `fill_circle(x, y, r, c)` | filled circle |
| `ellipse(x, y, rx, ry, c)` | ellipse outline, radii `rx` and `ry` |
| `fill_ellipse(x, y, rx, ry, c)` | filled ellipse |
| `triangle(x0, y0, x1, y1, x2, y2, c)` | triangle outline |
| `fill_triangle(x0, y0, x1, y1, x2, y2, c)` | filled triangle (corners in any order) |
| `draw_image(img, x, y)` | draw a picture (see 16.1) |
| `draw_image_part(img, x, y, sx, sy, w, h)` | draw the `w` × `h` part of a picture at (`sx`, `sy`), e.g. one tile (16.1) |
| `layer2_flip()` | double buffering: show the picture drawn so far, draw into the other buffer |
| `layer2_mode(m)` | `L2_256`, `L2_320`, `L2_640` or `L2_200` (14.1) |
| `layer2_scroll(dx, dy)` | move the picture `dx` pixels right (left if negative) and `dy` down (up) (14.2) |
| `band_scroll(y, h, dx)` | move only rows `y` … `y + h - 1`, `dx` pixels right (left if negative) (14.2) |
| `vdu_batch(on)` / `vdu_flush()` | send a frame's VDP commands as one VDP buffer / send what is collected now (14.3) |
| `vdp_sync(on)` | `vsync()` waits for the VDP to catch up (`true`, the default) or not (14.3) |
| `layer2_width()` / `layer2_height()` → word | size of the current mode |
| `layer2_visible(on)` | accepted for completeness: the screen is always shown |

Circles, ellipses and filled triangles take `sword` coordinates and are
**clipped**: a shape may hang off any edge of the screen. Radii are 0–255.

```lua
layer2_clear(rgb(0, 0, 1))
for x = 0, 255 do
    vline(byte(x), 0, 192, byte(x))     -- colour bars
end
line(0, 0, 255, 191, rgb(7, 7, 3))
fill_rect(100, 80, 56, 32, rgb(7, 0, 0))
```

**Double buffering without flicker:** when drawing a picture takes longer
than one frame, draw into the hidden buffer, then swap:

```lua
while true do
    layer2_clear(0)
    draw_scene()
    layer2_flip()       -- show it at once, continue in the other buffer
end
```

A program that calls `layer2_flip` gets the double-buffered version of its
screen mode. The swap itself waits for the next frame, so a `vsync()` just
before or after `layer2_flip()` does not wait for another one: a loop with
both still draws a picture every frame (when its drawing fits in one). Sprites are drawn over the graphics and the text.

### 14.1 Screen modes

```lua
layer2_mode(L2_256)        -- 256 x 192 in the middle of the 320 x 240 screen (the default)
layer2_mode(L2_320)        -- 320 x 240, the whole screen
layer2_mode(L2_640)        -- 640 x 240
layer2_mode(L2_200)        -- 320 x 200, the whole screen (70 Hz)
word w = layer2_width()    -- 256, 320 or 640
word h = layer2_height()   -- 192, 240 or 200
```

* Every drawing call works in every mode: x goes up to 639. Shapes are
  clipped to the current size; `layer2_clear`, `layer2_flip` and
  `draw_image` follow the mode too.
* In 640 × 240 a pixel is half as wide as it is tall: a round circle needs
  twice the radius across (`fill_ellipse(x, y, 2 * r, r, c)`).
* 640 × 240 has no double-buffered version: `layer2_flip` there draws
  straight onto the screen.
* 320 × 200 has 25 text rows, the other modes 30; `at` stops at the last
  row.
* Changing the mode clears the screen.
* All modes have the 64 colours; the Agon has no mode with more.
* A program that uses `layer2_flip` leaves the screen double-buffered when
  it ends: MOS then writes into the hidden buffer, and only the cursor is
  seen. Go back to the mode MOS was in, which the runtime keeps in
  `rt_mos_mode`, as the last thing the program does:

```lua
vdu_batch(false)
asm
    ld a,22                 ; VDU 22,mode
    call rt_vdu
    ld a,(rt_mos_mode)
    call rt_vdu
end
```

The example `hires.lz80n` switches between the two wide modes.

### 14.2 Scrolling

```lua
layer2_scroll(-2, 0)       -- everything 2 pixels to the left
layer2_scroll(0, 8)        -- 8 pixels down
```

The VDP moves the pixels itself, which is much faster than drawing the
picture again: a scrolling game moves the screen, then draws only the strip
that came in. The strip gets the colour of the last `layer2_clear` (black
after a mode change). Text on the screen moves with the picture: write it
again afterwards. `dx` and `dy` are `sbyte` (-128…127). In a
double-buffered screen only the buffer being drawn moves.

`examples/scroll.lz80n` scrolls a landscape in 320 × 200, with samples.

**Bands (parallax).** `band_scroll(y, h, dx)` moves only the rows `y` …
`y + h - 1` (the whole width), `dx` pixels right (left if negative): the
other rows stay. A parallax landscape is a stack of bands that do not
overlap, each moved at its own speed; only the strip that comes in is
drawn, with `draw_image_part`. `examples/christmas.lz80n` moves five bands
this way at 60 pictures a second on the Agon.

```lua
band_scroll(144, 51, -4)                        -- the trees 4 pixels left
draw_image_part(trees, 316, 144, sx, 0, 4, 51)  -- the 4 columns that came in
```

### 14.3 Speed on the Agon: the VDP

Everything drawn is a command the eZ80 sends to the VDP over a serial line
(about 115 KB a second, some 1900 bytes a frame). Measured on the hardware:

* **The number of commands counts more than their size.** The VDP does
  keyboard, mouse and cursor work between two commands that come over the
  line: a command costs it about 50–90 µs, whatever it does. Run from a VDP
  buffer, the same command costs about 2.5 times less.
* **`vdu_batch(true)`** collects the program's VDP commands and sends them
  as one VDP buffer, which the VDP then runs: at `layer2_flip()` (with the
  swap), at `vsync()`, at `vdu_flush()`, and when 2 KB have been collected.
  Pictures and samples still go at once. `vdu_flush()` in the middle of a
  frame lets the VDP draw a part while the program makes the next one.
* **`vdp_sync(false)`**: `vsync()` no longer waits for the VDP to draw what
  was sent (it only waits for the frame), so the eZ80 makes the next
  picture while the VDP draws this one. With one screen and `vdu_batch`,
  the VDP runs each frame's commands at its VSYNC, so no picture shows half
  a frame.
* **Swap before `vsync()`, not after it.** The swap waits for the VSYNC on
  the VDP. Asked right after a VSYNC (`vsync()` then `layer2_flip()`), it
  waits almost a whole frame there, and every picture takes two frames.

The loop of a fast double-buffered game:

```lua
vdu_batch(true)
vdp_sync(false)
while true do
    move_things()
    draw()                  -- into the hidden buffer, collected
    layer2_flip()           -- the commands and the swap go as one buffer
    vsync()                 -- the next frame
end
```

Three more things that keep the picture steady:

* Send the sprite moves **before** `layer2_flip()`. After it the VDP is busy
  with them just as the first lines of the picture go out, and the top row
  can flicker.
* Move everything by a fixed step every frame. A step measured from the time
  of the last picture (1 or 2 frames) looks uneven.
* Send the pictures at the start, behind a loading screen: drawing one just
  below the screen uploads it, e.g. `draw_image_part(img, 0, 240, 0, 0, 1, 1)`.
  Otherwise its first use stops the game for a moment.

With this the shooter went from 30 to 57–60 pictures a second and the
christmas demo from 30 to 58–60. `examples/fps.lz80n` measures set-ups
with and without batching (B).

---

## 15. Palettes

The graphics modes have a palette of 64 entries: entry `n` starts as the
RRGGBB colour `n`, which is what `rgb()` colours select. Changing an entry
changes everything drawn with it at once, without redrawing: useful for
colour cycling, fades and flashes.

| Call | Description |
|------|-------------|
| `palette(layer, index, colour)` | set entry `index` to an 8-bit `RRRGGGBB` colour |
| `palette9(layer, index, colour)` | set entry `index` to a 9-bit `RRRGGGBBB` colour |
| `rgb9(r, g, b)` → word | 9-bit colour: r, g, b 0–7 |

`layer` is `PAL_LAYER2` (the Agon has one palette, so the other `PAL_`
names give the same result). `palette_select` is accepted and does nothing.

The drawing colour that shows entry `i` (0–63) is
`(i & 0x30) << 2 | (i & 0x0C) << 1 | i & 3`:

```lua
function entry(byte i) -> byte
    return (i & 0x30) << 2 | (i & 0x0C) << 1 | i & 3
end

-- colour cycling: rewrite 16 palette entries every frame
byte phase = 0
while true do
    vsync()
    for i = 0, 15 do
        palette(PAL_LAYER2, 16 + i, rgb((i + phase) & 7, 0, 3))
    end
    phase += 1
end
```

See `examples/palette.lz80n` and `examples/hires.lz80n`.

---

## 16. Sprites and assets

### 16.1 Assets

```lua
asset sheet = "assets/sprites.png"
```

An `asset` is converted at compile time and built into the program. The path
is relative to the source file.

* `.png`: the image (width and height multiples of 16) is cut into 16 × 16
  sprite patterns, left to right and top to bottom, at most 64 patterns.
  Transparent pixels (alpha < 128) stay transparent. The patterns are in
  the 64 KB data segment, 256 bytes each (64 of them: 16 KB).
* `.spr`: raw 8-bit `RRRGGGBB` sprite patterns (256 bytes each, `$E3`
  transparent).
* `.wav`: a sample (17.3).

**Pictures**

```lua
asset title = image("assets/title.png")       -- up to 256 x 255 pixels
asset logo = image("assets/logo.png")

draw_image(title, 0, 0)                       -- a full-screen picture
draw_image(logo, x, y)                        -- x, y: sword, may be off screen
const LOGO_W = image_width(logo)              -- size, known when compiling
const LOGO_H = image_height(logo)
```

* The PNG is converted to the VDP's RGBA2222 pixels when compiling. They
  are stored after the program code, not in the 64 KB data segment, so a
  full 256 × 192 picture (48 KB) costs the data segment nothing.
* On its first use a picture is sent to the VDP as a bitmap; after that
  `draw_image` is one short VDP command, so drawing it again is fast.
* Transparent PNG pixels (alpha < 128) are not drawn, so the screen shows
  through, like with sprites.
* A picture with no transparent pixel goes to the VDP in its native
  format, which it copies about 2-3 times faster. So cut big backgrounds
  into opaque and transparent parts, as `examples/christmas.lz80n` does
  (its ground and the lower parts of its mountains and hills).
* The pixels are **compressed** in the program when that makes them smaller
  (flat, drawn pictures shrink a lot: one game went from 407 to
  200 KB). Nothing changes in the source: the picture goes to the VDP
  compressed, and the VDP unpacks it on its first use. The compiler on the
  Agon stores the pictures uncompressed.
* `image_width` and `image_height` are constants.

**Tiles from one picture.** `draw_image_part(img, x, y, sx, sy, w, h)`
draws only the `w` × `h` rectangle of the picture whose top left corner is
at (`sx`, `sy`) in the picture, at (`x`, `y`) on the screen. So one PNG can
hold all the tiles of a game, 8 × 8, 16 × 16 or any size, and any of them
can be drawn:

```lua
asset tiles = image("assets/tiles.png")         -- 16 x 16 tiles, 8 in a row
const PER_ROW = image_width(tiles) / 16

function put_tile(byte n, sword x, sword y)
    word sx = word(n % PER_ROW) * 16
    word sy = word(n / PER_ROW) * 16
    draw_image_part(tiles, x, y, sx, sy, 16, 16)
end
```

`x` and `y` are `sword`, the rest `word`. The part is clipped to the
picture and to the screen like a whole picture, and its transparent pixels
are skipped too. `examples/tiles.lz80n` draws a map with a flowing river
from one tile sheet.

### 16.2 Sprites

The VDP shows the sprites: `sprite[0]` … `sprite[127]`.

```lua
sprite_load(0, sheet)              -- upload the patterns from slot 0
sprites_visible(true, false)       -- sprites on
sprites_hardware(true)             -- hardware sprites (the default)

sprite[0].position(152, 200)
sprite[0].show(0)                  -- pattern 0, visible

sprite[1].x = 60
sprite[1].y = 80
sprite[1].pattern = 2
sprite[1].mirror_x = true
sprite[1].scale = 1                -- 0..3: x1, x2, x4, x8
sprite[1].visible = true
sprite[1].update()                 -- send the changed fields to the VDP
```

| Field | Description |
|-------|-------------|
| `x`, `y` | position (word, 0–511; 448–511 are -64 … -1, just off the left or top edge). In `L2_256` the 256 × 192 picture starts at 32, 32; in the other modes (0, 0) is the top left corner of the screen |
| `pattern` | pattern number |
| `visible`, `mirror_x`, `mirror_y`, `rotate` | bool |
| `scale` | 0–3 |
| `id` | the sprite's number (read only) |
| `cols`, `rows` | size in patterns, set by `compose` (0: attached; read only) |

| Method | Description |
|--------|-------------|
| `position(x, y)` | move and update |
| `show(pattern)` | set the pattern and show it |
| `hide()` | hide it |
| `update()` | send the fields to the VDP (only what changed) |
| `overlaps(other)` → bool | do the two sprites' squares overlap? |
| `compose(cols, rows)` | one big sprite of `cols` × `rows` patterns |
| `attach(dx, dy, pattern)` | make it a part of the sprite before it |

* **Hardware sprites** (the default): the VDP puts them on every line of
  the picture as it sends it out to the screen. They never touch the
  picture, so they cost the VDP no drawing at all, however many there are
  (`shooter1.lz80n` moves 77 at 60 pictures a second). They are always
  over the graphics and the text; a higher number is over a lower one.
  They need VDP 2.13.1 or newer (2.16.0 is best: with 2.15.0 a firmware
  update can crash while a hardware sprite is on); an older VDP keeps them
  as software sprites. The VDP has little time for a line: many sprites side
  by side on the same lines can make the picture shake. Make a big figure
  one sprite with `sprite_picture` (below), not a block of 16 × 16 ones.
* `sprites_hardware(false)` switches to **software sprites**, which the
  VDP draws into the picture (and `sprites_hardware(true)` back); it
  changes the sprites defined so far and the ones defined later.
* Changes are shown together at the next `vsync()`, so a whole frame's
  moves appear at once (a hardware sprite may move as soon as it is
  updated).
* `update()` (and `position`, `show`, `hide`) sends only what changed since
  the last time: a sprite that stays where it is, or stays hidden, costs
  the VDP nothing. The VDP takes only so many commands a frame (on the
  hardware about 70–80 drawing commands), so this keeps games with many
  sprites at 60 pictures a second longer. A sprite keeps the patterns it
  had on the VDP (up to 16), so an animation switches between them
  without sending the pattern again.
* Software sprites in a double-buffered mode (`layer2_flip`): the VDP
  draws the sprites into the picture once, at the flip, over the graphics and the text: while
  the picture is drawn the library keeps only sprite 0 active on the VDP,
  because the VDP draws every active sprite again after each drawing
  command. So give sprite 0 to something that is hidden most of the time
  (an explosion, say). (Not none at all: switching the VDP's sprite list
  off and on every frame can crash the VDP.)
* Software sprites with one screen buffer: the VDP puts back what was
  under each sprite and draws them again at the start of every frame, the last sprite put back
  first and the first one drawn first. With many sprites this outlasts
  the frame's blank time, so the low numbers are off the screen the
  shortest: give them to the sprites near the top of the screen.
* A mirrored, rotated or scaled pattern is made into its own VDP bitmap the
  first time it is used; after that it costs nothing extra.
* The `palette` field exists and is not used.

**Big sprites.** `sprite_picture(p, img)` makes a whole picture pattern `p`
(0–63), so one sprite can be of any size up to 255 × 255:

```lua
asset sleigh0 = image("assets/sleigh0.png")     -- 128 x 48
asset sleigh1 = image("assets/sleigh1.png")     -- the second step

sprite_picture(0, sleigh0)
sprite_picture(1, sleigh1)
sprite[1].position(60, 40)
sprite[1].show(0)                               -- show(1): the other step
```

* On every line of the screen it costs the VDP one sprite. A sleigh of
  8 × 3 small sprites made the picture shake on the hardware; as one big
  sprite it does not, and the program sends one move instead of 24.
* Transparent PNG pixels stay transparent.
* `mirror_x`, `mirror_y`, `rotate` and `scale` have no effect on it, and
  `overlaps` and `sprite_collision` still take it for a 16 × 16 square:
  compare rectangles in your own code.
* Do not draw the same picture with `draw_image` too when it has no
  transparent pixel: the VDP's native format cannot be a sprite.

**Composed sprites.** `sprite[n].compose(cols, rows)` joins sprite `n` and the
`cols * rows - 1` sprites after it into one picture of 16 × 16 patterns. From then
on use only `sprite[n]`: the others move, show, hide, mirror, rotate and scale
with it.

```lua
asset sheet = "assets/saucer.png"      -- 48 x 64: two pictures of 3 x 2 patterns
sprite_load(0, sheet)
sprites_visible(true, false)
sprite[1].compose(3, 2)                -- sprites 1..6, 48 x 32 pixels
sprite[1].position(100, 80)            -- the top left corner of the whole picture
sprite[1].show(0)                      -- patterns 0..5
sprite[1].show(6)                      -- the second picture: patterns 6..11
```

* **Which one?** `sprite_picture` (above) costs the VDP one sprite and one
  command for a move, `compose` one for every part, and many sprites on a
  line can make the picture shake. Take `compose` for a big sprite that is
  mirrored, rotated or scaled, or for a program that also runs on the Next.
* The patterns follow each other row by row, as `sprite_load` cuts a PNG that
  is just as wide as the big sprite.
* `x`, `y` are the top left corner in every direction, and `overlaps` and
  `sprite_collision` take the whole rectangle.
* `compose(1, 1)` makes any sprite, also a part, an ordinary one again. The
  other parts stay attached: `hide()` them, or compose them too.
* In `L2_640` the parts do not touch: there a sprite's place is doubled, its
  size is not.

`sprite[n].attach(dx, dy, pattern)` puts a single part anywhere, −128 … 127
pixels from the first sprite; `pattern` is added to that one's pattern. The part
belongs to the nearest sprite before it that is not attached itself, so number
the parts right after it. `position(dx, dy)`, `show(pattern)` and `hide()` of a part
change only that part; its `mirror_x`, `mirror_y` and `rotate` (reset by `attach`)
are added to those of the big sprite, and `overlaps` with it is `false`. See
`examples/composite.lz80n`.

### 16.3 Collision detection

```lua
if sprite_collision() then            -- any two visible sprites overlap?
    for e = 1, 8 do
        if sprite[0].overlaps(sprite[e]) then
            -- sprite 0 hit sprite e
        end
    end
end
```

* `sprite[a].overlaps(sprite[b])` → bool: do the two sprites' squares
  (16 << `scale` pixels wide) overlap? It works from the fields (`x`, `y`,
  `scale`, `visible`), so it sees values set without `update()`. `false`
  when either sprite is hidden. For a tighter hitbox, compare rectangles in
  your own code, as `examples/shooter.lz80n` does.
* `sprite_collision()` → bool: does any pair of the visible sprites
  overlap (their squares, as `overlaps`)?

See `examples/sprites.lz80n`: a class that controls sprites.

---

## 17. Sound and music

The sound module uses **9 channels** of the VDP's audio system (channels
0–8): square waves (or another waveform, `sound_wave`) for tones and noise
for effects. For the tune notation
and the note numbers, three groups of three channels are handled like three
sound chips: channels 0–2, 3–5 and 6–8.

### 17.1 Sound effects

```lua
beep(3, 60, 12)            -- note 60 (C5) on channel 3 for 12 frames; does not wait
tone(6, 300)               -- square wave, period 300
volume(6, 12)              -- 0..15
noise(7, 18)               -- noise on channel 7
sound_off(6)
```

| Call | Description |
|------|-------------|
| `beep(ch, note, frames)` | play a note for a number of frames, in the background |
| `tone(ch, period)` | square wave; frequency = 109375 / period Hz (period 1–4095) |
| `noise(ch, period)` | noise, period 0–31 (one noise setting per group of three channels) |
| `volume(ch, v)` | volume 0–15 |
| `sound_wave(ch, w)` | the waveform of the channel's tones: 0 square (the default), 1 triangle, 2 sawtooth, 3 sine |
| `sound_off(ch)` | silence a channel and stop its tune |
| `sound_reset()` | silence everything |
| `note_period(n)` → word | the period of note `n` |
| `playing(ch)` → bool | is a beep or tune still playing |
| `ay_write(chip, reg, value)` | set a register of a channel group (chip 0–2) directly: 0–5 the tone periods, 6 the noise period, 7 the mixer, 8–10 the volumes |

Notes are numbered `n = octave × 12 + semitone`: C4 = 48, A4 = 57 (440 Hz),
C5 = 60.

`sound_wave` is for `tone`, `beep` and tunes, and stays until it is changed.
A triangle or a sine is softer than a square at the same volume. The volumes
are logarithmic: 12 is much quieter than 15.

A falling "laser" sound, updated every frame:

```lua
byte laser = 15
word period = 40
while laser > 0 do
    vsync()
    tone(6, period)
    volume(6, laser)
    period += 25
    laser -= 1
end
sound_off(6)
```

### 17.2 Music

```lua
play_loop(0, "o5 l12 e d c d e e e24 d d d24 e g g24")
play_loop(1, "o3 l24 c g c g c g < g > c")
play(2, "o4 l8 c e g >c")              -- once
```

Tunes use a notation similar to BASIC's `PLAY` command:

| Symbol | Meaning |
|--------|---------|
| `c d e f g a b` | note. `#` or `+` = sharp, `-` = flat. A number after it = length in frames: `c8`, `f#16` |
| `r` | rest (same length rules) |
| `o4` | octave 0–8 (default 4) |
| `>` `<` | one octave up / down |
| `l10` | default note length in frames (default 10; 60 frames = 1 second) |
| `v12` | volume 0–15 (default 12) |
| `~4` | fade: the volume of every note drops by 1 every 4 frames (`~0`, the default: held) |

Spaces and other characters are ignored. The last frame of each note is
silent, so repeated notes are heard separately.

`play` and `beep` **do not stop the program**. A sound driver written in
LZ80N steps all channels once for every frame that has passed; it runs in
`vsync()` (and in `pause` and `wait_key`, which call it), because the VDP's
command stream cannot be used from an interrupt. A game that calls
`vsync()` every frame therefore hears its music without gaps.

**A music box.** A soft waveform and fading notes sound like a bell:

```lua
for ch = 0, 2 do sound_wave(byte(ch), 1) end    -- triangles
play(0, "v15~4 o5 l16 e e e32 e e e32 e g c24 d8 e64")
play(1, "v12~5 o3 l32 c g c g c g c g")
play(2, "v11~4 o4 l16 r e r g r e r g r e r g r e r g")
```

Give the voices the same waveform and similar fades, and keep the
accompaniment quieter than the melody. A long song goes in phrases, as a tune
is at most 255 characters: start the next phrase on every channel when
`playing(0)` is false.

See `examples/sound.lz80n`.

### 17.3 Samples

```lua
asset boom = "assets/boom.wav"
asset engine = "assets/engine.wav"

sample_play(boom)            -- once
sample_loop(engine)          -- over and over
if sample_playing() then ... end
sample_stop()

sample_loop(engine, 0)       -- three voices: 0, 1 and 2
sample_play(boom, 1)         -- the engine goes on
if sample_playing(1) then ... end
sample_stop(0)               -- only the engine
```

* A sample is a `.wav` file: uncompressed PCM, 8 or 16 bit, mono or stereo,
  up to 65535 Hz. The compiler makes it 8-bit mono (the channels mixed) and
  keeps its rate; the VDP plays it at that rate.
* Its bytes are stored after the program code, not in the data segment.
  The first `sample_play` or `sample_loop` sends it to the VDP (a long
  sample takes a moment); after that starting it is a few VDP commands.
* Three samples can sound at once, one on each **voice** (0, 1, 2; the
  last argument, 0 if it is left out). A new sample on a voice replaces
  the one playing there. The voices are audio channels 9, 10 and 11, so
  the sound effects and tunes of 17.1 and 17.2 play alongside them.
* `sample_playing(v)` is true while the sample started by `sample_play` on
  voice `v` has not reached its end (counted in frames), and after
  `sample_loop` until `sample_stop(v)`. Without a voice, `sample_playing()`
  asks about all three and `sample_stop()` stops all three.
* Memory: a second at 8000 Hz takes 8000 bytes. 8000–16000 Hz is plenty
  for effects.

### 17.4 Tracker music (`.pt3`)

```lua
asset tune = "assets/tune.pt3"

music_play(tune)             -- over and over (from the module's loop position)
music_once(tune)             -- once
if music_playing() then ... end
music_stop()
music_play(tune, 1)          -- on the second group of channels (3-5)
```

* A `.pt3` file is a ProTracker 3 or Vortex Tracker II module. The
  compiler plays it through once and stores the sound registers of every
  step (50 a second) after the program code, only those that change.
* `vsync()` (and `pause`, `wait_key`) sends the changes to the VDP, five
  steps in every six frames, so the tempo is the module's. A program that
  calls `vsync()` every frame hears it without gaps.
* The second argument is the group of three channels (0–2, default 0):
  channels 0–2, 3–5 or 6–8. Sound effects on the other channels play
  alongside it; `beep` and `play` on the music's channels interfere with it.
* The Agon has no AY envelope: a voice that uses the envelope sounds at a
  steady volume.
* `music_stop()` and the end of `music_once` silence the music's channels.
* The compiler on the Agon (the IDE) does not take `.pt3` files yet.

See `examples/music.lz80n`.

---

## 18. The frame interrupt

```lua
word ticks = 0

interrupt frame             -- once every frame (60 times a second)
    ticks += 1
end
```

* The handler runs at every VBLANK, in front of MOS's own handler, with all
  registers saved. The main program goes on afterwards.
* Handlers should be **short**.
* Do not print text, draw or play sound from a handler: the VDP's command
  stream is shared with the main program.
* Functions called from the handler cannot also be called from the main
  program (static frames, see 7.1).
* The handler is taken out again when the program ends.

---

## 19. Memory, far arrays and files

| Construct | Description |
|-----------|-------------|
| `memory[addr]` | read / write a byte at a 16-bit address of the data segment |
| `addr(x)` → word | address of a variable, array, element or field |
| `dma_copy(src, dst, len)` | copy memory (`LDIR`) |
| `dma_fill(dst, len, value)` | fill memory |

```lua
dma_copy(addr(level), addr(backup[0]), 256)
dma_fill(addr(map[0]), 256, 0)
byte first = memory[addr(map[0])]
```

Variables, arrays and strings live in one **64 KB data segment**
(`$040000`–`$04FFFF`, chapter 22), so their addresses are 16-bit.

### 19.1 `far` arrays: data outside the data segment

Large data can live in the rest of the Agon's memory instead:

```lua
far byte level[22][720]                 -- 15840 bytes, outside the data segment
far word scores[10000]
far fixed curve[] = {0.5, 1, 1.5, 2}    -- initialisers work too
far byte map[64][64] = {{1, 1, 1}, {1, 0, 1}}

level[y][x] = 3
level[y][x + 1] += level[y][x]
scores[i] = scores[i - 1] + 10
```

* Element types: `byte`, `sbyte`, `word`, `sword`, `fixed`, `long`,
  `fixed16`, `bool`, `string` and structs (see below); one or more
  dimensions; at most 64 KB per array (a string takes 65 bytes, so at most
  1008 of them). Declared at the top level.
* The arrays follow the program in memory, up to `$0AF000` (the end of the
  Agon's memory is kept for MOS and for `file_run`). The values of an
  initialiser are part of the `.bin` file; arrays without one are cleared
  when the program starts.
* `far noinit byte buf[60000]` is not cleared: until the program writes its
  elements they hold whatever was in memory. It saves the time for large
  arrays that are filled before they are read. Such an array has no
  initialiser.
* An element is read or assigned like any array element, with a 24-bit
  address: it costs only a few cycles more than an ordinary array. The
  frame interrupt's handler may use `far` arrays too.
* A `far` element cannot be passed by reference or used with `addr()`; a
  whole row (`level[y]`) cannot be used on its own.

**Strings.** A `far` string is used like any string; reading it copies it
into a temporary first, so it costs a 65-byte copy:

```lua
far string lines[] = {"You are in a hall.", "A door leads north."}
far string log[1000]

log[n] = "turn " .. n
print(lines[room])
if find(log[k], "door") ~= NOT_FOUND then ... end
```

**Arrays of structs.** Any struct can be a `far` element:

```lua
struct Enemy
    sword x
    sword y
    byte hp = 3
    byte path[8]
end

far Enemy enemies[2000]                  -- 2000 * 13 bytes
far Enemy bosses[] = {{100, 50, 20}, {200, 50, 30}}

enemies[i].x += 2
enemies[i].path[k] = dir
if enemies[i].hp == 0 then ... end
```

* The fields are read and assigned one at a time (`enemies[i].x`), or a
  whole element is copied: `Enemy e = enemies[i]`, `enemies[i] = e`,
  `enemies[i] = {10, 20}`, `enemies[j] = enemies[i]`. When a loop changes
  several fields, copying the element out and back is faster than a 24-bit
  address for every field (see `examples/fireworks.lz80n`).
* An element cannot be passed to a function or given a method call: copy it
  into an ordinary variable first.
* Field defaults (`byte hp = 3`) are the starting values, so such an array
  is part of the `.bin` file like one with an initialiser (unless it is
  `far noinit`).

### 19.2 Files on the SD card

The file module reads and writes files on the SD card through the MOS API.
It is part of a program when it uses a name starting with `file_` or
`FILE_`.

| Function | Description |
|----------|-------------|
| `file_open(name, mode)` → byte | open a file: `FILE_READ`, `FILE_WRITE` (create or empty) or `FILE_APPEND`; a handle or `FILE_ERROR` |
| `file_close(h)` | close a file (or a folder) |
| `file_read(h, address, count)` → word | read up to `count` bytes to `address`; the number read, 0 at the end |
| `file_write(h, address, count)` → word | write `count` bytes from `address`; the number written |
| `file_getc(h)` → word | the next byte, or `FILE_EOF` at the end (buffered) |
| `file_seek(h, pos)`, `file_pos(h)` → long, `file_size(h)` → long | the position and the size |
| `file_exists(name)` → bool, `file_delete(name)` → bool | |
| `file_opendir(path)` → byte | open a folder (`"."`: the current one) for `file_readdir`; a handle or `FILE_ERROR` |
| `file_readdir(h, address)` → bool | the next entry into a 280-byte buffer: attributes (bit 4: a folder), the name ending with 0, time, date (2 + 2 bytes), size (4 bytes); false at the end |
| `file_exec(command)` → bool | run a MOS command, e.g. `file_exec("cd games")` |
| `file_run(name)` → bool | start another program in place of this one (does not come back; false if the file is not there) |
| `file_status` | the MOS error code of the last call (0: no error) |

```lua
byte h = file_open("scores.txt", FILE_WRITE)
if h ~= FILE_ERROR then
    string text = "hiscore " .. str(score) .. chr(10)
    file_write(h, addr(text) + 1, len(text))   -- a string's bytes follow its length
    file_close(h)
end

byte buf[280]
byte d = file_opendir(".")
while d ~= FILE_ERROR and file_readdir(d, addr(buf)) do
    -- buf[0]: attributes, buf[1..]: the name
end
if d ~= FILE_ERROR then file_close(d) end
```

File names may be long names and may contain folders (`levels/1.dat`).
Addresses are addresses of the data segment (any variable or array).

---

## 20. Inline assembly

```lua
function beep_vdu()
    asm
        ld a,7                     ; VDU 7: the bell
        rst.lis $10
    end
end
```

* The lines between `asm` and `end` are copied into the output unchanged
  and assembled by the built-in eZ80 assembler.
* The code runs in ADL mode with MB = `$04`: an instruction that reads or
  writes memory with a 16-bit address (`ld a,(label)`, `ld (hl),a` …)
  reaches the data segment; the assembler adds the `.SIS` suffix to it.
  Write `.lil` for a 24-bit access (`ld.lil a,(hl)`); calls, jumps and the
  stack are 24-bit.
* MOS is reached with `rst.lis $08` (the API) and `rst.lis $10` (VDU
  output).
* The compiler keeps no values in registers between statements, so an
  `asm` block may use `AF BC DE HL IX IY` and the shadow registers.
* It must keep `SP` and the stack balanced, must leave `MB` at `$04`, and
  must not change the interrupt mode.
* With `vdu_batch(true)` call `vdu_flush()` first, or write with
  `call rt_vdu` (A = the byte): `rst.lis $10` would overtake the collected
  commands.
* Use local labels (`.loop`) or unique names.
* The peephole optimiser never changes `asm` blocks.

To find the label of a variable, compile with `-S` and look at the `.asm`
file. Globals are named `g_<name>`, parameters `p_<function>_<name>`,
locals `l_<function>_<name>_<n>`.

---

## 21. Writing fast code

LZ80N compiles to native code, so most programs are fast without special
care. These rules help when every cycle counts:

1. **Use the smallest type.** `byte` operations are often half the cost of
   `word` operations.
2. **Constant multipliers and divisors are cheap.** `x * 10` becomes shifts
   and additions. `x / 10` and `x % 1000` (unsigned) become a multiplication
   by a reciprocal, with no division loop. Powers of two become shifts and
   `&`.
3. **Division by a variable is the most expensive basic operation** (a
   16-step loop). Avoid it in inner loops.
4. **`for` loops with step ±1** are the fastest loops.
5. **Prefer `fixed` to emulated floating point.** `fixed + fixed` is a single
   16-bit addition.
6. **Draw less.** Every drawing call is a VDP command sent over the serial
   link: a `fill_rect` is far cheaper than many `plot`s, and a picture
   already sent to the VDP (`draw_image`) is one short command. Count the
   commands of a frame, and batch them (`vdu_batch`, 14.3).
7. **Avoid long strings in inner loops.** Every string assignment copies the
   text.
8. **Check the generated code.** `lz80nc -S` writes the `.asm` file with the
   source lines as comments.

### Benchmarks

`benchmarks/benchmark.lz80n` times seven tasks (loop, arithmetic, prime
sieve, printing, strings, square root, pixel drawing). Details and results
are in `benchmarks/README.md`.

---

## 22. How a program runs

### 22.1 Startup

1. MOS loads the `.bin` file to `$040000` and starts it in ADL mode.
2. The registers MOS needs are saved, `MB` is set to `$04` (the data
   segment) and the stack is set up in the data segment.
3. The MOS system variables and keyboard map are found, the text cursor is
   switched off, the ink is white and the screen is cleared.
4. `far` arrays without initialisers are cleared, and the frame interrupt is
   installed when there is one (its handler can run before the main program
   has set the global variables: they are 0 until then).
5. The library modules used by the program are initialised (sound,
   sprites …); a program that uses graphics switches to its screen mode.
6. The main program runs.

When the main program ends (or calls `file_run`), the frame interrupt is
taken out, the cursor is switched on and the program returns to MOS.

### 22.2 Memory map

```
$040000         the MOS header (jp to the start, "MOS" at $040040)
$04xxxx         startup code and runtime library
                variables, arrays, strings (the data segment: MB = $04,
                16-bit addresses), then the 4 KB stack
                the main program and the functions (24-bit code: may go
                past $050000)
after the code  pictures (often compressed), samples, music and far arrays
$0AF000         kept for file_run (the loader of the next program)
```

Everything in the data segment must fit in its 64 KB: the assembler stops
with an error if it does not. Code, pictures and `far` arrays may use the
rest of the memory up to `$0AF000`.

### 22.3 Standard modules

Some libraries are written in LZ80N itself (sprites, graphics shapes,
palettes, sound, files). They are compiled in only when the program uses
them, so an unused library costs no memory. Functions the program never
calls are left out too (the methods of its classes stay).

### 22.4 The compiler

`lexer → parser → AST → type checks and eZ80 code → peephole optimiser →
built-in eZ80 assembler → MOS .bin`.

The test suite (`cargo test`) compiles small programs, runs them in a
built-in Agon emulator (the eZ80 in ADL mode, the MOS API, the VDP's text,
graphics, sprites and audio commands, the keyboard and the frame interrupt)
and checks the output, the screen and the VDP commands sent.

---

## 23. Limitations and roadmap

Not supported yet:

* more than 64 KB of variables, strings and the stack together (big tables,
  strings and arrays of structs belong in `far` arrays, 19.1)
* `.pt3` music in the compiler on the Agon (the IDE); `lz80nc` takes it
* compressed pictures in the compiler on the Agon: it stores them as they are
* interlaced PNG files, and initialiser lists of more than 4096 values, in
  the compiler on the Agon

Planned: an intermediate representation and register allocation in the
code generator (a register cache in the optimiser already drops the loads
of values that are still in a register).

---

## 24. Reference tables

### 24.1 Built-in functions

| Function | Chapter |
|----------|---------|
| `print`, `write`, `at`, `ink`, `cls` | 11 |
| `key`, `kempston`, `any_key`, `wait_key` | 12 |
| `vsync`, `pause`, `frames`, `random`, `seed`, `border`, `cpu_speed` | 13 |
| `layer2_clear`, `layer2_flip`, `layer2_mode`, `layer2_width`, `layer2_height`, `layer2_scroll`, `band_scroll`, `vdu_batch`, `vdu_flush`, `vdp_sync`, `plot`, `point`, `hline`, `vline`, `line`, `rect`, `fill_rect`, `circle`, `fill_circle`, `ellipse`, `fill_ellipse`, `triangle`, `fill_triangle`, `rgb`, `layer2_visible` | 14 |
| `draw_image`, `draw_image_part`, `image_width`, `image_height` | 14, 16 |
| `palette`, `palette9`, `palette_select`, `rgb9` | 15 |
| `sprite_load`, `sprite_picture`, `sprites_visible`, `sprites_hardware`, `sprite[n]`, `sprite_collision` | 16 |
| `beep`, `tone`, `noise`, `volume`, `sound_off`, `sound_reset`, `play`, `play_loop`, `playing`, `sound_wave`, `note_period`, `ay_write` | 17 |
| `sample_play`, `sample_loop`, `sample_stop`, `sample_playing` | 17.3 |
| `music_play`, `music_once`, `music_stop`, `music_playing` | 17.4 |
| `memory[]`, `addr`, `dma_copy`, `dma_fill`, `far` arrays | 19 |
| `file_open`, `file_close`, `file_read`, `file_write`, `file_getc`, `file_seek`, `file_pos`, `file_size`, `file_exists`, `file_delete`, `file_opendir`, `file_readdir`, `file_exec`, `file_run` | 19.2 |
| `len`, `sub`, `find`, `val`, `str`, `asc`, `chr`, `upper`, `lower` | 9 |
| `abs`, `min`, `max`, `clamp`, `sqrt`, `sin`, `cos`, `atan2`, `round` | 10 |

### 24.2 Built-in constants

| Constants | Values |
|-----------|--------|
| `BLACK BLUE RED MAGENTA GREEN CYAN YELLOW WHITE` | 0–7 |
| `BRIGHT_BLACK` … `BRIGHT_WHITE` | 8–15 |
| `KEY_A` … `KEY_Z`, `KEY_0` … `KEY_9`, `KEY_SPACE`, `KEY_ENTER`, `KEY_CAPS`, `KEY_SYM` | key codes |
| `JOY_RIGHT JOY_LEFT JOY_DOWN JOY_UP JOY_FIRE JOY_FIRE2` | joystick bits |
| `NOT_FOUND` | 255 |
| `TRANSPARENT` | `$E3` |
| `PAL_LAYER2` | the palette |
| `L2_256 L2_320 L2_640 L2_200` | screen modes |
| `FILE_READ FILE_WRITE FILE_APPEND FILE_ERROR FILE_EOF` | files |

### 24.3 Example programs

| File | Shows |
|------|-------|
| `hello.lz80n` | numbers, functions, `for`, colours |
| `move.lz80n` | keyboard and joystick, `at` |
| `classes.lz80n` | structs, classes, methods, arrays of objects |
| `inherit.lz80n` | constructors, inheritance, struct results, struct lists |
| `text.lz80n` | text output, 16 colours |
| `editor.lz80n` | a little text editor: 80 columns in 640 × 240 (8 × 8 letters of narrow pixels) or in 320 × 240 (a 4 × 8 VDP font, `VDU 23,0,&95`), MOS key events, files |
| `layer2.lz80n` | drawing, text and sprites over the graphics |
| `math.lz80n` | `fixed`, `sin`/`cos`/`atan2`/`sqrt`, double buffering |
| `palette.lz80n` | colour cycling |
| `hires.lz80n` | the 320 × 240 and 640 × 240 modes, palette changes |
| `scroll.lz80n` | the 320 × 200 mode, `layer2_scroll`, samples on two voices |
| `fireworks.lz80n` | 3000 sparks in a `far` array of structs, whole elements copied |
| `christmas.lz80n` | a Christmas demo: five parallax bands moved by the VDP (`band_scroll`, only the strip that comes in drawn), double-buffered and batched (60 FPS on the Agon), the sleigh, the moon and the snow from hardware sprites, music, FPS on the top line |
| `fps.lz80n` | an FPS meter for the real Agon: at the start it measures twelve set-ups (boxes, hardware or software VDP sprites, `vsync()` on / off, batched or not) and shows a table of pictures a second and the frames spent drawing, in `vsync()` and in `layer2_flip()`; then boxes and sprites by hand |
| `strings.lz80n` | strings and string functions, a scrolling ticker |
| `tables.lz80n` | array initialisers: menu, bar chart and colour tables, `/=` `%=` |
| `life.lz80n` | Game of Life on 2-D arrays, 2-D initialisers |
| `shapes.lz80n` | circles, ellipses, clipping, double buffering |
| `images.lz80n` | PNG pictures, transparency |
| `tiles.lz80n` | a map drawn from the tiles of one picture, `draw_image_part` |
| `banks.lz80n` | `far` arrays: a 16 KB cave map outside the data segment |
| `bignum.lz80n` | `long` and `fixed16`: big scores, 12!, a cannonball's path |
| `recursion.lz80n` | recursion: a fractal tree, the Towers of Hanoi, mutual recursion |
| `modules.lz80n` | a program in three files: `include`, `lib/screen.lz80n`, `lib/ball.lz80n` |
| `shooter.lz80n` | a little space shooter: player cut from a picture, five kinds of 16x16 pixel-art enemies, stars, sound, FPS on the top line; batched, the swap before `vsync()` (57–60 FPS on the Agon) |
| `shooter1.lz80n` | the same game with one screen buffer (no `layer2_flip`): the stars are hardware sprites too, 77 in all, so the program only moves sprites and draws nothing into the picture |
| `music.lz80n` | ProTracker 3 music (`music_play`, `music_once`, `music_stop`) |
| `sound.lz80n` | background music, `beep`, sound effects |
| `sprites.lz80n` | sprites, PNG assets |
| `composite.lz80n` | a big sprite made of several (`compose`, `attach`) |
| `benchmarks/benchmark.lz80n` | speed measurement |

---

## 25. The compiler and the IDE on the Agon

LZ80N also runs on the Agon itself: the compiler is written in LZ80N as
well, and `lz80nc` builds it for the Agon.

```sh
lz80nc --export-selfhost /path/lz80n   # the programs, the runtime files, the manual
```

Copy the folder to the SD card, then at the MOS prompt:

```
cd lz80n
load ide.bin
run
```

The folder holds the five programs (`ide.bin`, `lexer.bin`, `assets.bin`,
`codegen.bin`, `asm.bin`), `lib/` the runtime, the modules and the manual,
and `src/` the sources of the compiler. A program's includes and assets are
relative to its own folder.

The release archive `lz80n-<version>-agon-sdcard.zip` holds this folder ready
made, and AC, the Agon Commander (a file manager with two panels) as
`bin/ac.bin`: unpack it onto the SD card, and `ac` at the MOS prompt starts AC.

### 25.1 The LZ80N IDE

`ide.bin` is a full-screen editor in 80 × 30 text (640 × 240, 16 colours;
Ctrl+5 changes to 80 × 60 and back):
menus (File, Edit, Search, Build, Help), up to four open files in tabs,
syntax highlighting, line numbers, a scroll bar, a status line, and the
mouse with the VDP's pointer (click, drag to select, double click a word,
click a line number for the whole line or a tab for its file, the right
button opens a menu, the scroll bar pages and drags). It starts with a
splash screen (Help -> About shows it again). It shows two versions: the
IDE has one of its own, whatever the version of the language is.

| Keys | |
|------|---|
| cursor keys, Page Up / Page Down | move |
| Home / End | start / end of the line |
| Ctrl + Home / Ctrl + End (or Ctrl + cursor up / down) | top / end of the text |
| Backspace / Delete | delete back / forward |
| F10 | the menus |
| Esc | cancel |
| Tab | finish the name before the cursor; elsewhere indent the lines |
| Shift + Tab | unindent the lines |
| Ctrl + SPACE | finish the name before the cursor |
| F1 | the manual at the word under the cursor |
| Ctrl + N O S Q | new, open (the file browser), save, close |
| Ctrl + Shift + Q | exit to MOS |
| Ctrl + W / Ctrl + 1 2 3 4 | the next open file / the file of that tab |
| Ctrl + Z / Ctrl + Y | undo / redo |
| Ctrl + M A C X V K | mark, select all, copy, cut, paste, delete the line |
| Ctrl + - | comment the lines |
| Ctrl + I | format the code |
| Ctrl + F J P E G | find, find next, find previous, replace, go to a line |
| Ctrl + D / Ctrl + U | the definition of the word under the cursor / the functions |
| Ctrl + 9 / Ctrl + 0 | set or clear a bookmark / the next bookmark |
| Ctrl + B / Ctrl + R | compile / compile and run |
| Ctrl + 5 | 28 or 58 lines of text on the screen |
| Ctrl + L / Ctrl + H | the build output / the manual at the word under the cursor |
| Ctrl + Shift + P M E F O | save the project, main program, export, find in all files, open the file in the line |

**Files.** Up to four files are open; their tabs are on the right of the
menu bar (the open one highlighted, `*` after a file with changes, the
main program in brackets). File -> New (Ctrl+N) and Open (Ctrl+O) open a
new tab; a file that is open already just shows its tab. Ctrl+W goes to the
next tab, Ctrl+1 to 4 to that tab, a click on a tab too. File -> Close
(Ctrl+Q) closes the file. A file with changes asks first: **Save the
changes?** Y saves it (a new file asks for a name), N drops the changes,
Esc cancels. With four files open, New and Open replace the open file, with
the same question. File -> Exit (Ctrl+Shift+Q) goes back to MOS, asking the
same about every file with changes. File -> Save all saves every file with a name. The first
save of a file in a run keeps the old file as `name.bak`. File -> Recent
files lists the last 8 files opened (kept in `ide.rec`). A file can have up to
2000 lines; the open files share 160 KB for their text (a line takes 64
bytes for every 64 characters: with lines of usual length about 2500
lines together). A file that does not fit is loaded in part, and the IDE
neither saves nor compiles it: close a file and open it again.

**The screen** shows 28 lines of text in tall letters, or 58 in letters half
as high: Edit -> 58 lines / 28 lines (Ctrl+5). The IDE keeps the choice in
`ide.cfg`.

**Undo.** Edit -> Undo (Ctrl+Z) undoes the last change, Edit -> Redo
(Ctrl+Y) does it again; the IDE keeps 4 KB of changes. Typing is
undone a word at a time, a run of deletes at once, the other commands
(paste, cut, replace all, format ...) one each. When the changes are undone
to the saved text, the `*` goes. A change bigger than that cannot be undone
(the status line says so).

**Typing.** ENTER keeps the indentation of the line, one level (4 spaces)
more after the first line of a block (`function`, `if ... then`, `else`,
`while ... do`, an open bracket ...). `end`, `else` or a closing bracket
typed alone on a line goes back to the indentation of its block. Edit ->
Indent (Tab) and Unindent (Shift+Tab) move the lines of the selection (or
the cursor's line) by 4 spaces; Edit -> Comment (Ctrl+-) puts `-- ` before
them, or takes it away when they all have it.

**Finishing names.** Tab (or Ctrl+SPACE) behind the first letters of a name writes the rest,
or shows a list of the names that begin like this, functions with what they
want: the cursor keys choose, ENTER takes one, more letters make the list
shorter, Esc closes it. It knows the library, the open files and what they
include, and behind a point the fields and methods of the variable. When you
stop typing for a moment, the last row shows what the function around the
cursor wants, with the next argument marked, or names of the library that
begin like the word. Where no name begins, Tab indents the line.

**Search.** Find (Ctrl+F) selects the match (typing replaces it); Ctrl+J
and Ctrl+P find the next and the previous one, around the end of the text.
Letters match in any case unless Search -> Match case is on. Replace
(Ctrl+E) asks for the text and the new text, then at each match: Y replaces
it, N goes to the next one, A replaces all of them in the text, Esc stops.
Search -> Definition (Ctrl+D) goes to the `function`, `struct`, `class`,
`interrupt`, `const` or `asset` that defines the word under the cursor: in
this file, the other open files, then in the files the program includes
(opened in a tab). Search -> Functions (Ctrl+U) lists the functions,
structs, classes and interrupt handlers of the file; ENTER goes to one.
Bookmarks (Ctrl+9 sets or clears one, Ctrl+0 goes to the next) are shown by
`>` in the line numbers. A bracket at the cursor and its pair, and a block
word (`function`, `if`, `do` ... and its `end`), are highlighted.

**Compile** (Build -> Compile, Ctrl+B) saves the files with changes and
starts the compiler; it comes back to the IDE with the result and the same
files open (a new file's text is kept too). The program compiled is the main
file when the open file is one it includes, else the open file. While it
works the compiler shows its messages (and the time of each stage) in a
window; the IDE shows them again afterwards (Build -> Build output,
Ctrl+L). An error is in red and puts the cursor on its line (in an included
file it opens that file in a tab). **Compile & run** starts the program when
it compiled; when the program ends it says "Press a key to go
back", and after a key the IDE comes back with the files as they were. (A
program that never ends goes back only with a reset.)

**Projects.** A project keeps together what belongs to a program: its main
program, the open files and the line of each. File -> Save project (Ctrl+Shift+P)
asks for a name the first time and writes `name.prj`; open that file as any
other (File -> Open, Recent files) and everything is back as it was. While a
project is open the status line shows its name, and Compile and Run always
take the main program, whichever file you are in. Build -> Main program
(Ctrl+Shift+M) makes the open file the main program. File -> Close project saves
the files, writes the project and closes them. The project file is text, with
paths that begin at its own folder, so the folder can be moved or copied.

**The finished program.** Build -> Export (Ctrl+Shift+E) compiles the program and
puts it under its own name into the folder `export` beside its source
(`game/main.lz80n` gives `game/export/main.bin`), with a copy of the folder
`data` beside the source when there is one: keep the files there that the
program opens while it runs. Pictures and sounds declared with `asset` are in
the program already.

**Find in all files.** Search -> In all files (Ctrl+Shift+F) looks for a text in
the main program, in every file it includes and in the open files, and lists
the lines (at most 255); ENTER goes to one. Files with changes are searched as
they are on the screen.

**What a line names.** Search -> File in line (Ctrl+Shift+O) opens the file whose
name is in quotes in the cursor's line: an included source opens in a tab, a
`.png` picture or a `.spr` sheet is shown, a `.wav` is played; after it a key brings the IDE back.

**Edit -> Format code** (Ctrl+I) indents every line by its blocks, 4
spaces a level: `function`, `if`, `while` / `for` ... `do`, `struct`,
`class`, `interrupt` and `asm` open a level, `end` closes it, `else` and
`elseif` stand one level back, and the lines inside open brackets (a
`{...}` list over several lines) are one level in. It also removes the
spaces at the line ends. The lines of an `asm` block stay as they are;
strings and comments do not count. The status line tells how many lines
changed, or that a block or a bracket is not closed.

**File -> Open** is a file browser: the folders and the program files
(`.lz80n`, `.asm`, `.txt`, `.md`, `.bas`, `.log`) of a folder with their
sizes, folders first; ENTER or a double click opens one, a letter jumps to
the names starting with it, `<type a name>` asks for a name.

**Help -> Language manual** opens the language help: a reference with a page
for each subject (types, strings, drawing, sound, files, error messages,
recipes ...), where every function, keyword and constant has its description,
parameters and a small program, then the chapters of this manual. Left /
right go to the previous / next topic, ENTER opens what the line names (a
line of the contents, a word under "See also"), Backspace goes back, C shows
the contents, I the index of all words, F finds a text in all topics and N
finds it again. F1 (or Ctrl+H) opens the help of the word under the cursor. The topics
are files on the SD card (`lib/help/`); only the one on the screen is in
memory. The menu opens the help where you left it.
With the mouse: the bar at the top (Back, Contents, Index, Find, Previous,
Next, Close), a second click on a line opens it, the right button goes back.

### 25.2 The stages

The compiler runs as stages, each a MOS program that starts the next one:
`lexer.bin` (tokens, includes and modules) -> `assets.bin` (pictures,
sprite patterns and samples; only when the program has assets) -> `codegen.bin` (the
assembly, `out.asm`) -> `asm.bin` (the program, named after its source
and next to it: `examples/christmas.lz80n` gives `examples/christmas.bin`;
`out.bin` without the IDE). By hand, without the IDE:
save the program as `in.lz80n`, then

```
load lexer.bin
run
```

Errors go to `codegen.err`, `asm.err` or `assets.err`; `build.log` has the
messages of the stages, which also appear on the screen. A small program
takes about 1.5 seconds (plus loading the stages from the SD card). The
core of the runtime comes assembled (`lib/rt_core.bin`), so the assembler
assembles only the program and the parts of the runtime it uses. Only
the functions the program can call are compiled (a module has many it does
not use), and the standard modules come lexed (`lib/*.tok`).

Limits: a program of up to 8000 tokens, 5200 syntax tree nodes, 1500
names and 14000 bytes of names and texts, the modules it uses included
(the compiler's own sources are larger: it does not compile itself on the
Agon). The examples fit: the largest need about 9000 bytes.

The language is the same as with `lz80nc` on a PC (`selfhost/README.md`
lists the details).
