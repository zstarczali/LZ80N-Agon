# Changelog

## 1.10.2 — 2026-12-30

The language and the compiler are those of 1.10.1.

**IDE 2.1.1.**

* It finishes names. Tab, or Ctrl + SPACE behind the first letters writes the rest, or
  opens a list below the line: the functions of the library with what they
  want, the names of the open files and of what they include, and behind a
  point the fields and methods of the variable. Also Edit -> Finish name. Where no name begins, Tab indents as before.
* The status line shows what the function around the cursor wants and marks the
  next argument, or names of the library that begin like the word.
* The menus, the box Help -> Keys and the messages name the keys of the Agon's
  keyboard: Ctrl, Shift, Tab and Esc instead of the Next's EXT, CAPS and BREAK.

## 1.10.1 — 2026-12-29

The language and the compiler are those of 1.10.0; the IDE is new.

**IDE 2.0.0.** The IDE has a version of its own from now on, independent of the
language's; the splash screen and Help -> About show both.

* Projects: File -> Save project (Ctrl+Shift+P) keeps the main program, the
  open files and their lines in `name.prj`; open it as any other file. With a
  project open the main program is what is compiled. Build -> Main program
  (Ctrl+Shift+M) chooses it, File -> Close project closes them all.
* Build -> Export (Ctrl+Shift+E): the finished program under its own name in the
  folder `export`, with the files of the folder `data` beside the source.
* Search -> In all files (Ctrl+Shift+F): a text in the main program, all it
  includes and the open files, as a list to choose from.
* Search -> File in line (Ctrl+Shift+O): opens the file that the line names. An
  included source opens in a tab, a picture or a sprite sheet is shown, a
  sound is played.
* Fixed: the mouse. The IDE did not ask the VDP for pixel coordinates: the right
  button's menu opened in the wrong place, and clicks went beside their target.
* Fixed: the screen turned light blue during a compile. The compiler's window has
  the IDE's colours now, and the program stays in sight behind it.
* Fixed: no black screen between the end of a compile and the IDE.

## 1.10.0 — 2026-12-28

The new things of LZ80N 2.1.0 for the Next, as far as the Agon can do them:

* `sprite[n].compose(cols, rows)` makes one big sprite of up to 8 x 8
  patterns: it moves, mirrors, rotates, scales and changes its picture as one.
  `sprite[n].attach(dx, dy, pattern)` adds a part at any place. On the Agon
  every part is a VDP sprite of its own: `sprite_picture` stays the cheaper
  way for a big sprite that is not mirrored, rotated or scaled. New example:
  `composite.lz80n`. Every program with sprites is about 2.3 KB bigger.
* `kempston(1)` reads joystick port 2 of the Console8; `kempston()` and
  `kempston(0)` read port 1, the cursor keys and SPACE.
* `JOY_FIRE2` (32): the second button. It sets `JOY_FIRE` too, as before.
* Fixed: a comment, a string, a longer name (`rnge_circle_count`) or a field
  called `volume` no longer adds a library module (the word "sprite" in a
  comment cost 11 KB, "copper" was a compile error). The fix of `lz80nc` is by
  Ian Oliver; the compiler on the Agon has it too.

## 1.9.1 — 2026-12-22

Speed, measured in the test emulator and in the Fab emulator with the real MOS
(not yet on the hardware):

* The compiler on the Agon compiles about a quarter faster (`strings.lz80n`:
  29.4 -> 22.2 million cycles): the assembler writes `ds`, `INCBIN` and `db`
  bytes in blocks, the code generator reads the tokens, clears its tables and
  looks names up in assembly.
* `vdu_batch(true)`: a `plot`, line or rectangle corner goes into the batch in
  one go, about 250 cycles instead of 600. The program's own work a frame:
  `shooter` 57000 -> 41000 cycles, `christmas` 85000 -> 75000.
