## Keyboard and joystick

Which keys are held down, and waiting for one.

### `key(code) -> bool`

Is this key held down right now? The codes are the `KEY_` names below.

```lua
byte x = 20
while not key(KEY_SPACE) do
    vsync()
    if key(KEY_O) and x > 0 then x -= 1 end
    if key(KEY_P) and x < 39 then x += 1 end
    at(12, 0)
    write("x ", x, " ")
end
```

* Several keys can be held at the same time.
* It is true in every frame while the key is down. To act once for each press, remember the last state:

```lua
bool was = false
byte shots = 0
while shots < 10 do
    vsync()
    bool now = key(KEY_SPACE)
    if now and not was then shots += 1 end
    was = now
end
```

See also: `any_key`, `wait_key`, `kempston`, `KEY_SPACE`

### `any_key() -> bool`

Is any key held down?

```lua
while not any_key() do vsync() end
print("pressed")
```

See also: `wait_key`, `key`

### `wait_key()`

Waits until all keys are up, then until one is pressed.

```lua
print("Press a key")
wait_key()
cls()
```

* A key still held from before does not count, so two `wait_key()` need two presses.

See also: `any_key`, `pause`

### `kempston([n]) -> byte`

The state of joystick port 1 of the Console8, together with the cursor keys and SPACE: one bit for each direction and for fire.

```lua
byte x = 100
byte j = kempston()
if j & JOY_LEFT ~= 0 then x -= 2 end
if j & JOY_RIGHT ~= 0 then x += 2 end
if j & JOY_FIRE ~= 0 then beep(0, 60, 4) end
```

* Read it once in a frame into a variable, then test the bits.
* The second joystick: `byte k = kempston(1)`. Without a number, or with 0, it is the first one.

See also: `key`, `JOY_LEFT`

### Joystick bits

| Name | Meaning |
|------|---------|
| `JOY_RIGHT` | right |
| `JOY_LEFT` | left |
| `JOY_DOWN` | down |
| `JOY_UP` | up |
| `JOY_FIRE` | fire, any button |
| `JOY_FIRE2` | the second button |

### Key codes

| Names | Keys |
|-------|------|
| `KEY_1` `KEY_2` `KEY_3` `KEY_4` `KEY_5` | digits |
| `KEY_6` `KEY_7` `KEY_8` `KEY_9` `KEY_0` | digits |
| `KEY_Q` `KEY_W` `KEY_E` `KEY_R` `KEY_T` | the upper row of letters |
| `KEY_Y` `KEY_U` `KEY_I` `KEY_O` `KEY_P` | the upper row of letters |
| `KEY_A` `KEY_S` `KEY_D` `KEY_F` `KEY_G` | the middle row |
| `KEY_H` `KEY_J` `KEY_K` `KEY_L` | the middle row |
| `KEY_Z` `KEY_X` `KEY_C` `KEY_V` | the lower row |
| `KEY_B` `KEY_N` `KEY_M` | the lower row |
| `KEY_SPACE` | space |
| `KEY_ENTER` | enter |
| `KEY_CAPS` | Shift |
| `KEY_SYM` | Ctrl |

See also: `key`
