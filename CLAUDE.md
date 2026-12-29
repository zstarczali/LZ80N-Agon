# LZ80N for the Agon

## Version bump checklist

On every new version update all of these, in one go:

(The IDE has a version of its own: `IDE_VERSION` in `selfhost/ide.lz80n`. Raise it when the IDE changes
and name it in `CHANGELOG.md`; it does not follow the language's version.)

1. `compiler/Cargo.toml` and `compiler/Cargo.lock` (`lz80nc --version`). The Windows `.exe`
   version information (Properties -> Details) is built from `Cargo.toml` by `compiler/build.rs`;
   only the copyright year (`year`) and `COMPANY` are written there by hand
2. `CHANGELOG.md` — a new `## x.y.z — YYYY-MM-DD` section
3. `README.md` — the version badge and the `Status:` line
4. `docs/manual-en.md` and `docs/manual-hu.md` — the version line, plus the new features
5. `docs/spec.md` — new language elements and library functions
6. `docs/manual-en.pdf` and `docs/manual-hu.pdf` — regenerate them whenever a manual `.md`
   changes, with headless Chrome (or Edge) and `docs/pdf.css`; pandoc and WeasyPrint are not
   needed here (only `.github/workflows/release.yml` uses them). From the repository root, TMP
   being a temporary folder:
   `npm i --no-save --prefix TMP marked@15.0.7 marked-gfm-heading-id@4.1.1 dejavu-fonts-ttf@2.37.3`
   then `node scripts/manual-pdf.mjs TMP`; check the page count and look at a few pages
7. VS Code extension (`editors/vscode`), when the language or library changed:
   `package.json` version, `CHANGELOG.md`, `builtins.js` (hover/completion), the function regex in
   `syntaxes/lz80n.tmLanguage.json`, `SPRITE_MEMBERS` etc. in `extension.js`.
   Check with `node --check builtins.js extension.js`, then build the package with
   `npx @vscode/vsce package` (the `.vsix` is gitignored)

Releasing: the `v*` tag must match `Cargo.toml`; it starts `release.yml`. `publish.yml`
(workflow_dispatch, needs the `FTP_PASSWORD` secret) uploads the archives to the site by FTP
(`downloads/LZ80N-Agon/`; served by `download.php?file=lz80n-agon-…`). Push, merge and tagging
only when asked.

## Agon lessons (keep this up to date)

Learned on real hardware and in the emulators. Add to it whenever something new is learned; mark
what is not yet confirmed on the hardware.

### VDP and frame timing
- The VDP's cost is per command, not per byte: count VDU commands per frame (the ignored test
  `vdu_commands_per_frame`). christmas.lz80n: about 130 a frame, 58–60 FPS on the hardware.
- Double buffering: draw, `layer2_flip()`, then `vsync()`. The flip holds the VDP until the
  vertical sync. Batch the output (`vdu_batch(true)`).
- **Keep sprite 0 hidden.** Between two flips the runtime keeps only sprite 0 active, and the
  VDP draws it after every drawing command (`fps.lz80n` notes this). xmasgame had a corner of the
  sleigh as sprite 0: the sleigh looked doubled, and the picture under it shook vertically with
  lines. Number the sprites from 1. (On the hardware it did not stop the
  shaking there: that was the number of sprites on a line, see "Steady pictures".)
- How hardware sprites are drawn (vdp-gl source in the Fab emulator,
  `userspace-vdp-gl/src/dispdrivers/vgapalettedcontroller.cpp`, `drawSpriteScanLine`): for every
  output line, while the picture goes out, the VGA interrupt walks **all** active sprites
  (`VDU 23,27,7,n`) and copies the pixels of those on that line into the line's DMA buffer. The
  cost per line grows with the active sprites plus the sprites on that line. If a line is not
  ready in time, an older line buffer goes out: a copy of what is above shows lower down, and the
  picture under it shakes with lines. Confirmed on the hardware.
- The shooter runs 77 sprites at 60 FPS, so the number alone is not the limit; the active count
  and the sprites on one line matter. A big picture as 16×16 sprites (the sleigh: 8 × 3) costs
  the line loop 8 sprites where one wide sprite would cost one.