* A `long` divided by a number below 256 (and printing a `long`) is faster.
* `lz80nc`: 16-bit increments, and additions whose carry nobody reads, are a
  byte and a cycle shorter (loops, arrays and structs 2-7% faster).

## 1.9.0 — 2026-12-20

* Fixed: in the IDE the right button over the manual, the file list or the
  build output opened the edit menu, whose commands (and those of the menu
  bar over the manual) then changed the text behind it.
* A detailed language help in the IDE (Help -> Language manual, F1): 23
  pages of reference with the description, the parameters and a small program
  for every function, keyword and constant, explained error messages and
  recipes, then the manual. Links between the words, a way back, an index
  from A to Z, and a search through all topics. It is in files of one topic
  each (`lib/help/`, in place of `lib/help.txt`), so only the topic on the
  screen takes memory. A bar with Back, Contents, Index and Find for the
  mouse; the right button goes back. Its source is `docs/help/*.md`; the tests compile
  every program in it, and run those that say what they print.

## 1.8.1 — 2026-12-16

* New example `editor.lz80n`: a little text editor with 80 columns,
  in 640 × 240 or with a 4 × 8 font in 320 × 240.
* New tool `tools/ac`: AC, the Agon Commander, a file manager with two
  panels: copy, cut and paste, move, rename, delete (whole folders too),
  new folders, find by name and by text, a viewer (text and hexadecimal),
  an editor, MOS commands; it starts programs, and LZ80N programs come
  back to it. It is in the release archives as `bin/ac.bin`: in the SD
  card's `bin` folder MOS starts it as `ac`.
* The IDE and the compiler's log window on the Agon use 640 × 240 (80 × 30
  characters, twice as high as before); Ctrl+5 (Edit -> 58 lines) changes to
  640 × 480 (80 × 60) and back, and `ide.cfg` keeps the choice.
  Compile & run still starts the program in mode 0.
* Fixed (both compilers): when two arguments of a call were string results
  of the same function, `f(g(a), g(b))`, both were the second one; so was
  a string result changed under a function that called `g` itself.

## 1.8.0 — 2026-12-16

* Big sprites: `sprite_picture(p, img)` makes a whole picture (up to
  255 × 255) a sprite pattern. One sprite instead of a block of 16 × 16
  ones: a sleigh of 8 × 3 small sprites made the picture shake on the
  hardware, one big sprite does not.
* Compressed pictures: `lz80nc` packs the pixels of every `image(...)` with
  the VDP's own compression when that makes them smaller, and the VDP
  unpacks them on their first use. Nothing changes in the source;
  one game went from 407 to 200 KB. (The compiler on the Agon
  stores the pictures as they are.)
* Sound: `sound_wave(ch, w)` sets the waveform of a channel's tones
  (square, triangle, sawtooth, sine), and `~n` in a tune makes its notes
  fade like a bell's.
* The runtime keeps the screen mode MOS was in (`rt_mos_mode`), so a
  double-buffered program can go back to it at its end.
* `tools/agon_send.py`: waits a little after every block (`--pause`), takes
  `recv`'s quick repeated requests, and says what to do when console mode
  on the Agon spoils a transfer ("Max errors").
* Fixed: `sample_playing()` turned false a sixth of the sample too early.
* The manuals were checked against the compiler from start to end and
  corrected; they cover all of this, with more on steady pictures at 60 FPS.

## 1.7.0 — 2026-12-15

* Tracker music on the Agon: `asset m = "file.pt3"` (ProTracker 3 /
  Vortex Tracker II), `music_play`, `music_once`, `music_stop`,
  `music_playing`. `lz80nc` plays the module through when compiling and
  stores the sound registers of every step after the code; `vsync()` sends
  the changes to the VDP, five steps in six frames, on a group of three
  channels (0-2 by default). No AY envelope: such voices sound steadily.
  New example: `examples/music.lz80n`. (The compiler on the Agon does not
  take `.pt3` yet.)

## 1.6.1 — 2026-12-15

