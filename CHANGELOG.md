# Changelog

## 1.0.1 — 2026-12-07

* The macOS packages unpack again: the Finder icon of `lz80nc` is at most
  256 pixels. The full icon made a tar header that the macOS `tar` and
  Archive Utility refused, so they stopped before the compiler and the
  examples. The release checks the archive with the macOS `tar` too.

## 1.0.0 — 2026-12-07

The first version of LZ80N for the Agon Light and the Agon Console8 (MOS 3).

**Compiler (`lz80nc`)**

* Compiles LZ80N into eZ80 code in ADL (24-bit) mode and writes a MOS
  executable (`.bin`, loaded at `$040000`). The code may be larger than
  64 KB; variables, strings and the stack share one 64 KB data segment.
* A built-in eZ80 assembler (`.SIS` / `.LIL` suffixes, `MLT`, `LEA`, 24-bit
  `dl` data); `-S` writes the assembly, `--sym` a symbol file, an `.asm`
  input is assembled as it is.
* A peephole optimizer; 32-bit multiplication and division with fast paths
  for 16-bit operands; `far` array elements reached with one 24-bit
  address computation.

**Language**

* `byte sbyte word sword bool fixed long fixed16 string`, constants,
  multi-dimensional arrays with initialisers, structs and classes with
  constructors and inheritance, struct values, recursion, `include`,
  `asset`, inline `asm`, `interrupt frame`, `far` arrays in the memory after
  the program (up to the top of the Agon's 512 KB).

**Library**

* Text: `print`, `write`, `at`, `ink`, `cls` (VDU text of the VDP).
* Keyboard (`key`, `any_key`, `wait_key`) through the MOS keyboard map, a
  joystick on port 1 of the Console8 and the cursor keys (`kempston`).
* Graphics through the VDP: 256 × 192, 320 × 240 or 640 × 240 in 64
  colours, points, lines, rectangles, circles, ellipses, triangles, double
  buffering, PNG pictures as VDP bitmaps, `draw_image_part` for tiles.
* Palettes (VDU 19), VDP sprites (128 sprites, mirrored, rotated and scaled
  variants made on first use), sound on 9 VDP audio channels (tones, noise,
  `beep`, tunes played in the background).
* Files on the SD card through the MOS API, `file_run` to start another
  program.

**Self-hosted compiler and IDE**

* The compiler written in LZ80N runs on the Agon: lexer, assets, code
  generator and assembler as MOS programs that start each other, the same
  output as `lz80nc`. `lz80nc --export-selfhost DIR` writes them with their
  runtime files and the manual.
* The LZ80N IDE on the Agon: 80 × 60 text, menus, tabs, undo, find and
  replace, syntax highlighting, the mouse, Build -> Compile / Compile & run.

**Tests**

* A built-in Agon emulator (eZ80, MOS and VDP) runs the compiled programs,
  the examples and the self-hosted compiler in `cargo test`.