- Send the sprite moves before `layer2_flip()`, as christmas does. Sent after it, the VDP is busy
  with them just as the first lines of the picture go out: xmasgame's top row flickered on the
  hardware (moved back 2026-12-16: confirmed). When the VDP is late with the first lines it
  shows the last ones there again (christmas keeps its last 8 rows black for that). vdp-gl sends
  the 64-colour picture from 4 line buffers, two lines an interrupt (`vga64controller.cpp`,
  `VGA64_LinesCount`), so the first 2 to 4 rows are at risk: keep the top 4 rows and the last 4
  the same colour, and no text at y 0 (xmasgame's score line moved from y 0 to 4: confirmed).
- Move by a fixed step every frame, as christmas does. Scaling the step by the measured frame
  time (1 or 2 frames) makes the motion uneven on the hardware.
- Kept text in double-buffered modes is drawn again before every flip, without the spaces: the
  cells around and between the words flicker over a scrolling picture. Put a score line on the
  screen as a font picture (`draw_image_part`, redrawn only when it changes), and write a message
  into both screens.
- `draw_image_part` uploads a picture the first time it is used, even off the screen: draw every
  picture at y = 240 behind a loading screen to upload them all at the start.
- At most 64 sprite patterns in all; a sprite is 16×16, or a whole picture (`sprite_picture`).

- **In a double-buffered, batched program never call `vsync()` without `layer2_flip()` before it.**
  With `vdp_sync(false)` the runtime then registers buffer `&7E01` as a VSYNC call on the VDP
  (`rt_vb_frame`), and takes it off only at the next `vsync()` after a flip; a swap in between can
  run once too often or not at all, and one of the two screens misses what was drawn: they
  alternate, the picture flickers. xmasgame's title did after `warm_up()` (2026-12-16; now
  it flips there too; confirmed on the hardware).

### Compressed pictures
- The compiler compresses every `image(...)` asset with the VDP's own compression (TurboVega's,
  `compiler/src/compress.rs`, a port of vdp-console8 `video/compression.h`) when that makes it
  smaller; the runtime uploads it into buffer `$4FFF` and has the VDP unpack it
  (`VDU 23,0,&A0,buf;&41,$4FFF;`) on first use (xmasgame: in `preload()`, at the start). The
  descriptor's first byte is flags: 1 loaded, 2 compressed, 4 opaque (the runtime cannot scan
  compressed pixels for transparency). xmasgame: 407 KB -> 200 KB. Only literals enter the
  window, so a flat run costs 10 bits per 4 bytes at best. The self-hosted compiler does not
  compress (its tests turn compression off: `compress::OFF`). Confirmed on the hardware.

### Speed (2026-12-22, measured in the emulators, not yet on the hardware)
- A byte to the VDP costs about 250 cycles through MOS, with `RST $18` (a block) as with `RST $10`:
  building an unbatched command in a buffer gains nothing (tried). `vdu_batch(true)` does:
  a `plot` 1500 -> 250 cycles. The test emulator counts nothing for MOS: measure output in Fab.
- Cycle counts with the real MOS, without a screen: `agon-cli-emulator -u --mos
  firmware/mos_console8.bin --sdcard DIR` with `load p.bin` / `run` in `DIR/autoexec.txt`; in an `asm`
  block `out ($40),a` resets the counter, `out ($41),a` prints it, `out ($00),a` quits.
- `game_profile` (ignored test, `LZ80N_EXAMPLE`): where a frame's cycles go.
- On Windows with `core.autocrlf=true` the test `selfhost_ide_many_lines` fails (the examples get CRLF).

### Emulators
- The Fab emulator (`~/Dev/fab-agon-emulator`) runs these programs at 30 FPS at most (christmas
  too, batched or not) and shows none of the VDP's timing glitches: speed and shaking can only be
  judged on the hardware.
- The test emulator (`compiler/src/agon_emu.rs`) draws no sprites and does not model the VDP's
  cost.
- Start a program in Fab: `load X.bin` and `run` in `sdcard/autoexec.txt`; delete the file once
  it has booted.