* The compiler on the Agon compiles `christmas.lz80n`, `shooter.lz80n` and
  `shooter1.lz80n` again ("program too large: more than 12000 bytes of
  names and texts"): the modules' `asm` text goes to the Agon without its
  comments and indentation (the sound module 9466 -> 5862 bytes), and the
  room is 14000 bytes. The largest examples need about 9000.
* The IDE names the compiled program after its source, next to it:
  `examples/christmas.lz80n` -> `examples/christmas.bin` (`out.bin` only
  without the IDE).
* Faster code from the compiler on the Agon: a constant operand of `*`,
  `<<`, `>>`, `+`, `-`, `&`, `|`, `^`, and of unsigned `/` and `%` by a
  power of two, needs no call, loop or push / pop, as with `lz80nc`; an
  array element's address scales by shifts and adds. `christmas.lz80n`:
  117000 -> 96000 eZ80 cycles a frame.
* A faster batched `rt_vdu` (a pointer into the batch): `christmas.lz80n`
  94000 -> 84000 eZ80 cycles a frame with `lz80nc`.

## 1.6.0 — 2026-12-15

Faster graphics on the Agon, measured on the hardware: a VDP command that
comes over the serial line costs the VDP about 50–90 µs whatever it does
(it does keyboard and cursor work between two commands), one run from a
VDP buffer about 2.5 times less; so the number of commands counts.

* `vdu_batch(on)` / `vdu_flush()`: a frame's VDP commands collected and sent
  as one VDP buffer, run by the VDP at `layer2_flip()` (with the swap),
  `vsync()`, `vdu_flush()` or when 2 KB are full. Picture and sample uploads
  are not batched.
* `vdp_sync(on)`: with `false`, `vsync()` does not wait for the VDP to catch
  up, so the eZ80 makes the next picture while the VDP draws. With one
  screen and `vdu_batch`, the VDP runs each frame's batch at its VSYNC
  (a buffer callback), so no picture shows half a frame; with
  `layer2_flip` no callback (it ran a swap twice: a faint second picture).
* `band_scroll(y, h, dx)`: only rows `y` … `y + h - 1` move (VDU 23,7 in a
  graphics viewport set with two moves and `VDU 23,0,&9D`).
* A band's (and `draw_image_part`'s) graphics viewport stays until a drawing
  needs the whole screen: fewer commands.
* Double-buffered text is redrawn only in its rows that have text; in
  `L2_256` the rows outside the picture go into each buffer once after a
  change. `layer2_clear` clears the border only with software sprites.
* `christmas.lz80n`: five bands that do not overlap, moved by the VDP,
  only the strip that comes in drawn; double-buffered and batched: 58–60
  FPS on the Agon (was 15–19), no band shown half moved.
* `shooter.lz80n`: batched, and the swap asked before `vsync()` (after a
  VSYNC it waited a whole frame on the VDP): 57–60 FPS (was 30).
* `fps.lz80n`: twelve set-ups, two of them batched; B switches by hand.
* Tools: `tools/recv.lz80n` and `tools/agon_send.py` (files to the Agon over the
  USB cable, YMODEM), `tools/agon_bridge.py` (the Agon's console over the
  USB cable; it opens the port again when the adapter goes away for a
  moment), `tools/sendhex.lz80n` (a file from the SD card to the computer
  as hex lines).
* The test VDP knows VDP buffers, VSYNC callbacks and `VDU 23,0,&9D`.

## 1.5.0 — 2026-12-14

* Hardware sprites, on by default: the VDP puts them on every line of the
  picture as it sends it out (`VDU 23,0,&F8,2;1;`, then `VDU 23,27,19`
  for every sprite as it is defined). They never touch the picture, so
  they cost the VDP no drawing: on the hardware `shooter1.lz80n` moves its
  77 sprites at 59–60 pictures a second instead of about 40. They need VDP
  2.13.1 or newer; an older VDP keeps software sprites. In a
  double-buffered mode they stay active (no switching on and off around
  the swap).
