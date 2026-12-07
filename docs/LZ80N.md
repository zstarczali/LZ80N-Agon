# LZ80N for the Agon — design document

> The simplicity of Lua. The power of the eZ80.

## 1. Project overview

LZ80N is a statically typed, Lua-inspired programming language for the
Agon Light and the Agon Console8. Its compiler generates native eZ80
machine code in ADL (24-bit) mode, without a virtual machine or garbage
collector.

The goal is to combine the accessibility of BASIC and Lua with the
performance and hardware control of assembly, making game and application
development on the Agon easier without hiding the machine: the eZ80, MOS
and the VDP.

**Status:** version 1.0.0 is implemented: see [`spec.md`](spec.md) for
the decisions as built and the [manual](manual-en.md) for the language.
This document records the design goals and the direction.

## 2. Identity

- **Name:** LZ80N; this edition targets the Agon only.
- Source extension: `.lz80n`.
- Output: a MOS executable (`.bin`), loaded at `$040000` and started in ADL
  mode.
- Tagline: **The simplicity of Lua. The power of the eZ80.**

## 3. Design goals

- Lua-inspired syntax with explicit block endings (`end`), no mandatory
  semicolons or significant indentation.
- Static typing with type inference where safe (`var`).
- Native machine code; no Lua runtime, bytecode VM or garbage collector.
- Structs, classes, methods, constructors and inheritance with static
  binding: every call is a direct `CALL`.
- Fixed-size arrays, constants, `far` arrays for data outside the 64 KB
  data segment.
- Inline eZ80 assembly and direct access to MOS and the VDP.
- Predictable memory usage and run time.
- A beginner-friendly library for text, graphics, sprites, sound, input
  and files, compiled in only when used.

LZ80N is an independent language, not a compatible implementation of Lua.
Lua's dynamic tables, metatables and garbage collection are not part of
it.

## 4. The target: the Agon

- **eZ80** at 18.432 MHz, run in ADL mode: 24-bit addresses, calls and
  stack, so code is not limited to 64 KB. Data uses 16-bit addresses in
  one 64 KB segment selected by `MB`, which keeps variable access as short
  as on a Z80; `far` arrays use 24-bit addresses.
- **512 KB of RAM** from `$040000`; MOS lives in the flash below.
- **MOS 3**: the API (`rst $08`) for files, the keyboard map, the system
  variables and interrupt vectors; `rst $10` sends bytes to the VDP.
- **VDP** (an ESP32 running FabGL), reached over a serial link with VDU
  commands: text, graphics modes and PLOT commands, bitmaps and buffers,
  sprites, the palette, and audio channels.
- Input: the PS/2 keyboard and mouse through the VDP; a joystick port on
  the Console8 (GPIO).

Because every picture, sprite and sound command travels over the serial
link to the VDP, the library sends as little as it can: pictures are
uploaded once as bitmaps, sprite changes are shown together at `vsync()`,
the sound driver sends a channel's settings only when they change.

## 5. Compiler architecture

The host compiler is written in Rust:

```text
.lz80n source
    -> lexer, include expansion
    -> parser -> AST
    -> name resolution, type checking
    -> eZ80 code generation (static frames, ADL calls, .SIS data access)
    -> peephole optimiser
    -> built-in eZ80 assembler
    -> MOS .bin (+ .sym)
```

The same compiler is also written in LZ80N (`selfhost/`) and runs on the
Agon in stages, with an IDE.

### Optimisation goals

- Constant folding, dead code elimination (unused functions and modules
  are left out).
- Peephole optimisation, cheap calling conventions (static frames, the
  stack only for recursion).
- Multiplication and division by constants without loops; the eZ80's `MLT`
  for multiplication.
- Compact struct layout.
- Next steps: an intermediate representation and register allocation.

## 6. Standard library

| Module | Purpose |
|---|---|
| built-ins | text, keyboard, joystick, time, random numbers, math, strings |
| graphics | screen modes, drawing, pictures, double buffering |
| palette | the 64-colour palette |
| sprite | VDP sprites, collision tests |
| sound | 9 audio channels, notes, background tunes |
| file | files and folders on the SD card through MOS |

## 7. Development resources

| Resource | Use |
|---|---|
| Agon Light documentation (agon-light.com, the community wiki) | the machine, MOS and the VDP |
| MOS API documentation | system calls, system variables |
| VDP documentation (VDU commands) | text, graphics, bitmaps, sprites, audio |
| Zilog eZ80 CPU user manual | the instruction set, ADL mode |
| Fab Agon Emulator | running programs on a PC |

## 8. Testing and emulation

- The test suite runs compiled programs in a built-in Agon emulator
  (`compiler/src/agon_emu.rs`): the eZ80 in ADL mode, the MOS calls the
  programs use, and the VDP's VDU stream (text, pixels, sprites, bitmaps,
  audio commands), with key events and the frame interrupt.
- The self-hosted compiler runs in the same emulator: its output is
  compared with the Rust compiler's.
- Programs are also tried in the Fab Agon Emulator and on real hardware;
  the built-in emulator is not cycle exact and answers the VDP at once.

## 9. Roadmap

- A pre-assembled runtime for the compiler on the Agon (faster compiling
  there).
- More VDP features: more screen modes and colours, hardware-assisted
  scrolling, samples.
- An intermediate representation and register allocation.
- Larger programs for the compiler on the Agon (it cannot compile itself
  there yet).

## 10. Open design questions

- Which further VDP features belong in the library, and with which names?
- How should larger data (more than 64 KB of variables) be organised?
- What source-level debug information would help on the Agon?
