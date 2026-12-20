## Samples and music files

Recorded sounds (`.wav`) and tracker music (`.pt3`).

### `sample_play(s, voice)`, `sample_loop(s, voice)`

Plays a recorded sound in the background: once, or over and over.

```lua
asset boom = "assets/boom.wav"
sample_play(boom)
while sample_playing() do vsync() end
print("bang")                   --> bang
```

* A `.wav` file with 8 or 16 bits, not compressed, mono or stereo (it becomes mono).
* `voice` is 0, 1 or 2, and may be left out (0): three samples can sound at once, beside the nine channels.
* The first use sends the sample to the VDP, which takes a moment.
* A second at 8 kHz takes 8 KB.

See also: `sample_stop`, `asset`, `beep`

### `sample_stop(voice)`, `sample_playing(voice) -> bool`

Stops the sample, and tells whether one is sounding.

```lua
asset hum = "assets/hum.wav"
sample_loop(hum)
pause(50)
sample_stop()
print(sample_playing())         --> false
```

* Without `voice` they mean all three.

See also: `sample_play`

### `music_play(m)`, `music_once(m)`

Plays a `.pt3` module (ProTracker 3 or Vortex Tracker II): over and over, or once.

```lua
asset tune = "assets/tune.pt3"
music_play(tune)
pause(100)
music_stop()
print(music_playing())          --> false
```

* A second parameter chooses the group of three channels, 0 to 2 (0 when left out): `music_play(tune, 1)`. Keep the effects on the other channels.
* `vsync()`, `pause` and `wait_key` keep it going.
* The compiler on the Agon does not take `.pt3` files yet; `lz80nc` on a PC does.

See also: `music_stop`, `play`, `asset`

### `music_stop()`, `music_playing() -> bool`

Stops the music, and tells whether it is sounding.

```lua
asset tune = "assets/tune.pt3"
music_once(tune)
print(music_playing())          --> true
music_stop()
```

See also: `music_play`
