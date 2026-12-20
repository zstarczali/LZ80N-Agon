## Operators

Arithmetic, bits, comparisons, and which one is calculated first.

### Order

From the one calculated last to the one calculated first:

| Order | Operators |
|-------|-----------|
| 1 (last) | `or` |
| 2 | `and` |
| 3 | `==`  `~=`  `!=`  `<`  `<=`  `>`  `>=` |
| 4 | `\|` |
| 5 | `~` (exclusive or) |
| 6 | `&` |
| 7 | `<<`  `>>` |
| 8 | `..` |
| 9 | `+`  `-` |
| 10 | `*`  `/`  `%` |
| 11 (first) | `-x`  `not`  `~x` |

```lua
print(2 + 3 * 4, (2 + 3) * 4)       --> 14 20
byte j = 0b10010
if j & 0b10 ~= 0 then print("bit 1") end    --> bit 1
```

* `&` binds tighter than `~=` (not as in C), so `j & 2 ~= 0` needs no brackets.

### Arithmetic

| Operator | Result |
|----------|--------|
| `a + b`, `a - b`, `a * b` | sum, difference, product |
| `a / b` | quotient; of whole numbers rounded toward zero |
| `a % b` | remainder, with the sign of `a` |
| `-a` | the negative |

```lua
sword n = -17
print(n / 5, n % 5)                 --> -3 -2
byte a = 200
word w = a * 2                      -- calculated in 16 bits
byte b = a * 2                      -- calculated in 8 bits
print(w, b)                         --> 400 144
```

* The **destination** decides the width: the type of the variable, parameter or result the value goes into. Results that do not fit wrap around.
* `print(a * 2)` has no destination and calculates in the type of `a`. Write `print(word(a) * 2)`.
* The operation is signed when one side or the destination is signed.
* Dividing by the constant 0 is an error when compiling; at run time `x / 0` gives the largest value of an unsigned type.
* Multiplying and dividing by a constant is cheap. Dividing by a variable is the slowest basic operation.

See also: `long`, `fixed`, `abs`

### Bits

| Operator | Result |
|----------|--------|
| `a & b` | and: the bits set in both |
| `a \| b` | or: the bits set in one or both |
| `a ~ b` | exclusive or: the bits set in only one |
| `~a` | all bits turned over |
| `a << n` | shifted left: times 2, `n` times |
| `a >> n` | shifted right: divided by 2, `n` times |

```lua
byte flags = 0
flags |= 0b0100             -- set bit 2
flags |= 0b0001             -- set bit 0
flags &= ~0b0001            -- clear bit 0
flags = flags ~ 0b1000      -- turn bit 3 over
print(flags, flags >> 2, 1 << 5)    --> 12 3 32
```

* `>>` keeps the sign of a signed number.
* They work on whole numbers, not on `fixed`.

See also: `byte`, `and`

### Comparisons

`==` equal, `~=` or `!=` not equal, `<`, `<=`, `>`, `>=`. The result is a `bool`.

```lua
byte hp = 7
bool low = hp < 10
print(low, "abc" < "abd", hp ~= 7)      --> true true false
```

* Strings are compared by their character codes: capital letters come before small ones.
* A string and a number cannot be compared: convert one with `val` or `str`.

See also: `bool`, `val`

### `and`, `or`, `not`

Join conditions. The right side of `and` and `or` is calculated only when the left side has not decided the result yet.

```lua
byte n = 0
if n ~= 0 and 100 / n > 5 then print("big") else print("no") end    --> no
print(not (n == 0 or n > 9))            --> false
```

* They work on `bool` values only. For the bits of numbers use `&`, `|` and `~`.

See also: `bool`, `if`

### Assignment

`x = value`, and the short forms `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `<<=`, `>>=`: `x += 2` means `x = x + 2`.

```lua
word x = 10
x += 5
x *= 2
x >>= 1
print(x)                    --> 15
```

* An assignment is a statement, not a value: `if x = 1` is an error, and so is `a = b = 0`.
* The target may be an element or a field: `map[i] += 1`, `p.x -= 2`.

### Joining texts

`a .. b` joins two texts. A number, a `fixed` or a `bool` on either side becomes text.

```lua
byte level = 4
string s = "Level " .. level .. "/" .. 10
print(s)                    --> Level 4/10
```

* `+` and `*` are calculated before `..`, so `"n=" .. a + 1` shows the sum.
* Put a space between a number and the dots: `1 .. "a"`.

See also: `string`, `str`