### Sending to the Agon
- `recv.bin` is in `/bin` on the Agon. `tools/agon_send.py FILE=NAME` waits for it. `recv` asks
  with a quick run of 'C' bytes; a lone 'C' surrounded by silence is also taken.
- `tools/agon_bridge.py -d DIR` can type on the Agon (`echo 'type recv\r' > DIR/in`, then
  `echo 'send FILE=NAME' > DIR/in`, output in `DIR/out.log`), but only in console mode
  (`SET Console 1`). A reset of the VDP turns console mode off, and opening the port can reset it.
  Console mode also slows the VDP down: stop the bridge before measuring FPS.

- **"Max errors" at the very first block: console mode is on.** In console mode the VDP's keyboard
  (`agon_ps2.h`, `getKeyboardKey`) reads the serial port too and takes bytes of the YMODEM
  blocks. Sign: the prompt (`/... *recv`) comes over the serial line. `SET CONSOLE 0` (or reset
  the Agon) before `recv`. (Confirmed 2026-12-16: after `set console 0` the 200 KB game went over
  with no NAK; the size of the file did not matter.)
  `agon_send.py` also waits 30 ms after every ACK (`--pause`), as the VDP prints the progress after
  the ACK.

### Sound
- A tune is at most 255 characters. A long song goes in phrases, one string per channel per
  phrase, all of the same length in frames; start the next phrase on every channel when channel 0
  has finished (xmasgame writes them with a script).

- Bell sounds (added 2026-12-16): `sound_wave(ch, w)` sets a channel's tone waveform (0 square,
  1 triangle, 2 sawtooth, 3 sine; `rt_snd_tw`), and `~n` in a tune makes every note's volume drop
  by 1 every n frames (`snd_dec`/`snd_dc`/`snd_cv` in the sound driver; `~0` holds it). The
  channels play continuously (frequency and volume changes), so the VDP's own ADSR envelope is
  not retriggered per note: the fade is done by the driver. Test: `run_sound_wave_and_fade`.
  Bug found on the hardware ("only one note"): `rt_ay_voice` took any non-zero waveform for noise
  and sent the noise's frequency; it tests for 4 now. Also the VDP's volumes are logarithmic
  (`rt_ay_vol`: 15 = 127, 12 = 48, 11 = 34, 9 = 17). Keep the accompaniment below the melody and
  on the same waveform.
  In `docs/spec.md` and the manuals (17.1, 17.2).

### Fonts (2026-12-16, checked in the Fab emulator, not yet on the hardware)
- A font of another size: 256 letters in one VDP buffer sent as a single block (&A0 command 0, one
  byte a row for widths up to 8, the left pixel in bit 7), `VDU 23,0,&95,1,id;w,h,ascent,0`, then
  `VDU 23,0,&95,0,id;0` selects it (id 65535: the system font). `VDU 31`, 28 and the scrolling then
  count in the new letter size, and the VDP sends the new columns to MOS (`sysvar_scrCols`,
  `ix+$13`; clear bit 4 of `ix+4` before, wait for it after): 4 × 8 gives 80 columns in 320 × 240.
  An old VDP keeps 40: look at the columns. `examples/editor.lz80n`.
- Nicer 80 columns: mode 4 (640 × 240) with the 8 × 8 system font, like the Next's 80-column mode
  (the user found the 4 × 8 letters not nice enough); the editor starts in it.

### AC, the Agon Commander (tools/ac, 2026-12-16; run in Fab with the real MOS, not yet on the hardware)
- `lz80nc tools/ac/ac.lz80n`, then `ac.bin` into `/bin` (typed as `ac`). Tests: `tests_ac.rs`.
- MOS calls it makes through the file module's `file_mos()`: `$03` cd, `$06` ren (folders too), `$07`
  mkdir, `$9E` getcwd; `mos_del` deletes empty folders. Several folders open at once: one 64-byte
  `DIR` each with `$91` / `$93` (`file_opendir` has only one).
- It comes back after an LZ80N program as the IDE does (`RT_RET`); its state waits at `$0AF200`.
  A program loaded at `$040000` by `mos_oscli` would overwrite it: it starts programs itself.
