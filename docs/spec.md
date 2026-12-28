# LZ80N 1.0 - implemented language and decisions

This is the *working* specification for what `lz80nc` 1.0 implements for
the Agon Light and the Agon Console8. It turns the open questions of the
design document into concrete (and revisable) decisions. Anything not
listed here is not implemented yet.

## Toolchain

* Host cross-compiler written in Rust (`compiler/`, binary `lz80nc`).
* Output: eZ80 assembly (`.asm`, `DEVICE AGON`), assembled by the built-in
  eZ80 assembler (`compiler/src/asm/`) into a MOS executable (`.bin`,
  loaded and started at `$040000` in ADL mode, the `MOS` header at
  `$040040`).
* `lz80nc prog.lz80n [-o out.bin] [-S] [-O0] [--sym]` — `-S` stops after
  the `.asm`; an `.asm` input is assembled as it is.

## Lexical

* Line comments `-- ...`, block comments `--[[ ... ]]`.
* Integers: `123`, `0x7F`, `$7F`, `0b1010`, `_` separators allowed.
* Decimal literals `1.5` are `fixed` (see below).
* Strings `"..."` with `\n \t \\ \" \0` escapes, up to 255 characters.
* Character literals `'a'`, `'\n'` are integer constants (the ASCII code).
* Newlines and indentation are insignificant; blocks end with `end`.

## Types

