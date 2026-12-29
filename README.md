<p align="center">
  <img src="assets/lz80n-agon-logo.png" alt="LZ80N for the Agon logo" width="500">
</p>

<h1 align="center">LZ80N for the Agon</h1>

<p align="center"><em>The simplicity of Lua. The power of the eZ80.</em></p>

<p align="center">
  <img alt="version: 1.10.1" src="https://img.shields.io/badge/version-1.10.1-brightgreen">
  <a href="LICENSE"><img alt="license: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center">
  <a href="compiler/"><img alt="compiler: Rust" src="https://img.shields.io/badge/compiler-Rust-b7410e?logo=rust&logoColor=white"></a>
  <a href="docs/manual-en.md#22-how-a-program-runs"><img alt="target: eZ80 / Agon Light" src="https://img.shields.io/badge/target-eZ80%20%2F%20Agon%20Light-6f42c1"></a>
  <a href="docs/spec.md#toolchain"><img alt="output: MOS .bin" src="https://img.shields.io/badge/output-MOS%20.bin-6f42c1"></a>
  <a href="docs/spec.md#toolchain"><img alt="assembler: built-in eZ80" src="https://img.shields.io/badge/assembler-built--in%20eZ80-555"></a>
  <a href="selfhost/README.md"><img alt="runs on: the Agon too" src="https://img.shields.io/badge/runs%20on-the%20Agon%20too-6f42c1"></a>
</p>

<p align="center">
  <a href="docs/manual-en.md"><img alt="manual: English" src="https://img.shields.io/badge/manual-English-0a7bbb"></a>
  <a href="docs/manual-hu.md"><img alt="kézikönyv: Magyar" src="https://img.shields.io/badge/k%C3%A9zik%C3%B6nyv-Magyar-0a7bbb"></a>
  <a href="docs/spec.md"><img alt="spec: 1.0" src="https://img.shields.io/badge/spec-1.0-0a7bbb"></a>
  <a href="examples/"><img alt="examples: 30 programs" src="https://img.shields.io/badge/examples-30%20programs-2ea44f"></a>
</p>

A statically typed, Lua-inspired language that compiles to native eZ80
machine code for the **Agon Light** and the **Agon Console8** (MOS 3). No
VM, no garbage collector: the compiler writes a MOS executable (`.bin`)
that runs in the eZ80's 24-bit ADL mode, so programs can be larger than
64 KB.

Status: **1.10.1** — a complete command-line compiler, and the same compiler
with an IDE on the Agon itself ([selfhost](selfhost/README.md)): typed
variables, multi-dimensional arrays with initialisers, strings, `fixed`
point and 32-bit math, structs and classes with inheritance, graphics
through the VDP (lines, circles, ellipses, triangles, PNG pictures,
double buffering, hardware scrolling), palettes, VDP sprites (hardware sprites, of any size), sound on 9 VDP
audio channels with background music and ProTracker 3 (`.pt3`) music, three `.wav` sample voices beside
them, a frame interrupt, `far` arrays (of structs and strings too) in the
Agon's 512 KB, files on the SD card, inline eZ80 `asm`, an optimizer, a
built-in eZ80 assembler, and a test suite that runs the compiled programs in
a built-in Agon emulator (eZ80, MOS and VDP). See the
[changelog](CHANGELOG.md).

## The IDE on the Agon

Write, compile and run LZ80N programs on the Agon itself, without a PC: a
full-screen editor with menus, tabs, the mouse, undo, find and replace,
syntax highlighting and the manual built in. See
[selfhost](selfhost/README.md).

| | |
|:---:|:---:|
| ![The editor with a program open in tabs](docs/screenshots/02-ide-editor.png) | ![The build output under the editor](docs/screenshots/06-ide-build-output.png) |
| The editor | Build output |
| ![The manual open in the IDE](docs/screenshots/07-ide-manual.png) | ![The scrolling landscape of scroll.lz80n](docs/screenshots/09-scroll.png) |
| The built-in manual | The `scroll.lz80n` example |

## Layout

```
compiler/        Rust compiler (lz80nc): lexer → parser → AST → checks + eZ80 codegen → assembler
docs/spec.md     what 1.0 implements and the decisions behind it
examples/        sample .lz80n programs
tools/ac/        AC, the Agon Commander: a two-panel file manager in LZ80N
benchmarks/      typical tasks timed on the Agon
editors/vscode   VS Code extension: highlighting, errors on save, build + run in an emulator
assets/          logos and icons
selfhost/        the compiler written in LZ80N and the LZ80N IDE, for the Agon itself
```