- Compiler bug found and fixed in both compilers (2026-12-16): in `f(g(a), g(b))` with `g` returning
  a `string` both arguments were the second result (`g` has one result buffer, passed by reference).
  Such an argument is copied into a temporary of the caller now (`gen_arg`; `own_result` in
  `selfhost/codegen.lz80n`). Test: `run_string_results_as_arguments`.
- To try the keys in Fab without a keyboard: a copy of the source whose `next_key()` reads a list.

### The IDE's screen (2026-12-16)
- `selfhost/ide.lz80n` and `selfhost/buildlog.lz80n` run in mode 4 (80 × 30), or in
  mode 0 (80 × 60) after Ctrl+5 (`set_rows`, kept in `ide.cfg`; the compiler's stages keep the
  mode they find, 0 or 4: `ls_row`, `lb_y`); `asm.lz80n` sets mode 0 again before it starts the compiled program. The
  boxes were laid out for 32 rows and fit. Checked in Fab, not yet on the hardware. The pictures
  in `docs/screenshots` (01 to 07) still show 80 × 60.

### Exiting to MOS
- A program that leaves a double-buffered mode on makes MOS write into the hidden screen: after
  the exit only the cursor shows. The runtime keeps `sysvar_scrMode` (`ix+$27`) in `rt_mos_mode`
  at its start (`rt_agon_init`); xmasgame sends `VDU 22,(rt_mos_mode)` at the exit (confirmed on
  the hardware). Reading the sysvar in the
  program's first line is too late: the runtime has set the program's mode by then (the first try
  read 136, its own double-buffered mode). christmas.lz80n still ends in `layer2_mode(L2_256)`.

### Pictures
- 64 colours (levels 0/85/170/255; the Agon's VGA output has 2 bits a channel, there are no
  more): a smooth fade becomes steps. Between parallax bands an ordered dither looked dotted and
  was disliked; now every pixel is blended with the colour behind and rounded to the 64 colours
  (solid steps that follow the picture), over a gently waving edge.
  The fades are in the pictures, made on the PC: nothing is computed on the Agon.
- Bands cut from one landscape picture carry their own sky and a flat strip at the bottom: make
  the sky transparent and cut the strip off before stacking them.

### Project layout
- `examples/` has small programs only; a game gets its own repository (the source, `assets/`, the
  original artwork in `art/`, the scripts that make the pictures and the music, `build.sh`, and a
  `test.sh` that runs its tests in a copy of this compiler).

### Steady pictures: what a game taught (2026-12-16, confirmed on the hardware)
"xmasgame" in these notes is Christmas Delivery, a game that was made here and has its own
(private) repository now, with its tests and its own `CLAUDE.md`. Keep games out of this repository.
- **Many 16 × 16 hardware sprites on the same lines make the picture shake** (the figure looks
  doubled, lines below it): a sleigh of 8 × 3 did, 6 × 2 in christmas.lz80n does not. One big
  sprite (`sprite_picture`) cured it. It was not the frame step, sprite 0, the order of the moves
  around the flip or the scrolling.
- Big sprites cost too: the scanline interrupt has about 127 us for two lines (320 × 240, 60 Hz), in
  which it copies the background from PSRAM and walks every pixel of the sprites on them, also the
  transparent ones. 128 + 32 pixels side by side gave black stripes, and now and then the picture
  jumped a few rows (a missed interrupt). Cut the empty edges off the pictures, and draw what does
  not move into the background (confirmed on the hardware).
- One jerk at the first sound of a channel: its waveform changes (noise to square),
  `AudioChannel::setWaveform` detaches and attaches the generator, and vdp-gl's
  `SoundGenerator::attach` / `detach` stop and start the whole sound output. `sound_reset()` sets
  every channel back to noise. Do `sound_mix(ch, true, false)` on the effect channels behind the
  loading screen and after `sound_reset()`.
- A sprite's first showing of a pattern sends a new frame: show every pattern once, off the
  screen, while loading.