* `sprites_hardware(on)`: hardware (the default) or software sprites, for
  the sprites defined so far and the ones defined later.
* A picture with no transparent pixel goes to the VDP in its native format
  (`VDU 23,27,&21,w;h;3`), which the VDP copies without the alpha test and
  the call per pixel (about 2–3 times faster). In the 64-colour modes an
  opaque RGBA2222 byte is the native byte as it is.
* `christmas.lz80n`: the layers are separate pictures cut from
  `winter.png` (`assets/winter_*.png`): the opaque parts (the ground, the
  lower parts of the mountains and the hills) native, the rows a nearer
  layer covers left out, no graphics viewport per strip; the sleigh is 12
  hardware sprites; the snowflakes are drawn a size (a colour) at a time.
* `fps.lz80n` measures ten set-ups: the sprite rows with hardware (h) and
  software (s) sprites; H switches by hand.
* `shooter1.lz80n` numbers its stars first again (hardware sprites: the
  ships over them); the shooters' FPS meter counts on the game over screen
  too.
* The test VDP knows `VDU 23,0,&F8` and `VDU 23,27,19` / `20`.

## 1.4.2 — 2026-12-13

* `fps.lz80n` measures eight set-ups by itself at the start (0–128
  boxes, 16 or 32 VDP sprites, `vsync()` on / off; 2 seconds each) and
  shows a table: pictures a second, frames a picture, and how many frames
  a picture spends drawing, in `vsync()` and in `layer2_flip()`. Sprites
  can be added by hand too (K / L), T measures again.
* `fps.lz80n` with 0 boxes no longer runs its drawing loop 65536 times.
* Fewer VDP commands, so more fits into a frame on the hardware (the VDP
  takes about 70–80 drawing commands a frame): a sprite's `update()` sends
  only what changed (the selection, the frame, the position, show / hide),
  and the graphics colour (`GCOL`) is sent only when it changes. The
  shooter sends about half as many commands a frame as before.
* `shooter.lz80n` draws its stars a colour at a time.
* Sprites in a double-buffered mode: while sprites are active the VDP
  draws every visible one again after each drawing command (a `plot`, a
  box, a character of text), so 16 sprites halved the frame rate on the
  hardware. The sprites are now all active only for the buffer swap:
  switched on just before it (drawn once, over the graphics and the text);
  right after it only sprite 0 stays active. (Switching them all off with
  `VDU 23,27,7,0` every frame crashed the VDP within a few seconds: that
  removes the sprite list while the VDP's scanline interrupt may be
  walking it.) `shooter.lz80n` gives sprite 0 to the player's explosion,
  hidden most of the time.
* Games with animated sprites got slower and slower on the hardware the
  longer they ran. A sprite's new bitmap was sent by clearing its frames
  and adding the bitmap (`VDU 23,27,5` and `23,27,&26`); the VDP keeps a
  list of the sprites using each bitmap that only grows, and clearing a
  sprite's frames walks all of it. Every sprite now keeps the bitmaps it
  had as VDP frames (up to 16) and an old one is shown again with
  `VDU 23,27,10,k`: the shooter sends a few dozen of them in a game
  instead of ~80 a second.
* `shooter.lz80n`, `shooter1.lz80n` and `christmas.lz80n` show the
  pictures a second (FPS) on the top line. `fps.lz80n` uses sprites from
  number 1 (sprite 0 stays active between flips).
* A new example, `shooter1.lz80n`: the shooter with one screen buffer.
  The stars are VDP sprites too (`assets/stars.png`), so the program only
  moves sprites and the VDP draws them; sprites need no double buffering.
  The enemies have the lowest sprite numbers and the stars the highest:
  at the start of each frame the VDP puts back and draws again every
  sprite, which takes longer than the blank time, and the low numbers are
  off the screen the shortest (the enemies near the top flickered).

## 1.4.1 — 2026-12-13