## Documentation

* [Programmer's manual (English)](docs/manual-en.md)
* [Programozói kézikönyv (magyar)](docs/manual-hu.md)
* [Specification](docs/spec.md)
* [Changelog](CHANGELOG.md)
* [VS Code extension](editors/vscode/README.md)

## Build and run

```sh
cd compiler
cargo build --release
cargo test --release
./target/release/lz80nc ../examples/hello.lz80n      # -> hello.asm + hello.bin
```

Copy `hello.bin` to the Agon's SD card, then at the MOS prompt:

```
load hello.bin
run
```

or run it in an Agon emulator (for example the Fab Agon Emulator, with the
folder of the `.bin` as its SD card).

Examples:

| File | Shows |
|------|-------|
| `hello.lz80n` | numbers, functions, `for`, colours |
| `move.lz80n` | keyboard and joystick input, `at` |
| `classes.lz80n` | structs, classes, methods, arrays of objects, by-reference params |
| `text.lz80n` | text output: `print`, `write`, `at`, 16 inks |
| `editor.lz80n` | a little text editor: 80 columns in 640 × 240 (8 × 8 letters of narrow pixels) or in 320 × 240 (a 4 × 8 font of its own), key events, files |
| `layer2.lz80n` | graphics: gradient, lines, rectangles, `point()`, text and sprites over it |
| `math.lz80n` | `fixed` point, `sin`/`cos`/`atan2`/`sqrt`, gravity, double buffering |
| `palette.lz80n` | palette cycling animation |
| `tables.lz80n` | array initializers: menu, bar chart and colour tables, `/=` `%=` |
| `life.lz80n` | Game of Life on 2-D arrays |
| `shapes.lz80n` | circles, ellipses, clipping, double buffering |
| `hires.lz80n` | the 320 × 240 and 640 × 240 screens, palette changes |
| `scroll.lz80n` | the 320 × 200 screen, `layer2_scroll`, `.wav` samples on two voices |
| `fireworks.lz80n` | 3000 sparks in a `far` array of structs |
| `christmas.lz80n` | a Christmas demo: parallax scrolling in five layers, a sleigh of hardware sprites, snow, "Jingle Bells" |
| `fps.lz80n` | an FPS meter for the real Agon: measures twelve set-ups (boxes, hardware or software sprites, `vsync()` on / off) and shows where the time goes |
| `inherit.lz80n` | struct values, constructors, `class B extends A` |
| `bignum.lz80n` | `long` and `fixed16`: scores, factorials, a cannonball arc |
| `images.lz80n` | PNG pictures with transparency |
| `tiles.lz80n` | a map drawn from the tiles of one picture (`draw_image_part`) |
| `banks.lz80n` | `far` arrays: a 16 KB cave map outside the data segment |
| `recursion.lz80n` | recursion: a fractal tree, the Towers of Hanoi |
| `modules.lz80n` | a program in several files with `include` |
| `shooter.lz80n` | a little space shooter with sprites cut from a picture |
| `shooter1.lz80n` | the same shooter with one screen buffer: the stars are hardware sprites too (77 in all), the program draws nothing |
| `strings.lz80n` | string values, `..`, `sub`/`find`/`upper`/`str`, user string functions, a ticker |
| `music.lz80n` | ProTracker 3 music: `music_play`, `music_once`, `music_stop` |
| `sound.lz80n` | 9 channels: background music (`play_loop`), `beep` piano, laser and noise effects |
| `composite.lz80n` | a big sprite of 3 x 2 patterns moving, mirrored and scaled as one, an attached part |
| `sprites.lz80n` | VDP sprites, PNG `asset` conversion, a class driving sprites |

## Example

```lua
function square(byte x) -> word
    return x * x            -- byte * byte -> word, one eZ80 MLT
end

for i = 1, 10 do
    print(i, square(i))
end
```

See `docs/LZ80N.md` (design document) for the design and the roadmap.

## Benchmarks

`benchmarks/benchmark.lz80n` times seven typical tasks on the Agon; see
`benchmarks/README.md`.

## License

LZ80N is released under the [MIT License](LICENSE).