- No `cls()` in a game that uses sprites, once it runs: VDU 12 switches every sprite off on the VDP
  (`Context::cls`) and the runtime (`rt_spr_forget`) sends all their frames again. Draw over the
  whole screen instead. (xmasgame's sleigh was missing once in play: the likely cause.)
- Do not change sprites, sound and numbers in one picture: the sound can go one picture later, a
  score line can draw one or two changed characters a picture.
- To find such things: run the program in the test emulator and compare the commands
  (`m.vdp.run_kinds`, `m.vdp.audio`, `m.vdp.stream.len()`) of the pictures around the event.
- The drawing calls take RRRGGGBB colours (`rgb(...)`), not the text colours like `BRIGHT_RED`.
- `cargo test` does not build `lz80nc`: run `cargo build --release` before compiling with it.
- Only one program at a time on the serial port ("multiple access on port", "Resource busy").
- The Fab emulator quit at once when started from the shell on 2026-12-16 (exit code 0): not
  looked into.

### 1.8.0 (2026-12-16)
`sprite_picture(p, img)`, compressed pictures, `sound_wave(ch, w)`, the tune command `~n`,
`rt_mos_mode`. The whole checklist is done (VS Code extension 1.6.0); the
commit, the push and the `v1.8.0` tag only when the user asks.
- The manuals have a "New in 1.8.0" / "Újdonságok az 1.8.0-ban" list on the first page: write it
  anew at the next version.
- Both manuals were reviewed from start to end against the compiler by an agent (2026-12-16); its
  corrections are in. Compile every new sample before writing it down.
- `sample_playing()` counted the sample's length in 1/50 s against 60 frames a second and turned
  false a sixth too early: fixed in both compilers.
- All tests pass (the old `sendhex` failure, which also failed the CI on `development`, was a test
  that did not know the new first line of `tools/sendhex.lz80n`).
- Open compiler problems found by the review: a `fixed` field default given as an integer
  (`fixed v = 1` in a struct) is stored raw and reads 0, without an error (the manual allows
  defaults only for integer fields); `for x = 0, 3.5` with a `fixed` bound is accepted and steps
  by 1/256; `byte string = 1` is accepted although `string` is reserved.
- A picture without transparent pixels must not be drawn with `draw_image` and used with
  `sprite_picture`: drawn first, it is uploaded in the native format, which cannot be a sprite
  frame (from the code, not tried).
- The modules are found by searching the program's text, comments too: the word `rect` in a
  comment brings the graphics module in and switches the program to the graphics mode.

### 1.8.1 (2026-12-16)
The IDE in 80 × 30 (Ctrl+5: 80 × 60), AC, `editor.lz80n`, the string argument fix. `release.yml` and `ci.yml`
put AC into the SD card archive as `bin/ac.bin` (it needs no other file). The checklist is
done; the VS Code extension stays 1.6.0 (no new language element or library function). The commit,
the push and the `v1.8.1` tag only when the user asks.

### 1.9.0 (2026-12-20)
The detailed language help: `docs/help/*.md` + the manual, laid out by `compiler/src/helpfiles.rs`
(the same file in both repositories) into `lib/help/`; the manual's own bar and the right button
in the IDE. The VS Code extension stays 1.6.0. The commit, the push and the `v1.9.0` tag only when
the user asks.

### 1.9.1 (2026-12-22)
Speed only: the self-hosted compiler, the batched drawing, `long` division, `native16` (see "Speed").
The checklist is done; the VS Code extension stays 1.6.0. To check on the hardware: christmas and
shooter (the drawing path changed). The commit, the push and the `v1.9.1` tag only when the user asks.

### 1.10.1 (2026-12-29)
IDE 2.0.0 (projects, export, find in all files, file in line), the mouse in pixels, the compile window
in the IDE's colours. No change in the language.

### 1.10.0 (2026-12-28)
From LZ80N 2.1.0: the library selection by names (#46 / #47 there), `compose` / `attach`,
`kempston(1)`, `JOY_FIRE2`. The pins of joystick port 2 (PC0/2/4/6, PD4/6) are those of the Fab
emulator's `joypad.rs`: not yet confirmed on the hardware. `composite.lz80n` is right in the Fab
emulator in every direction and size. To check on the hardware: the same, a second
joystick. The VS Code extension is 1.7.0. The push and the `v1.10.0` tag only when the user asks.