| Type    | Size | Notes |
|---------|------|-------|
| `bool`  | 1    | 0 / 1; not interchangeable with integers |
| `byte`  | 1    | unsigned |
| `sbyte` | 1    | signed (two's complement) |
| `word`  | 2    | unsigned, little endian |
| `sword` | 2    | signed |
| `fixed` | 2    | signed 8.8 fixed point: -128 .. 127.996, step 1/256 |
| `string` | 65  | up to 64 characters (length byte + text), copied by value |
| `long`  | 4    | signed 32-bit (see 32-bit types) |
| `fixed16` | 4  | signed 16.16 fixed point |

### Fixed point (`fixed`)

There is no floating point: the eZ80 has no FPU and a software float costs
hundreds to thousands of cycles per operation. `fixed` is a 16-bit
8.8 number (raw value / 256), which is what games use for smooth
movement, speeds and gravity.

* Literals with a decimal point are `fixed`: `1.5`, `-0.25`, `0.1` (stored
  rounded: 0.1 is 26/256 = 0.1016, so ten times 0.1 is 1.02).
  `const G = 0.2` declares a fixed constant.
* Integer constants adapt: `f + 1`, `f > 2`, `fixed v = 0`.
* Integer *variables* never mix implicitly with `fixed` in `+ - %` and
  comparisons: write `fixed(n)`. Exceptions, because they are exact and
  cheap: `fixed * integer`, `integer * fixed` and `fixed / integer` are
  plain 16-bit operations (`v * 2` is one `ADD HL,HL`).
* `fixed * fixed` and `fixed / fixed` use runtime routines (`MLT`
  based; results truncated toward zero, overflow wraps, `/ 0` gives 127.99).
* Conversions: `fixed(n)` from an integer; `sword(f)`, `byte(f)` … floor;
  `round(f)` → `sword` rounds half up.
* `print`/`write` show up to two decimals: `1.5`, `-0.38`, `3`.
* Bitwise operators and `~` are not allowed on `fixed`; `<< >>` scale by
  powers of two.

### Math functions

| Call | Types | |
|------|-------|---|
| `abs(x)` | any number | type of `x` |
| `min(a, b)`, `max(a, b)` | any numbers | common type |
| `clamp(x, lo, hi)` | any numbers | `min(max(x, lo), hi)` |
| `sqrt(x)` | integer → `byte`; `fixed` → `fixed` | bit-by-bit square root (negative fixed → 0) |
| `sin(a)`, `cos(a)` | `byte` angle → `fixed` | 256 units per turn (64 = 90°), table lookup |
| `atan2(y, x)` | `sword` or `fixed` → `byte` angle | 0 = +x, 64 = +y; ~1 unit precision |
| `round(f)` | `fixed` → `sword` | |
| `random(n)` | | see hardware intrinsics |

With constant arguments `abs`, `min`, `max` and `clamp` are folded at
compile time. The sine and arctangent tables (≈ 0.6 KB) are only included
when `sin`, `cos` or `atan2` is used. Angles fit in a `byte`, so they wrap
around for free: `angle += 1`.

### Arithmetic rules (decided)

* All integer arithmetic **wraps** (modulo 2^8 / 2^16). No overflow traps.
* An operation is evaluated at the width of the **destination** (the
  variable, parameter or return type it flows into), never narrower than its
  operands. So `function add(byte a, byte b) -> word  return a + b  end`
  widens `a` and `b` to 16 bits first and `add(200, 100)` is `300`.
* Signedness: an operation is signed if any operand or the destination is
  signed. Byte→word widening sign-extends signed values, zero-extends
  unsigned ones.
* Implicit **widening** is allowed; implicit **narrowing** is an error.
  Use a cast: `byte(w)`, `sbyte(x)`, `word(x)`, `sword(x)` (truncates).
  Same-width signedness changes (`word` ↔ `sword`) are implicit.
* Integer constants are untyped and take the type of the context; they
  must fit (8-bit: -128..255, 16-bit: -32768..65535).
* Division truncates toward zero; `%` takes the sign of the dividend.
  Division by a constant zero is a compile error; at run time `x / 0`
  gives `$FFFF` (remainder = dividend).
* Shift counts use the low 5 bits; `>>` is
  arithmetic for signed and logical for unsigned types.
* Conditions must be `bool` — Lua's "0 is true" rule is deliberately **not**
  adopted; write `x ~= 0`.

Operator precedence (low → high): `or`, `and`, comparisons
(`== ~= != < <= > >=`), `|`, `~` (xor), `&`, `<< >>`, `+ -`, `* / %`,
unary (`- not ~`).

## Declarations and statements

```lua
byte lives = 3          -- typed variable
var x = 1000            -- inferred (word)
const SPEED = 2         -- compile-time constant (folded)
byte buf[64]            -- fixed-size array
byte t[] = {1, 2, 3}    -- initialised array (size from the list)
byte m[4][8]            -- multi-dimensional (up to 4), m[y][x], row-major
far byte big[20000]     -- array outside the data segment (24-bit addresses)

x = x + 1               -- also += -= *= /= %= &= |= <<= >>=
if c then ... elseif d then ... else ... end
while c do ... end
for i = a, b [, step] do ... end   -- inclusive; step is a nonzero constant
break
return [expr]
asm ... end             -- raw eZ80 assembly lines
```

* Top-level declarations are globals, visible to all functions.
  Declarations inside blocks are local to the block.
* Uninitialized scalar variables are zero-initialized; arrays start at zero
  when the program is loaded.
* Array initializers `{...}`: compile-time constants of the element type
  (strings: literals / string constants). Missing values are 0 / `""`.
  Globals: the values are emitted as data (no code). Locals: copied from a
  constant table with `LDIR` each time the declaration runs. `name[]`
  takes the size from the list. Arrays of structs: one `{...}` per
  element (fields in order, nested lists for nested structs / array fields).
  Multi-dimensional: nested lists are rows (`{{1,2},{3,4}}`) or one flat
  list; only the first size may be `[]`.
* `asset name = image("file.png")`: a picture (<= 256 x 255) converted to
  RGBA2222 pixels, stored after the code (24-bit `dl` address in its
  descriptor `a_NAME`: flags, buffer id, width, height, address,
  length). The pixels are compressed with the VDP's own compression
  (TurboVega's; `compiler/src/compress.rs`) when that makes them smaller:
  flags 1 loaded, 2 compressed, 4 opaque. A compressed picture goes into
  buffer `$4FFF` and the VDP unpacks it into the picture's buffer
  (`VDU 23,0,&A0,buf;&41,&4FFF;`, then `$4FFF` is cleared). The self-hosted
  compiler does not compress. On first use it is sent to the VDP as a bitmap (buffer commands
  `VDU 23,0,&A0`), as `VDU 23,27,&21,w;h;3` (the VDP's native format,
  copied without an alpha test: about 2-3 times faster) when it has no
  transparent pixel, else `...;1` (RGBA2222); `draw_image(name, x, y)` then draws it (clipped,
  transparent pixels skipped); `draw_image_part(name, x, y, sx, sy, w, h)`
  draws the w x h rectangle at (sx, sy) of the picture (x, y: sword; the
  rest word; clipped to the picture, then like a whole picture);
  `image_width` / `image_height` are compile-time constants.
* `far` arrays (top level, numeric/bool elements incl. `long`/`fixed16`, strings or structs,
  <= 64 KB): after the code
  and the pictures. Arrays with an initialiser are part of the image;
  the others are `far_NAME equ __program_end + offset` and are cleared at
  startup, except `far noinit` arrays (no initialiser; they hold garbage
  until written; `noinit` is a word only after `far`). The end of the
  last one is checked against `$0AF000` (`ASSERT`). Element access: the
  16-bit byte offset is widened to 24 bits and added to the base
  (`ld.lil hl,far_NAME / add.lil hl,de`, a constant index folds into one
  `ld.lil hl,far_NAME+off`), then `.lil` loads / stores. Values are
  evaluated before the address. No place()/by-ref/addr() for far elements. A whole far struct is copied
  with `ldir.lil` (`copy_hl24_to`: a 16-bit data address is made 24-bit
  with `rt_far_addr` and base `$040000`); a value that is built (a list, a
  constructor, a function) is built aside first. A far string is read by
  copying its 65 bytes into a statement temporary (`ld.lil de,t / ldir.lil`),
  and written from a temporary (`rt_scopy` cuts it to 64 characters).
* Reserved names: keywords, type names, `self`, built-in functions, built-in
  constants, and the public names of the standard modules (always, even
  when the module is not used) plus the `snd_` prefix
  (`prelude::LIBRARY_NAMES`). Field and method names are not restricted.
  See the manual, section 3.5.
* `for`: the loop variable is a new local typed from the bounds; the end
  value is evaluated once; the loop never overflows (`for i = 0, 255` on a
  `byte` runs exactly 256 times). Integer types up to `long` (a `long`
  loop compares the 32-bit distance to the end with the step); `fixed16`
  bounds are an error.
* Array indexes are not bounds-checked at run time; constant indexes are
  checked at compile time.
* Compound assignment to `a[expr]` evaluates `expr` twice.

## Structs and classes

```lua
struct Vec2
    sbyte x
    sbyte y
end

class Ball                 -- a class is a struct with methods
    byte x = 16            -- field defaults: compile-time constants
    Vec2 vel               -- nested struct
    byte trail[8]          -- array field (size: any constant expression)

    function move() -> bool
        self.x += self.vel.x
        return self.x > 31
    end
end

Ball balls[3]              -- arrays of structs
balls[i].vel.x = -1
if balls[i].move() then ... end
```

* Type names start with an upper-case letter. A struct may contain
  primitives, arrays, and previously declared structs (not itself).
* Layout is **packed** in declaration order, no padding.
  `struct PlayerState  word x  word y  byte health  byte lives  end` is 6 bytes.
* **Value semantics for storage**: every struct variable owns its storage;
  `a = b` copies the whole struct (`LDIR`).
* **Reference semantics for parameters**: struct/class parameters, and
  `self`, are passed by address (2 bytes), so a function can modify the
  caller's object (like Lua tables). Struct values are returned through a
  static buffer per function (`r_<fn>`, HL = its address); the caller copies it.
* **Struct values**: `{...}` lists (constant: an image in the data, else
  field by field) and constructors `T(args)`: the default image `sd_T` is
  copied in, then `init(args)` is called if `T` has one, else the args go
  to the fields in order. Temporaries are hidden static (frame) variables.
* Field defaults are stored each time the declaration executes (globals at
  their place in the main program, locals on every entry to the block).
  Without defaults, globals start at zero.
* Methods are ordinary functions with a hidden first parameter `self`;
  `obj.m(args)` is a direct `CALL`. `class B extends A`: A's fields come
  first at the same offsets, methods are inherited unless redefined;
  `super.m()` / `A.m(obj)` call a given version. A `B` is accepted where an
  `A` is expected. Binding is static: no virtual dispatch.
  Inside a method, fields are always accessed via `self.`.
* Address computation picks the cheapest form: constant offsets fold
  into the address at assembly time; a `byte` index into an array of
  non-power-of-two-sized elements uses one `MLT`.

## Strings

```lua
string name = "Agon"
string s = "Hello, " .. name .. "! " .. 42     -- numbers are formatted like print
if s ~= "" and find(s, "Agon") ~= NOT_FOUND then print(upper(s)) end
```

* A `string` variable, field or array element holds up to **64**
  characters: a length byte followed by the text (65 bytes). There is no
  heap and no garbage collector; longer results are **truncated** at 64.
* Assignment copies the text (`a = b`, `a = "x" .. a` are safe: the
  right side is built in a temporary first). Globals start empty, locals
  are emptied on each entry to their declaration.
* `..` concatenates (precedence between shifts and `+ -`, as in Lua).
  Numbers, `fixed` values and bools on either side are converted to text.
* `==`, `~=`, `<`, `<=`, `>`, `>=` compare in dictionary (byte) order.
* String parameters are passed **by reference** (like structs): a function
  that assigns to its parameter changes the caller's variable.
  Functions can return strings (`-> string`); the result lives in a
  per-function buffer and is copied by the caller when needed (as an
  argument too: `f(g(a), g(b))`).
* Positions are 0-based.
* `const TITLE = "text"` declares a string constant.
* String **literals** (and constants) may be up to 255 characters, so long
  texts and tunes can be printed or played directly; storing one in a
  `string` variable keeps the first 64 characters.

| Function | Result | |
|----------|--------|---|
| `len(s)` | byte | number of characters |
| `sub(s, from, count)` | string | substring; clipped to the end of `s` |
| `find(s, t)` | byte | first position of `t` in `s`, `NOT_FOUND` (255) if absent |
| `val(s)` | sword | leading decimal number (`"-45"` → -45, `"7up"` → 7, `""` → 0) |
| `str(x)` | string | number / fixed / bool as text, like `print` |
| `asc(s, i)` | byte | character code at `i` (0 outside the string) |
| `chr(c)` | string | one-character string |
| `upper(s)`, `lower(s)` | string | ASCII letters converted |

`print` and `write` accept string expressions. Internally the print
routines write through a redirectable output (`rt_emit`), so formatting a
number into a string and printing it use the same code.

## Sound (standard module)

**9 channels** on the VDP's audio system (channels 0..8, `VDU 23,0,&85`).
For the notation they form three groups of three (channel = group × 3 +
voice), each with the registers of a three-voice sound chip: tone periods
(0..5), noise period (6), mixer (7) and volumes (8..10). `rt_ay_write`
keeps the registers and sends a channel's waveform (square / noise),
frequency (109375 / period Hz) and volume (logarithmic table) when they
change.

| Call | |
|------|---|
| `tone(ch, period)` | square wave; frequency = 109375 / period Hz (period 1..4095) |
| `noise(ch, period)` | noise, period 0..31 (one noise setting per group) |
| `volume(ch, v)` | 0..15 |
| `sound_wave(ch, w)` | the waveform of the channel's tone: 0 square (the default), 1 triangle, 2 sawtooth, 3 sine (`VDU 23,0,&85,ch,4,w`, sent at the next change; `rt_snd_tw`). A sine or a triangle sounds much quieter than a square at the same volume, and the volumes are logarithmic (15 = 127, 13 = 68, 11 = 34, 9 = 17) |
| `sound_off(ch)`, `sound_reset()` | silence one channel / everything (also stops tunes) |
| `note_period(n)` → word | period of note `n` = octave × 12 + semitone (C4 = 48, A4 = 57 = 440 Hz) |
| `beep(ch, note, frames)` | play a note for a number of frames, **without waiting** |
| `play(ch, tune)` / `play_loop(ch, tune)` | play a tune in the background (once / repeating) |
| `playing(ch)` → bool | a beep or tune is still running |
| `ay_write(chip, reg, value)` | raw register write (group 0..2, register 0..10) |

Tunes use a notation close to BASIC's `PLAY` command:

| | |
|---|---|
| `c d e f g a b` | note; `#` or `+` sharp, `-` flat; an optional length in frames: `c8` |
| `r` | rest (same length rules) |
| `o4` | octave 0..8 (default 4) |
| `>` `<` | octave up / down |
| `l10` | default note length in frames (default 10; 60 frames = 1 s) |
| `v12` | volume 0..15 (default 12) |
| `~4` | fade: every following note's volume drops by 1 every 4 frames, like a bell's (`~0`, the default: held); done by the driver, which sends the volume (`snd_dec`, `snd_dc`, `snd_cv`) |

Other characters (spaces, `|`) are ignored. The last frame of each note is
silent so repeated notes stay separate. A tune may be up to 255 characters;
`play` copies it, so it can be a temporary string.

`beep` and tunes run in the background: the sound driver `sound_tick`
(written in LZ80N, `compiler/src/prelude.rs`) runs from `vsync()` once for
every frame since its last run (the VDP command stream cannot be used from
an interrupt). The driver's functions must not be called from the main
program (compile-time check).

## Samples (built-ins)

`asset s = "file.wav"`: uncompressed PCM, 8/16 bit, any number of channels
(up to 255 in the self-hosted compiler), 1..65535 Hz; converted to 8-bit
unsigned mono (channels mixed: the mean of the signed values, 16-bit
values by their high byte), the rate kept (`assets::wav_to_sample`). The
bytes are `a_NAME_pcm` after the code; the descriptor `a_NAME` in the data
segment: loaded flag (db), VDP buffer `$6000 + n` (dw), rate (dw),
address (dl), length (dl), length in frames of 1/60 s (dw, at most 32767).

| Call | |
|------|---|
| `sample_play(s[, v])` / `sample_loop(s[, v])` | voice `v` 0..2 (default 0; a constant is checked, a larger value is 2) = channel 9 + v; channels 9..11 are enabled at the first play; upload on first use (`VDU 23,0,&A0` blocks of 32K, then `VDU 23,0,&85,ch,5,2,buf;9,rate;`), select it (`4,8,buf;`), play at volume 127 for duration 0 (once) / -1 (until stopped) |
| `sample_stop([v])` | volume 0 on the voice's channel; no argument: all three |
| `sample_playing([v])` → bool | after `sample_loop`: true until `sample_stop`; after `sample_play`: `frames()` has not reached the start + its length in frames; no argument: any voice |

Runtime: `SMP` / `SMP_DATA` (`rt_smp_*`), compiled in when one of the
four is used.

Tracker music: `asset m = "file.pt3"` is rendered by `pt3::encode_agon`
after the code (`a_m_mus`): `r, v` = register r (0..10) = v, `128 + n` =
wait n steps (1..126), `255` = end; a voice using the AY envelope gets
volume 13. Descriptor in the data segment: `dl stream; dl loop step`.

| Call | |
|------|---|
| `music_play(m[, g])` / `music_once(m[, g])` | group `g` 0..2 (default 0) of `rt_ay_write`; loops from the loop step / stops at the end |
| `music_stop()` | stop; mixer `$3F`, volumes 0 on the group |
| `music_playing()` → bool | `rt_mus_on` |

Runtime: `MUS` / `MUS_DATA` (`rt_mus_*`), with `SND`; `rt_snd_tick` runs
`sound_tick` and `rt_mus_frame` (five steps in six frames) for every frame
`rt_snd_run` counts. The self-hosted compiler rejects `.pt3`.

## Assets

```lua
asset sheet = "assets/sprites.png"   -- path relative to the source file
```

Converted at compile time and embedded in the program:

* `.png` → sprite patterns. The image (width and height multiples of 16) is
  cut into 16×16 cells left-to-right, top-to-bottom, converted to RGBA2222
  (alpha < 128 → transparent). At most 64 patterns.
* `.spr` → raw 8-bit RRRGGGBB patterns (multiple of 256 bytes, `$E3`
  transparent), converted the same way.
* anything else → raw bytes.
* `image("file.png")` → a picture (see Declarations).

## Sprites (standard module)

The sprite module is written in LZ80N (`compiler/src/prelude.rs`) and is
compiled in automatically when the program uses one of its names.

```lua
sprite_load(0, sheet)                 -- patterns 0.. as VDP bitmaps
sprites_visible(true, false)          -- sprites on
sprites_hardware(true)                -- hardware sprites (the default)
sprite[0].position(152, 200)          -- 128 sprites: sprite[0]..sprite[127]
sprite[0].show(0)                     -- pattern 0, visible
sprite[1].mirror_x = true             -- change fields ...
sprite[1].update()                    -- ... then send them
```

`Sprite` fields: `x`, `y` (word, 9 bits: 448..511 = -64..-1; in `L2_256`
the 256×192 picture starts at 32,32, in the other modes 0,0 is the top
left of the screen; in `L2_640` x is doubled), `pattern`, `palette`
(unused), `visible`, `mirror_x`, `mirror_y`, `rotate`, `scale` (0–3: ×1,
×2, ×4, ×8), `id` (read-only). Methods: `position(x, y)`, `show(pattern)`,
`hide()`, `update()`, `overlaps(other)` → bool (the 16 << scale squares of
two visible sprites overlap, no wrapping). `sprite_collision()` → bool:
any two visible sprites overlap (as `overlaps`). `sprites_hardware(on)`:
hardware sprites (on by default) or software sprites, for the sprites
defined so far and the ones defined later.

`sprite_picture(p, img)`: pattern `p` (0..63) is the whole picture of
an image asset (`asset img = image("file.png")`, at most 255×255): a sprite
of any size, one VDP bitmap. It is uploaded on first use as RGBA2222
(format 1, also when it has no transparent pixel: native bitmaps cannot be
sprite frames) into the picture's own buffer (`$5000 + n`, shared with
`draw_image`). Mirroring, rotation and scaling do not apply to it, and
`overlaps` still takes 16 << scale squares. Use it for big sprites: the VDP
walks every active sprite for every line it sends out, so a picture made of
many 16×16 sprites on the same lines (8 × 3 for a sleigh) can make the
picture shake on the hardware; one big sprite costs the line one sprite.
(`rt_sprite_picture`, `rt_spr_img`; the upload is `rt_spr_picup` in the
pictures' runtime.)

Hardware sprites: `VDU 23,0,&F8,2;1;` (the VDP's test flag 2) before the
first sprite, then `VDU 23,27,19` for every sprite as it is defined
(`sprites_hardware(false)`: `VDU 23,27,20` for the defined ones). The VDP
puts them on each line of the picture as it sends it out (VDP 2.13.1 or
newer; an older VDP ignores the commands and keeps software sprites):
nothing is saved, put back or drawn again, and they are always over the
graphics and the text.

VDP sprites (`VDU 23,27`): a pattern is a 16×16 RGBA2222 bitmap; mirrored,
rotated and scaled variants are made on first use into buffer
`$4000 + variant * 64 + pattern` (variant = scale << 3 | mirror_x << 2 |
mirror_y << 1 | rotate). Changes are shown at the next `vsync()`
(`VDU 23,27,15`). `update()` sends only what differs from what the VDP
has: the selection (`VDU 23,27,4`) when another sprite was selected, the
frame when the bitmap changed (every sprite keeps up to 16 bitmaps it had
as VDP frames and shows an old one with `VDU 23,27,10,k`; the frames are
cleared only when full or not known: clearing them and adding a bitmap on
every change slows the VDP down more and more), the move (`13`) when the position changed
and the sprite is shown, show / hide (`11` / `12`) when the visibility
changed (also after a new frame). A mode change or `cls()` forgets it all.
With software sprites in a double-buffered mode all the sprites are
active on the VDP only for the swap: `VDU 23,27,7,n` just before `VDU 23,0,&C3`, `VDU 23,27,7,1` right
after it (an active sprite is drawn again after every drawing command;
not 0, which removes the VDP's sprite list while its scanline interrupt
may be reading it, and crashed the VDP within seconds); hardware sprites
stay active. `cls()` and mode changes switch the sprites back on.

`compose(cols, rows)` and `attach(dx, dy, pattern)`: composed sprites, as the
relative sprites of the Next, worked out by the library (`spg_send`): every
part is sent as a VDP sprite with its own place, pattern and variant when the
first sprite's `update()` runs. `cols` = 0: attached, `x`, `y` are the offsets.

## Graphics (standard module)

A 64-colour VDP mode with pixel coordinates (`VDU 23,0,&C0,0`) and a
palette where entry n is the RRGGBB colour n; colours are written as
RRRGGGBB and shown by dropping the low bit of red and green.
`TRANSPARENT` (`$E3`) draws black.

| Call | |
|------|---|
| `layer2_mode(m)` | `L2_256` (256×192 at 32,24 of 320×240, mode 8), `L2_320` (320×240, mode 8), `L2_640` (640×240, mode 3), `L2_200` (320×200, mode 12, 25 text rows); mode + 128 (double buffered) when the program uses `layer2_flip` (not for 640×240). `rt_l2_modes`: 16 bytes a mode (width, height - 1, text rows, origin, viewport) |
| `layer2_scroll(dx, dy)` | `VDU 23,7,2,direction,pixels` for x and y (graphics viewport); the VDP fills the strip with the text background, so it is set to the last `layer2_clear` colour (`rt_l2bg`, 0 after a mode change) around it |
| `layer2_clear(c)` | fill the screen (the picture's area in `L2_256`) |
| `layer2_flip()` | double buffering: `VDU 23,0,&C3` (the text is redrawn into the new buffer: only its rows with text; in `L2_256` the rows outside the picture only at the two flips after a change). With `vdu_batch` the batch goes with the swap, and no VSYNC callback is used |
| `band_scroll(y, h, dx)` | two moves and `VDU 23,0,&9D` (a graphics viewport around rows `y` … `y + h - 1`, not VDU 24, which makes the VDP send its mode packet), `VDU 23,7,2,direction,pixels`; the viewport is left (`rt_vp_nar`) until a drawing that needs the whole screen sets it again (`rt_vp_chk`: PLOT, CLG, `layer2_scroll`); `draw_image_part` leaves its viewport the same way |
| `vdu_batch(on)` / `vdu_flush()` | on: the VDU bytes go into a 2 KB buffer (`rt_vb_buf`), sent as `VDU 23,0,&A0,&7E00;0,n;data` and run with `VDU 23,0,&A0,&7E00;1` (then cleared) at `vsync()`, `layer2_flip()`, `vdu_flush()` or when full; picture and sample uploads go at once. A command run from a buffer costs the VDP about 2.5 times less than one that comes over the line |
| `vdp_sync(on)` | off: `vsync()` sends no `VDU 23,0,&82` and does not wait for the answer (the VDP catching up). With `vdu_batch` and one screen, a frame's batch is run by the VDP at its VSYNC (buffer &7E01 registered with `VDU 23,0,&A0,&7E01;&50,0;`) |
| `plot(x, y, c)` / `point(x, y)` → byte | `PLOT 69` / `VDU 23,0,&84` (answered through the system variables) |
| `hline`, `vline`, `line`, `rect`, `fill_rect`, `circle`, `fill_circle`, `ellipse`, `fill_ellipse`, `triangle`, `fill_triangle` | PLOT commands, clipped by the VDP; the colour (`GCOL 0,c`) is sent only when it differs from the last one (forgotten at a mode change) |
| `rgb(r, g, b)` → byte | r, g 0–7, b 0–3 → RRRGGGBB |
| `layer2_visible(on)` | nothing (the screen is always shown) |

`plot`, `point`, `hline`, `layer2_clear` are assembly built-ins; the rest
is written in LZ80N (`compiler/src/prelude.rs`) and compiled in when used.
The module switches to `L2_256` at startup.

## Palettes (standard module)

| Call | |
|------|---|
| `palette(layer, index, colour)` | 8-bit RRRGGGBB colour (`VDU 19, index, 255, r, g, b`) |
| `palette9(layer, index, colour)` | 9-bit RRRGGGBBB colour |
| `rgb9(r, g, b)` → word | r, g, b 0–7 → RRRGGGBBB |
| `palette_select(layer, second)` | nothing (one palette) |

`layer` is not used (`PAL_LAYER2`; the other `PAL_` names exist).

## Memory

| Call | |
|------|---|
| `memory[addr]` | byte read / write at a 16-bit address of the data segment |
| `dma_copy(src, dst, len)` | memory → memory copy (`LDIR` in the data segment) |
| `dma_fill(dst, len, value)` | fill memory |
| `addr(x)` → word | address of a variable, array, element or field |

`len = 0` does nothing.

## Target machine

LZ80N targets the **Agon Light / Console8 with MOS 3**. Code runs in ADL
mode (24-bit addresses, calls and stack). Variables, strings, the runtime's
data and the stack are in one 64 KB **data segment** (`MB = $04`):
the assembler gives every instruction that reads or writes memory with a
16-bit address the `.SIS` suffix, so data is reached with 16-bit
addresses; `.LIL` forms reach the rest of the memory. MOS is called with
`rst.lis $08` (API) and `rst.lis $10` (VDU); API calls with pointers set
`MB = 0` and pass 24-bit addresses (`rt_mos`, `rt_hl24`).

## Text

* VDU text of the VDP in the current screen mode (MOS's mode for programs
  without graphics; 30 rows in the graphics modes, where `at` clamps the
  row to 29). `VDU 23,1,0` switches the cursor off at startup.
* `ink(c)`: colours 0–15 in the order BLACK BLUE RED MAGENTA GREEN CYAN
  YELLOW WHITE (and BRIGHT_), mapped to the VDP's palette (`VDU 17`).
* Characters 32..126 are printed, others as `?`.
* In double-buffered modes the text is kept in an 80×30 shadow and drawn
  again into each new buffer (before `layer2_flip`, and in `vsync()` when
  no flip happened).

## Functions and ABI

```lua
function name(byte a, word b) -> word
    ...
end
```

* **Static frames**: every parameter and local has a fixed address.
  The caller stores arguments directly into the callee's parameter slots
  (via the stack when an argument itself contains a call).
* Return value: `A` (8-bit/bool), `HL` (16-bit) or `DE:HL` (32-bit).
* Recursion: `call_fn` leaves `;@rec_save caller|callee` /
  `;@rec_restore` markers around every call. After code generation
  (`expand_recursion`), a call where the callee can reach the caller in the
  call graph becomes: stack check (`SP - frame - 64 < __stack_bottom` ->
  `rt_stack_overflow`, which prints a message and returns to MOS), push the
  caller's whole frame, the call, then restore with the return value
  parked in `af'` / `exx`. Other calls drop the markers. A self-call with
  more than one argument evaluates its arguments onto the stack first
  (`gcd(b, a % b)`).
* Functions are not reentrant from interrupts: a function reachable both
  from the main program and from the `interrupt frame` handler is a
  compile-time error.
* All registers except `SP` are caller-clobbered. Calls and returns are
  24-bit (ADL); pushes and pops move 3 bytes.

## Inline assembly contract

* Lines between `asm` and `end` are copied verbatim into the output and
  assembled by the built-in eZ80 assembler (ADL mode, `.SIS` added to
  16-bit memory accesses; `.LIL` / `.SIS` / `.LIS` / `.SIL` suffixes as
  written).
* The compiler holds no values in registers across statements, so an `asm`
  block may clobber `AF BC DE HL IX IY` and the shadow registers.
  It must preserve `SP` and `MB`, must leave the stack balanced, and must
  not change the interrupt mode.
* Labels should be local labels (`.loop`) or unique names.

## Interrupts

```lua
interrupt frame             -- runs once per frame
    ticks += 1
end
```

* `interrupt frame` is put in front of MOS's VBLANK handler (GPIO vector
  `$32`, `mos_setintvector`); MOS's handler runs after it. The handler runs
  with every register saved and `MB = $04`; it is removed when the program
  ends or starts another one.
* Do not print, draw or play sound from the handler: the VDP command
  stream is shared with the main program.
* Global variables start as 0 and the handler may run before the main
  program's initialisers.

## Built-in functions

| Construct           | Code |
|---------------------|------|
| `vsync()`           | wait until MOS's clock (`sysvar_time`, +2 per VBLANK) changes; in graphics modes first a `VDU 23,0,&82` round trip so the VDP has drawn what was sent; after a `VDU 23,0,&C3` (which waits for a VSYNC on the VDP) the round trip is the wait; then the sprites' changes and the sound driver |
| `pause(n)`          | wait `n` frames |
| `random(n)` → word  | pseudo-random 0..n-1 (xorshift16); `random(0)` = full 16-bit value |
| `seed(w)`           | set the random seed (same seed → same sequence) |
| `any_key()` → bool  | any key held |
| `wait_key()`        | wait for all keys released, then a key press |
| `print(a, b, ...)`  | prints numbers, fixed values, bools and strings, space-separated, then newline |
| `write(a, b, ...)`  | like `print` but without separators and without newline |
| `at(row, col)`      | set the print position (`VDU 31`) |
| `ink(c)`            | text colour 0–15 |
| `cls()`             | clear the screen (`VDU 12`), cursor to 0,0 |
| `key(KEY_x)` → bool | a bit of MOS's keyboard map (`mos_getkbmap`) |
| `kempston([n])` → byte | n = 0 or none: joystick port 1 of the Console8 (GPIO ports C and D) or the cursor keys and SPACE; n = 1: joystick port 2; bits `JOY_RIGHT/LEFT/DOWN/UP/FIRE/FIRE2` (the second button sets both fire bits) |
| `frames()` → word   | `sysvar_time / 2` |
| `border(c)`, `cpu_speed(s)` | nothing |

Built-in constants: `KEY_A`..`KEY_Z`, `KEY_0`..`KEY_9`, `KEY_SPACE`,
`KEY_ENTER`, `KEY_CAPS` (Shift), `KEY_SYM` (Ctrl), `JOY_*`, and the colours
`BLACK BLUE RED MAGENTA GREEN CYAN YELLOW WHITE`, `BRIGHT_…`.

`print` evaluates each argument at its **own** type (no widening context):
`byte m = 20  print(m * 13)` prints `4`, like assigning to a `byte` would.

## Optimizer

A peephole pass (`compiler/src/peephole.rs`, disable with `-O0`) runs over
the generated code: redundant reloads after stores, jumps to a label
that directly follows, dead code after `jp`/`ret`, unused labels, `add a,1` → `inc a`.
A register cache (`reg_cache`) follows what A, HL and DE hold (a constant
or a labelled memory cell) and drops an `ld` that would not change the
register, or a store of the value already in the cell; only `ld`s are
dropped, so the flags never change. A store to memory forgets every
register's memory cell; calls, unknown instructions, inline `asm` and
labels forget everything, except a compiler label (`__L`) that is reached
only by forward `jp`/`jr` (and maybe by falling through): it keeps what all
the ways in agree on.
Finally `jp`/`jp z|nz|c|nc` are relaxed to `jr` when the target is
provably within range (size upper bounds; never across inline `asm`).
The last pass (`native16`) leaves the `.SIS` prefix off `inc`/`dec rr`, and off
`add hl,rr` where the carry is set again before anything can read it: the low
16 bits are the same (they appear as `db $23  ; inc hl (24-bit)` in the `.asm`).
Unreferenced functions are dropped. Inline `asm` blocks are never modified.

## Testing

`cargo test` compiles programs, assembles them with the built-in
assembler, runs the MOS executable in a built-in Agon emulator
(`compiler/src/agon_emu.rs`, test-only: the eZ80 in ADL mode, the MOS API
calls the programs use, the VDP's VDU stream with text, pixels, sprites,
bitmaps and audio commands, key events and the frame interrupt) and
compares the printed output, the screen and the VDP commands. It counts a
cycle per byte fetched or moved (not cycle exact); `ez80_bench` and
`ez80_bench_selfhost` (ignored) print cycle counts. It does not replace
testing on hardware.

## Runtime / memory layout

```
$040000   jp __init; the MOS header at $040040
          the core: startup code, runtime, runtime variables (the same
            bytes in every program: lib/rt_core.bin for the self-hosted
            compiler)
          rt_link: the core's links (start, hooks, RT_L2_DBL, the kept text)
          the optional runtime parts
          data: variables, arrays, strings
          __stack_bottom .. __stack_top (4 KB)      ASSERT __stack_top <= $050000
          __main: the main program, then the functions (24-bit code)
          pictures, far arrays with initialisers   (__program_end)
          far arrays without initialisers           ASSERT end <= $0AF000
$0AF000   file_run's loader
```

* Startup: save AF BC DE IX IY and MB on MOS's stack, keep MOS's SP,
  `MB = $04`, `SP = __stack_top`, find the system variables and the
  keyboard map, cursor off, ink 15, `cls`; then the main program (module
  initialisers first).
* After the main program ends: the frame interrupt and the keyboard
  callback are removed, the cursor is switched on, and the program returns
  to MOS (`HL = 0`).
* `file_run(name)`: copies a loader to `$0AF000`, leaves like the end of
  the program, then loads the file to `$040000` and jumps to it.

## 32-bit types

* `long` (signed 32) and `fixed16` (16.16) live in DE:HL (DE = high word).
  Binary operations: left operand pushed, right evaluated, `exx`, left
  popped: X = DE:HL, Y = DE':HL' (constant right operands are loaded
  straight into the shadow set). Runtime (`runtime::long()`, emitted when
  used): add/sub/and/or/xor/neg/cpl, `rt_cmp32` (Z equal, C less, signed),
  `rt_mul32` (four `MLT`s when both operands are below 65536, else the
  partial products in a stack frame), `rt_divu32`/`rt_divs32`/`rt_mods32`
  (restoring division, a 16-bit fast path for divisors below 65536, leading
  zero bytes of the dividend skipped; remainder in the shadow set),
  `rt_fmul32`, `rt_fdiv32`, shifts, min/max, decimal output. The work areas
  are on the stack, so the frame interrupt may use 32-bit code.
* Fixed point literals are lexed as raw 16.16; `fixed` rounds to 8.8.
  `FConst` holds raw 16.16. A literal's natural type is `fixed` if it fits
  8.8, else `fixed16`.

## Source files

* `include "path"` (top level only) is expanded on the token stream before
  parsing (`include.rs`). Paths are relative to the including file; each
  canonical path is included once (the main file counts). Tokens carry
  `Pos::file` (0 = main); diagnostics in other files get `Diag::file`.
  Asset paths resolve against the declaring file's directory
  (`Options::file_dirs`). The standard modules are chosen by the
  identifiers in the tokens of all files (`prelude::references`): comments,
  strings, longer names, and the fields and methods of the program's classes
  do not count. In `asm` blocks the labels of a module (`f_circle`,
  `g_sprite`) count, unless the program declares them itself. The compiler on
  the Agon searches the text of the main file, without comments and strings,
  for names that start with those of a module.



## Files (standard module)

The file module (pulled in by a name starting with `file_` or `FILE_`) calls
the MOS API (`rst.lis $08`) through `file_mos` (registers from the module's
variables, 24-bit pointers into the data segment).

* `file_open(name, mode) -> byte` (`FILE_READ`, `FILE_WRITE`, `FILE_APPEND`;
  `FILE_ERROR`), `file_close(h)`, `file_read(h, address, count) -> word`,
  `file_write(h, address, count) -> word`, `file_getc(h) -> word`
  (`FILE_EOF`), `file_seek(h, pos)`, `file_pos(h) -> long`,
  `file_size(h) -> long`, `file_exists(name) -> bool`,
  `file_delete(name) -> bool`, `file_status` (the last MOS error).
* `file_opendir(path) -> byte` (`ffs_dopen`) and
  `file_readdir(h, address) -> bool` (`ffs_dread` into a 280-byte buffer:
  attributes, the name and 0, time, date, size; false at the end).
* `file_exec(command) -> bool`: `mos_oscli`, a MOS command.
* `file_run(name) -> bool`: start another program in place of this one.

## The self-hosted compiler and the IDE

`selfhost/` holds the compiler written in LZ80N (lexer, assets, codegen,
assembler stages and the IDE); `lz80nc --export-selfhost DIR` builds them
with the runtime and module texts, the language help (`help/`:
a file for each topic, made from `docs/help/*.md` and the English manual, laid
out in ASCII) and `version.txt`. The stages chain with `file_run`;
`selfhost/README.md` describes them and the IDE.
