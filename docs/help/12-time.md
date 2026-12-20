## Time and random numbers

Frames, waiting, measuring, chance.

### `vsync()`

Waits for the next frame, 60 in a second. A game loop calls it once in every round.

```lua
byte t = 0
while not key(KEY_SPACE) do
    vsync()
    t += 1
    at(0, 0)
    write(t, "  ")
end
```

* It also shows the sprites' changes and runs the sound driver: without it tunes do not go on.
* In the graphics modes it first waits until the VDP has drawn everything (not after `vdp_sync(false)`).

See also: `pause`, `frames`, `layer2_flip`, `vdp_sync`

### `pause(n)`

Waits `n` frames; 60 is a second.

```lua
print("ready...")
pause(60)
print("go!")
```

* Tunes go on while it waits.

See also: `vsync`, `frames`, `wait_key`

### `frames() -> word`

The frame counter: it grows by 1 in every frame, and goes on with 0 after 65535.

```lua
word start = frames()
word n = 0
for i = 1, 5000 do n += i end
print((frames() - start) * 50 / 3, "ms")
```

* The difference of two values is right even when the counter passed 65535 in between.

See also: `vsync`, `pause`

### `random(n) -> word`

A random number from 0 to `n` - 1.

```lua
byte dice = byte(random(6)) + 1
if dice >= 1 and dice <= 6 then print("ok") end     --> ok
byte x = byte(random(240))
if random(100) < 25 then x = 0 end      -- in 25 of 100 cases
```

* `random(0)` gives any 16-bit number.
* The result is a `word`: write `byte(random(6))` for a `byte`.
* For another sequence in every game call `seed(frames())` after the player's first key press.

See also: `seed`

### `seed(w)`

Starts the random numbers from `w`. The same number gives the same sequence.

```lua
seed(1234)
word a = random(1000)
seed(1234)
print(a == random(1000))        --> true
```

* Useful for levels made by chance that must look the same every time.

See also: `random`, `frames`

### `cpu_speed(s)`

Does nothing on the Agon, where the processor always runs at 18.432 MHz.

```lua
cpu_speed(MHZ_28)
```

See also: `vsync`

### Speeds

| Name | Value |
|------|-------|
| `MHZ_3` | 0: 3.5 MHz |
| `MHZ_7` | 1: 7 MHz |
| `MHZ_14` | 2: 14 MHz |
| `MHZ_28` | 3: 28 MHz |
