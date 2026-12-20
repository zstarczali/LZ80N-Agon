## Control flow

Decisions and loops.

### `if`, `then`, `elseif`, `else`, `end`

Runs a block when its condition is true. The first true branch runs, the others are skipped.

```lua
byte hp = 6
if hp == 0 then
    print("game over")
elseif hp < 10 then
    print("careful")        --> careful
else
    print("fine")
end
```

* `then` follows every condition of `if` and `elseif`. One `end` closes the whole chain.
* The condition must be a `bool`: `if hp ~= 0 then`, not `if hp then`.

See also: `bool`, `and`, `while`

### `while`, `do`

Repeats a block as long as its condition is true. The condition is checked before each round, so the block may run 0 times.

```lua
word n = 27
byte steps = 0
while n ~= 1 do
    if n % 2 == 0 then n /= 2 else n = n * 3 + 1 end
    steps += 1
end
print(steps)                --> 111
```

* `while true do ... end` runs for ever: the main loop of a game. Leave it with `break`.

See also: `break`, `for`, `vsync`

### `for`

Counts from one number to another, **both included**: `for i = a, b do`, or with a step `for i = a, b, step do`.

```lua
for i = 1, 3 do write(i, " ") end
for i = 10, 0, -5 do write(i, " ") end
print("end")                --> 1 2 3 10 5 0 end
```

* The loop variable is new and local to the loop. Its type comes from the bounds: `for i = 0, 255` counts in a `byte`, 256 times.
* The end value is calculated once, before the first round.
* The step is a constant and not 0. When the start is already past the end, the loop does not run.
* With a `long` bound (or a constant over 65535) it counts in `long`.
* A step of 1 or -1 is the fastest.

See also: `break`, `while`

### `break`

Leaves the innermost `while` or `for` loop at once.

```lua
byte found = 255
byte t[] = {4, 8, 15, 16}
for i = 0, 3 do
    if t[i] == 15 then
        found = i
        break
    end
end
print(found)                --> 2
```

* There is no `goto` and no `continue`: put the rest of the block into an `if`. To leave two loops at once, put them into a function and use `return`.

See also: `return`, `while`, `for`

### `true`, `false`

The two values of `bool`.

```lua
bool running = true
byte n = 0
while running do
    n += 1
    if n == 5 then running = false end
end
print(n)                    --> 5
```

See also: `bool`
