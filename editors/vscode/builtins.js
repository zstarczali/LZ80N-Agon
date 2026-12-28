// Reference data for hovers, completion and signature help.
// Source: docs/manual-en.md (chapters 9-19, 24). Keep in sync with the manual.
'use strict';

/** name -> [signature, description, chapter] */
const FUNCTIONS = {
  // 11 text output
  print: ['print(a, b, …)', 'Print values separated by spaces, then a new line.', 11],
  write: ['write(a, b, …)', 'Print values without separators and without a new line.', 11],
  at: ['at(row, col)', 'Set the print position (`VDU 31`; 30 rows in the graphics modes).', 11],
  ink: ['ink(c)', 'Text colour 0–15.', 11],
  cls: ['cls()', 'Clear the screen, cursor to 0,0.', 11],
  border: ['border(c)', 'Does nothing on the Agon (accepted for completeness).', 11],
  // 12 input
  key: ['key(KEY_x) -> bool', 'Is the key held down.', 12],
  kempston: ['kempston([n]) -> byte', 'Joystick port 1 of the Console8, or the cursor keys and SPACE; `kempston(1)`: joystick port 2. Bits `JOY_RIGHT`, `JOY_LEFT`, `JOY_DOWN`, `JOY_UP`, `JOY_FIRE2`, `JOY_FIRE`.', 12],
  any_key: ['any_key() -> bool', 'Is any key held down.', 12],
  wait_key: ['wait_key()', 'Wait until all keys are released, then wait for a key press.', 12],
  // 13 time, random
  vsync: ['vsync()', 'Wait for the next frame (60 per second); shows the sprites\' changes and runs the sound driver.', 13],
  pause: ['pause(n)', 'Wait `n` frames.', 13],
  frames: ['frames() -> word', 'Frame counter since the program started.', 13],
  random: ['random(n) -> word', 'Random number 0 … n-1; `random(0)` gives a full 16-bit value.', 13],
  seed: ['seed(w)', 'Start the random sequence from `w` (same seed → same sequence).', 13],
  cpu_speed: ['cpu_speed(s)', 'Does nothing on the Agon (accepted for completeness).', 13],
  // 14 graphics
  layer2_visible: ['layer2_visible(on)', 'Does nothing on the Agon: the screen is always shown.', 14],
  layer2_clear: ['layer2_clear(c)', 'Fill the screen (the picture area in `L2_256`) with colour `c`.', 14],
  layer2_flip: ['layer2_flip()', 'Double buffering: show the image drawn so far, draw into the other buffer.', 14],
  layer2_mode: ['layer2_mode(m)', '`L2_256` (256x192 in the middle of 320x240, default), `L2_320` (320x240), `L2_640` (640x240) or `L2_200` (320x200).', 14],
  layer2_width: ['layer2_width() -> word', 'Width of the current graphics mode: 256, 320 or 640.', 14],
  layer2_height: ['layer2_height() -> word', 'Height of the current graphics mode: 192, 240 or 200.', 14],
  layer2_scroll: ['layer2_scroll(dx, dy)', 'Move the picture `dx` pixels right (left if negative) and `dy` down (up); the VDP moves it, the strip that comes in gets the colour of the last `layer2_clear`.', 14],
  band_scroll: ['band_scroll(y, h, dx)', 'Move only rows `y` … `y + h - 1` (the whole width) `dx` pixels right (left if negative); the VDP moves them. A parallax layer: then draw only the strip that came in (`draw_image_part`).', 14],
  vdu_batch: ['vdu_batch(on)', 'Collect the VDP commands and send them as one VDP buffer, run at `layer2_flip()`, `vsync()`, `vdu_flush()` or when 2 KB are full: a command run from a buffer costs the VDP about 2.5 times less.', 14],
  vdu_flush: ['vdu_flush()', 'With `vdu_batch`: send what was collected now, so the VDP draws it while the program makes the next part.', 14],
  vdp_sync: ['vdp_sync(on)', '`false`: `vsync()` does not wait for the VDP to draw what it got (only for the frame), so the eZ80 makes the next picture meanwhile. `true` is the default.', 14],
  plot: ['plot(x, y, c)', 'Draw a pixel.', 14],
  point: ['point(x, y) -> byte', 'Read a pixel.', 14],
  hline: ['hline(x, y, len, c)', 'Horizontal line.', 14],
  vline: ['vline(x, y, len, c)', 'Vertical line.', 14],
  line: ['line(x0, y0, x1, y1, c)', 'Line between two points.', 14],
  rect: ['rect(x, y, w, h, c)', 'Rectangle outline.', 14],
  fill_rect: ['fill_rect(x, y, w, h, c)', 'Filled rectangle.', 14],
  rgb: ['rgb(r, g, b) -> byte', 'Build a colour: r, g 0–7, b 0–3.', 14],
  circle: ['circle(x, y, r, c)', 'Circle outline.', 14],
  fill_circle: ['fill_circle(x, y, r, c)', 'Filled circle.', 14],
  ellipse: ['ellipse(x, y, rx, ry, c)', 'Ellipse outline, radii `rx` and `ry`.', 14],
  fill_ellipse: ['fill_ellipse(x, y, rx, ry, c)', 'Filled ellipse.', 14],
  triangle: ['triangle(x0, y0, x1, y1, x2, y2, c)', 'Triangle outline.', 14],
  fill_triangle: ['fill_triangle(x0, y0, x1, y1, x2, y2, c)', 'Filled triangle (corners in any order).', 14],
  draw_image: ['draw_image(img, x, y)', 'Draw a picture declared with `asset img = image("file.png")`.', 16],
  draw_image_part: ['draw_image_part(img, x, y, sx, sy, w, h)', 'Draw the `w` × `h` part of a picture whose top left corner is at (`sx`, `sy`) in the picture, e.g. one tile of a tile sheet. Clipped to the picture and to the screen.', 16],
  image_width: ['image_width(img)', 'Width of a picture asset (a compile-time constant).', 16],
  image_height: ['image_height(img)', 'Height of a picture asset (a compile-time constant).', 16],
  image: ['image("file.png")', 'In an `asset` declaration: convert a PNG into a picture (RGBA2222) at compile time.', 16],
  // 15 palette
  palette: ['palette(layer, index, colour)', 'Set palette entry `index` to an 8-bit `RRRGGGBB` colour (`VDU 19`). `layer` is not used (`PAL_LAYER2`).', 15],
  palette9: ['palette9(layer, index, colour)', '9-bit `RRRGGGBBB` colour.', 15],
    rgb9: ['rgb9(r, g, b) -> word', '9-bit colour: r, g, b 0–7.', 15],
  // 16 sprites
  sprite_load: ['sprite_load(first, asset)', 'Upload the 16x16 patterns of a PNG asset to the VDP, starting at pattern `first`.', 16],
  sprite_picture: ['sprite_picture(p, img)', 'Make a whole picture (`asset img = image("file.png")`, at most 255x255) pattern `p` (0-63): one sprite of any size.', 16],
  sprites_visible: ['sprites_visible(on, over_border)', 'Turn the sprites on or off (`over_border` is not used).', 16],
  sprites_hardware: ['sprites_hardware(on)', 'Hardware sprites (the default: the VDP puts them on the picture as it sends it out, no drawing cost; VDP 2.13.1+) or software sprites, for the sprites defined so far and later.', 16],
  sprite_collision: ['sprite_collision() -> bool', 'Do any two visible sprites overlap (their 16 << scale squares)? Find the pair with `sprite[a].overlaps(sprite[b])`.', 16],
  // 17 sound
  beep: ['beep(ch, note, frames)', 'Play a note for a number of frames, in the background.', 17],
  tone: ['tone(ch, period)', 'Square wave; frequency = 109375 / period Hz (period 1–4095).', 17],
  noise: ['noise(ch, period)', 'Noise, period 0–31 (one noise setting per group of three channels).', 17],
  volume: ['volume(ch, v)', 'Volume 0–15.', 17],
  sound_off: ['sound_off(ch)', 'Silence a channel and stop its tune.', 17],
  sound_reset: ['sound_reset()', 'Silence everything.', 17],
  sound_mix: ['sound_mix(ch, tone_on, noise_on)', 'Turn the tone and noise of a channel on or off.', 17],
  sound_tick: ['sound_tick()', 'The sound driver (run by `vsync()`).', 17],
  play: ['play(ch, "music")', 'Play a PLAY-style tune once, in the background (e.g. `"o4 l8 c e g >c"`). `~4`: the notes fade, 1 volume step every 4 frames.', 17],
  play_loop: ['play_loop(ch, "music")', 'Play a PLAY-style tune in a loop, in the background.', 17],
  sound_wave: ['sound_wave(ch, w)', 'The waveform of the channel\'s tones: 0 square (default), 1 triangle, 2 sawtooth, 3 sine.', 17],
  playing: ['playing(ch) -> bool', 'Is a beep or tune still playing.', 17],
  note_period: ['note_period(n) -> word', 'Tone period of note `n` = octave × 12 + semitone (A4 = 57 = 440 Hz).', 17],
  ay_write: ['ay_write(group, reg, value)', 'Write a sound register directly (group 0–2, register 0–10).', 17],
  music_play: ['music_play(m, group)', 'Play `.pt3` music (`asset m = "file.pt3"`) over and over, on channel group 0–2 (default 0: channels 0–2).', 17],
  music_once: ['music_once(m, group)', 'Play `.pt3` music once.', 17],
  music_stop: ['music_stop()', 'Stop the music and silence its channels.', 17],
  music_playing: ['music_playing() -> bool', 'Is the music still playing.', 17],
  sample_play: ['sample_play(s, voice)', 'Play a sample (`asset s = "file.wav"`) once on voice 0–2 (default 0); replaces the one playing on that voice.', 17],
  sample_loop: ['sample_loop(s, voice)', 'Play a sample over and over on voice 0–2 (default 0) until `sample_stop`.', 17],
  sample_stop: ['sample_stop(voice)', 'Stop the sample on a voice; without one, all three.', 17],
  sample_playing: ['sample_playing(voice) -> bool', 'Is a sample playing on the voice (without one: on any voice).', 17],
  // 19 memory
  addr: ['addr(x) -> word', 'Address of a variable, array, element or field.', 19],
  dma_copy: ['dma_copy(src, dst, len)', 'Copy memory in the data segment.', 19],
  dma_fill: ['dma_fill(dst, len, value)', 'Fill memory in the data segment.', 19],
  // 19.2 files
  file_open: ['file_open(name, mode) -> byte', 'Open a file on the SD card: `FILE_READ`, `FILE_WRITE` (create or empty) or `FILE_APPEND`; a handle or `FILE_ERROR`.', 19],
  file_close: ['file_close(h)', 'Close a file or a folder.', 19],
  file_read: ['file_read(h, address, count) -> word', 'Read up to `count` bytes to `address`; the number read, 0 at the end.', 19],
  file_write: ['file_write(h, address, count) -> word', 'Write `count` bytes from `address`; the number written.', 19],
  file_getc: ['file_getc(h) -> word', 'The next byte of a file (buffered), or `FILE_EOF` at the end.', 19],
  file_seek: ['file_seek(h, pos)', 'Move to byte `pos` from the start of the file.', 19],
  file_pos: ['file_pos(h) -> long', 'The current position in the file.', 19],
  file_size: ['file_size(h) -> long', 'The size of an open file.', 19],
  file_exists: ['file_exists(name) -> bool', 'Does the file exist?', 19],
  file_delete: ['file_delete(name) -> bool', 'Delete a file.', 19],
  file_opendir: ['file_opendir(path) -> byte', 'Open a folder (`"."`: the current one) for `file_readdir`; a handle or `FILE_ERROR`.', 19],
  file_readdir: ['file_readdir(h, address) -> bool', 'The next folder entry into a 280-byte buffer: attributes (bit 4: a folder), the name ending with 0, time, date, size; false at the end.', 19],
  file_exec: ['file_exec(command) -> bool', 'Run a MOS command, e.g. `file_exec("cd games")`.', 19],
  // 9 strings
  len: ['len(s) -> byte', 'Length of a string.', 9],
  sub: ['sub(s, from, count) -> string', 'Part of a string.', 9],
  find: ['find(s, t) -> byte', 'Position of `t` in `s`, or `NOT_FOUND`.', 9],
  val: ['val(s) -> sword', 'Number from a string.', 9],
  str: ['str(x) -> string', 'Number as a string.', 9],
  asc: ['asc(s, i) -> byte', 'Character code at position `i`.', 9],
  chr: ['chr(c) -> string', 'One-character string.', 9],
  upper: ['upper(s) -> string', 'Upper-case copy.', 9],
  lower: ['lower(s) -> string', 'Lower-case copy.', 9],
  // 10 math
  abs: ['abs(x)', 'Absolute value (any number type).', 10],
  min: ['min(a, b)', 'Smaller of two numbers.', 10],
  max: ['max(a, b)', 'Larger of two numbers.', 10],
  clamp: ['clamp(x, lo, hi)', 'Limit `x` to `lo … hi`.', 10],
  sqrt: ['sqrt(x)', 'Square root: integer → `byte`, `fixed` → `fixed`.', 10],
  sin: ['sin(a) -> fixed', 'Sine of a `byte` angle (256 = full circle).', 10],
  cos: ['cos(a) -> fixed', 'Cosine of a `byte` angle (256 = full circle).', 10],
  atan2: ['atan2(y, x) -> byte', 'Angle of a vector (`sword` or `fixed` arguments) as a `byte` angle.', 10],
  round: ['round(f) -> sword', 'Round a `fixed` value to an integer.', 10],
};