* `vsync()` followed by `layer2_flip()` (or the other way round) shows a
  new picture every frame on the hardware again, not every second one: the
  VDP's buffer swap waits for a VSYNC itself, so `vsync()` does not wait
  for one more after a swap. `shooter` and `christmas` ran at half speed
  or less on a real Agon.
* The emulator's buffer swap waits for the next frame, as the VDP's does.
* A new example, `fps.lz80n`: an FPS meter for the real Agon, with 0–240
  bouncing boxes as the load and `vsync()` before `layer2_flip()` on / off.

## 1.4.0 — 2026-12-12

* The IDE on the Agon: after Compile & run the IDE comes back when the
  program ends ("Press a key to return to the IDE"), not MOS.
* The IDE keeps the lines in 64-byte chunks, as many as a line needs, in
  place of 256 bytes each: the open files hold about 2500 lines of usual
  length together, not 640, and a file up to 2000 lines.
* A file the IDE could load only in part (too many lines) is neither saved
  nor compiled: saving it would have cut the file on the disk.

## 1.3.0 — 2026-12-10

* The IDE on the Agon: File -> Exit (Ctrl+Shift+Q) goes back to MOS; files with
  changes are asked about first.
* Compile & run turns the IDE's mouse arrow off before the program starts.
* The IDE's splash screen shows the Agon's figure.
* A new example, `christmas.lz80n`: Santa's sleigh over a snowy landscape,
  parallax scrolling in five layers, snow and music.
* Pictures and samples whose data starts above `$050000` (in programs larger
  than 64 KB) are sent to the VDP correctly; they came out as noise.

## 1.2.0 — 2026-12-08

* A whole element of a `far` array of structs can be copied:
  `Enemy e = enemies[i]`, `enemies[i] = e`, `enemies[i] = {1, 2}`,
  `enemies[j] = enemies[i]` (a 24-bit block copy).
* Three samples at once: `sample_play(s, voice)`, `sample_loop(s, voice)`,
  `sample_stop(voice)`, `sample_playing(voice)`, voices 0–2 on audio
  channels 9–11. Without a voice, play and loop use voice 0, and stop and
  playing mean all three.
* `scroll.lz80n` plays the engine and the explosions on their own voices.
* `far` arrays of strings, and of structs with string fields:
  `far string lines[1000]`, with initialisers too.
* A new example, `fireworks.lz80n`: 3000 sparks in a `far` array of structs.
* The optimiser keeps track of what A, HL and DE hold and leaves out loads
  of values that are still there (also where the two ways of an `if` meet)
  and stores of values that are already in place: programs are 0.5–2%
  smaller and a little faster; the compiler on the Agon is 6 KB smaller.

## 1.1.0 — 2026-12-08

* `far` arrays of `long` and `fixed16` (with initialisers too).
* `for` loops count in `long` when a bound is a `long`:
  `for i = 0, 1000000, 1000 do`. They never run over, like the others.
* The compiler on the Agon compiles about twice as fast: the core of the
  runtime comes assembled (`lib/rt_core.bin`), so the assembler no longer
  assembles its ~1950 lines with every program (a small program: 0.9 s
  instead of 2.2 s in the assembler).
* Samples: `asset s = "file.wav"` (8/16-bit PCM, mono or stereo, up to
  65535 Hz), `sample_play`, `sample_loop`, `sample_stop`, `sample_playing`.
  They play on audio channel 9, beside the sound module's channels.
* A new screen mode, `L2_200`: 320 × 200 in 64 colours (25 text rows).
* `layer2_scroll(dx, dy)`: the VDP moves the picture; the strip that comes
  in gets the colour of the last `layer2_clear`.
* A new example, `scroll.lz80n`: a scrolling landscape with samples.
* `far` arrays of structs: `far Enemy e[2000]`, used a field at a time
  (`e[i].x += 2`, `e[i].path[k]`), with initialisers and field defaults.
  The self-hosted compiler had them half way: their fields now get 24-bit
  addresses, array fields too.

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
