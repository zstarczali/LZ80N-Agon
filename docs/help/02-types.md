## Types

What a variable can hold, and how to convert one type into another.

| Type | Bytes | Values |
|------|-------|--------|
| `bool` | 1 | `false`, `true` |
| `byte` | 1 | 0 to 255 |
| `sbyte` | 1 | -128 to 127 |
| `word` | 2 | 0 to 65535 |
| `sword` | 2 | -32768 to 32767 |
| `long` | 4 | -2147483648 to 2147483647 |
| `fixed` | 2 | -128 to 127.996, in steps of 1/256 |
| `fixed16` | 4 | -32768 to 32767.99998, in steps of 1/65536 |
| `string` | 65 | a text of 0 to 64 characters |

Choose the smallest type that is big enough: 8-bit operations are the fastest.

### Conversions

A value is **widened** by itself: `byte` to `word`, `sbyte` to `sword`, any whole number to `long`, `fixed` to `fixed16`. Between `word` and `sword`, or `byte` and `sbyte`, nothing has to be written either.

**Narrowing** must be written, with the name of the type called like a function. It keeps the low bits.

```lua
word w = 1000
byte b = byte(w)
fixed f = fixed(b / 10) / 2
sword s = sword(f)
print(b, f, s, round(f))    --> 232 11.5 11 12
```

* Without the conversion the error is "cannot implicitly narrow".
* From a fraction to a whole number rounds down; `round` rounds to the nearest.
* There is no conversion to `bool`: write a comparison, `x ~= 0`.

See also: `round`, `str`, `val`

### `bool`

True or false. Conditions (`if`, `while`, `and`, `or`, `not`) need a `bool`; a number is not one.

```lua
bool alive = true
byte count = 3
if alive and count ~= 0 then print("go") end    --> go
print(count > 5)                                --> false
```

* "0 is false" does not exist here: `if count then` is an error, write `if count ~= 0 then`.

See also: `true`, `and`, `if`

### `byte`

A whole number from 0 to 255, in one byte: the fastest type. Counters, coordinates, colours and characters fit in it.

```lua
byte b = 250
b += 10
print(b)            --> 4
```

* Arithmetic wraps around: 255 + 1 is 0, 0 - 1 is 255. No error is reported.
* `while i >= 0` never ends with a `byte`, as it is always true. Use a `for` loop, or `sbyte`.

See also: `sbyte`, `word`

### `sbyte`

A whole number with a sign from -128 to 127, in one byte. Good for speeds and directions.

```lua
sbyte dx = -2
byte x = 10
x += dx
print(x)            --> 8
```

See also: `byte`, `sword`

### `word`

A whole number from 0 to 65535, in two bytes. Scores, addresses, sizes and frame counts.

```lua
byte a = 200
byte b = 100
word sum = a + b
print(sum)          --> 300
```

* The type that receives the result decides in how many bits it is calculated: the sum above is calculated in 16 bits although `a` and `b` are bytes.

See also: `byte`, `sword`, `long`

### `sword`

A whole number with a sign from -32768 to 32767, in two bytes. Use it for coordinates that may be off the screen: pictures and round shapes are clipped at the edges.

```lua
sword x = 5
x -= 20
print(x)            --> -15
```

See also: `sbyte`, `word`, `long`

### `long`

A whole number with a sign from -2147483648 to 2147483647, in four bytes. Big scores and big products.

```lua
long score = 0
byte level = 3
score += long(level) * 25000
print(score)                --> 75000
long f = 1
for i = 2, 12 do f *= i end
print(f)                    --> 479001600
```

* Widen **before** multiplying: `long(level) * 25000`.
* All operators work on it. It is slower than 16 bits, above all `*`, `/` and `%`.
* A `for` loop counts in `long` when one of its bounds is a `long`, or a constant too big for a `word`.

See also: `word`, `fixed16`

### `fixed`

A number with a fraction: 8 bits before the point and 8 bits after it, -128 to 127.996. The type for smooth movement, speeds and gravity; adding two of them is as fast as adding two words.

```lua
fixed y = 10
fixed vy = 0
for i = 1, 4 do
    vy += 0.25              -- gravity
    y += vy
end
print(y, round(y))          --> 12.5 13
```

* Values are stored in steps of 1/256, so `0.1` is really 0.1016.
* A whole **constant** may stand beside it: `f + 1`. A whole **variable** must be converted, `f + fixed(n)`, except in `fixed * n`, `n * fixed` and `fixed / n`.
* To a whole number: `sword(f)` and `byte(f)` round down, `round(f)` to the nearest.
* `print` shows up to two decimals.
* 127.996 is the largest value, so a screen coordinate up to 255 does not fit: use `fixed16` for it.

See also: `fixed16`, `round`, `sin`

### `fixed16`

A number with a fraction in four bytes: 16 bits before the point and 16 bits after it. For exact positions on the whole screen.

```lua
fixed16 x = 300
x += 0.25
x += 0.25
print(x, sword(x))          --> 300.5 300
```

* It has `+ - * / %` and comparisons. `fixed` widens to it by itself; whole variables need `fixed16(n)`.
* `print` shows up to four decimals.

See also: `fixed`, `long`

### `string`

A text of up to 64 characters. `..` joins texts and numbers.

```lua
string name = "Ann"
string s = "Hi " .. name .. ", " .. 3 .. " lives"
print(s)                    --> Hi Ann, 3 lives
print(len(s))               --> 15
```

* It takes 65 bytes: the length, then the characters. There is no heap and no garbage collector.
* A longer result is cut at 64 characters; this is not an error.
* Constants and texts between quotes may have 255 characters.
* `=` copies the text. As a parameter of a function a string is passed by reference: the function can change the caller's variable.
* `==`, `<` and the others compare in the order of the character codes.

See also: `len`, `sub`, `find`, `val`, `str`
