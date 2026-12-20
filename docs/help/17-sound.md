## Sound effects and tunes

Nine channels, 0 to 8, handled in three groups: 0 to 2, 3 to 5 and 6 to 8.

Effects and tunes go on while the program calls `vsync()`, `pause` or `wait_key`: these run the sound driver.

### `beep(ch, note, frames)`

Plays one note in the background; the program does not wait.

| Parameter | Meaning |
|-----------|---------|
| `ch` | the channel, 0 to 8 |
| `note` | octave * 12 + semitone: 48 is C4, 57 is A4 (440 Hz), 60 is C5 |
| `frames` | how long; 60 is a second |

```lua
beep(0, 60, 6)
pause(10)
beep(0, 67, 12)
pause(15)
```

* A new note on the same channel replaces the one that is sounding.
* Keep a channel free for the effects: channel 6 for shots while the music plays on 0 to 2.

See also: `play`, `tone`, `playing`

### `play(ch, "tune")`, `play_loop(ch, "tune")`

Plays a tune written as text: once, or over and over.

| Sign | Meaning |
|------|---------|
| `c d e f g a b` | a note. `#` or `+` after it: sharp, `-`: flat. A number after it: its length in frames |
| `r` | a rest |
| `o4` | the octave, 0 to 8 |
| `>` `<` | one octave up, down |
| `l10` | the length of the notes without a number, in frames (60 is a second) |
| `v12` | the volume, 0 to 15 |
| `~4` | every note fades: 1 step quieter every 4 frames |

```lua
play_loop(0, "o5 l12 e d c d e e e24 d d d24 e g g24")
play_loop(1, "o3 l24 c g c g c g < g > c")
pause(100)
sound_off(0)
sound_off(1)
```

* Start the voices of a tune one after the other without waiting in between, then they stay together.
* A tune is at most 255 characters. Spaces are ignored.
* The last frame of a note is silent, so equal notes are heard one by one.

See also: `playing`, `sound_wave`, `sound_off`, `music_play`

### `playing(ch) -> bool`

Is a `beep` or a tune still sounding on the channel?

```lua
play(0, "o4 l8 c e g > c")
while playing(0) do vsync() end
print("over")                   --> over
```

See also: `play`, `beep`

### `tone(ch, period)`

Turns on a steady tone. It sounds until `sound_off`.

* The frequency is 109375 / `period` Hz: a smaller number is higher. 1 to 4095.

```lua
word period = 40
for loud = 15, 1, -1 do         -- a falling laser shot
    vsync()
    tone(6, period)
    volume(6, loud)
    period += 25
end
sound_off(6)
```

See also: `volume`, `noise`, `note_period`

### `noise(ch, period)`

Turns on noise: explosions, wind, drums. `period` 0 to 31, a bigger number is deeper.

```lua
for loud = 15, 1, -1 do         -- an explosion
    noise(7, 28)
    volume(7, loud)
    pause(2)
end
sound_off(7)
```

* The three channels of a group share one `period`.

See also: `tone`, `volume`

### `volume(ch, v)`

The loudness of a channel, 0 (silent) to 15.

```lua
tone(6, 248)                    -- about 440 Hz
volume(6, 12)
pause(25)
sound_off(6)
```

* The steps are not even: 12 is much quieter than 15.

See also: `tone`, `noise`

### `sound_off(ch)`, `sound_reset()`

Silences one channel and stops its tune; `sound_reset()` silences all of them.

```lua
beep(2, 50, 100)
sound_off(2)
print(playing(2))               --> false
```

See also: `playing`

### `sound_mix(ch, tone_on, noise_on)`

What a channel gives out: the tone, the noise, or both.

```lua
tone(6, 600)
noise(6, 10)
sound_mix(6, true, true)
volume(6, 10)
pause(10)
sound_off(6)
```

See also: `tone`, `noise`

### `sound_wave(ch, w)`

The shape of the sound of a channel.

| `w` | Sound |
|-----|-------|
| 0 | square (the default) |
| 1 | triangle: soft, like a bell |
| 2 | sawtooth: sharp |
| 3 | sine: the softest |

```lua
sound_wave(0, 1)
play(0, "v15~4 o5 l16 e e e32 e e e32 e g c24 d8 e64")
while playing(0) do vsync() end
```

See also: `play`, `tone`

### `note_period(n) -> word`

The `period` of a note, for `tone`.

```lua
tone(6, note_period(57))        -- A4
volume(6, 10)
pause(20)
sound_off(6)
```

See also: `tone`, `beep`

### `ay_write(chip, reg, value)`

Writes a sound register of a group (0 to 2) directly: 0 to 5 the periods, 6 the noise, 7 the mixer, 8 to 10 the volumes.

```lua
ay_write(2, 8, 0)
```

See also: `tone`, `volume`

### `sound_tick()`

One step of the sound driver. `vsync()` calls it: programs do not need it.

See also: `vsync`
