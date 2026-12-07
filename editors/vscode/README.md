# LZ80N for Visual Studio Code

Language support for LZ80N, the Lua-inspired compiled language for the
Agon Light and the Agon Console8 (eZ80, MOS).

## Features

* **Syntax highlighting** for `.lz80n` files: keywords, types, numbers
  (`$FF`, `0x1F`, `0b1010`, `1.25` fixed point), strings and `'c'` literals,
  `--` and `--[[ ]]` comments, built-in functions and constants, and
  **eZ80 assembly inside `asm … end` blocks** (mnemonics, registers, labels,
  `;` comments).
* **Errors as you save**: the file is compiled (assembly only, into a
  temporary folder) on open and save; compiler errors appear in the
  *Problems* panel and as squiggles.
* **Build** (`LZ80N: Build (.bin)`) and **Build and Run** (`F5` or the ▶
  button in the editor title): compiles to a MOS executable (`.bin`) next to
  the source and starts an Agon emulator with that folder as its SD card.
* **Show Generated Assembly**: compiles with `-S` and opens the `.asm`
  beside the source.
* **Right-click menus**: in an `.lz80n` editor *Build (.bin)*, *Build and
  Run in Emulator*, *Build without Optimisation (-O0)*, *Show Generated
  Assembly*, *Check File* and *Reveal .bin in File Explorer*; on an `.lz80n`
  file in the Explorer *Build*, *Build and Run*, *Show Generated Assembly*
  and *Reveal .bin*.
* **Outline / breadcrumbs / Go to Symbol**: functions, classes and structs
  with their fields and methods, constants, assets, interrupts, globals.
* **Hover** documentation for built-in functions, types and constants,
  and for your own functions (with the comment lines above them).
* **Completion**: keywords, built-ins, your declarations, locals and
  parameters, and members after `.` (`self.`, `ball.vel.`, `sprite[0].`).
* **Signature help** for built-in and user functions.
* **Go to Definition** for functions, types, constants, globals and fields.
* **Snippets**: `function`, `if`, `ifelse`, `for`, `while`, `mainloop`,
  `class`, `struct`, `irq`, `asm`, `assetimg`, `assetspr`, `layer2`,
  `sprites`.
* **Build task** with the `$lz80nc` problem matcher (`Ctrl+Shift+B` →
  *lz80n: build current file*).

## Setup

1. Build the compiler: `cd compiler && cargo build --release`.
   Inside the LZ80N repository the extension finds
   `compiler/target/release/lz80nc` automatically; elsewhere set
   `lz80n.compilerPath` or put `lz80nc` on `PATH`. The compiler has a
   built-in eZ80 assembler, so nothing else is needed.
2. For *Build and Run* set `lz80n.emulatorPath` to an Agon emulator, such as
   the Fab Agon Emulator (you are asked for it the first time). It is
   started in the folder of the `.bin` with `--sdcard <folder>`; at the MOS
   prompt type `load NAME.bin` and `run`.

## Settings

| Setting | Default | Meaning |
|---------|---------|---------|
| `lz80n.compilerPath` | *(auto)* | `lz80nc` executable |
| `lz80n.compilerArgs` | `[]` | extra build arguments, e.g. `-O0`, `--sym` |
| `lz80n.emulatorPath` | | emulator executable |
| `lz80n.emulatorArgs` | `["--sdcard", "${dir}"]` | `${file}` = the `.bin` path, `${dir}` = its folder, `${name}` = its file name |
| `lz80n.checkOnSave` | `true` | compile on save and show errors |
| `lz80n.checkOnOpen` | `true` | also check when a file is opened |