/** hardware arrays / objects */
const ARRAYS = {
  memory: ['memory[address]', 'Read or write a byte of the data segment.', 19],
  sprite: ['sprite[n]', 'Sprite 0–127 (`Sprite` object): `x y pattern mirror_x scale visible`, `position(x, y)`, `show(pattern)`, `hide()`, `update()`, `compose(cols, rows)`, `attach(dx, dy, pattern)`, `overlaps(other)`.', 16],
};

const TYPES = {
  bool: 'Boolean, 1 byte: `true` / `false`.',
  byte: 'Unsigned 8-bit integer, 0 … 255.',
  sbyte: 'Signed 8-bit integer, -128 … 127.',
  word: 'Unsigned 16-bit integer, 0 … 65535.',
  sword: 'Signed 16-bit integer, -32768 … 32767.',
  fixed: '8.8 fixed point number, -128 … 127.996 (literals like `1.25`).',
  long: 'Signed 32-bit integer, -2147483648 … 2147483647.',
  fixed16: '16.16 fixed point number, -32768 … 32767.99998.',
  string: 'String value, up to 64 characters (65 bytes; literals and constants up to 255). By-value copy, `..` concatenates.',
  Sprite: 'Standard library class of a sprite (`sprite[n]`).',
};

const KEYWORDS = [
  'and', 'or', 'not', 'if', 'then', 'elseif', 'else', 'end', 'while', 'do', 'for',
  'function', 'return', 'break', 'const', 'var', 'true', 'false', 'asm', 'struct',
  'class', 'asset', 'interrupt', 'far', 'noinit', 'include', 'self', 'frame',
  'extends', 'super',
];

const COLOURS = ['BLACK', 'BLUE', 'RED', 'MAGENTA', 'GREEN', 'CYAN', 'YELLOW', 'WHITE'];
const CONSTANTS = {};
COLOURS.forEach((c, i) => {
  CONSTANTS[c] = `Colour ${i}.`;
  CONSTANTS['BRIGHT_' + c] = `Colour ${i + 8}.`;
});
for (const c of 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789') CONSTANTS['KEY_' + c] = 'Key code for `key()`.';
for (const k of ['SPACE', 'ENTER', 'CAPS', 'SYM']) CONSTANTS['KEY_' + k] = 'Key code for `key()`.';
for (const j of ['RIGHT', 'LEFT', 'DOWN', 'UP', 'FIRE', 'FIRE2']) CONSTANTS['JOY_' + j] = 'Joystick bit, test with `kempston() & JOY_' + j + '`.';
CONSTANTS.NOT_FOUND = '255, returned by `find()`.';
CONSTANTS.TRANSPARENT = '`$E3`: drawn as black; transparent in `.spr` sprite patterns.';
CONSTANTS.PAL_LAYER2 = 'The palette, for `palette()` / `palette9()`.';
CONSTANTS.L2_256 = '256x192 in the middle of the 320x240 screen, 64 colours, for `layer2_mode()`.';
CONSTANTS.L2_320 = '320x240, 64 colours, for `layer2_mode()`.';
CONSTANTS.L2_640 = '640x240, 64 colours, no double buffering, for `layer2_mode()`.';
CONSTANTS.L2_200 = '320x200, 64 colours, 25 text rows, for `layer2_mode()`.';
CONSTANTS.FILE_READ = '`file_open()` mode: read an existing file.';
CONSTANTS.FILE_WRITE = '`file_open()` mode: create or empty a file for writing.';
CONSTANTS.FILE_APPEND = '`file_open()` mode: open or create a file, write at its end.';
CONSTANTS.FILE_ERROR = '255: `file_open()` / `file_opendir()` failed; see `file_status`.';
CONSTANTS.FILE_EOF = '`$FFFF`: `file_getc()` at the end of the file.';
CONSTANTS.file_status = 'The MOS error code of the last file call (0: no error).';

module.exports = { FUNCTIONS, ARRAYS, TYPES, KEYWORDS, CONSTANTS };
