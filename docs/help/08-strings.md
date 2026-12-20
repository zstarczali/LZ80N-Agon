## String functions

Cutting, searching and converting texts. Positions start at 0.

### `len(s) -> byte`

The number of characters in a text.

```lua
string s = "agon"
print(len(s), len(""))      --> 4 0
```

* It is the first byte of the variable, so it costs almost nothing.

See also: `asc`, `sub`

### `sub(s, from, count) -> string`

A part of a text: `count` characters starting at position `from`.

| Parameter | Meaning |
|-----------|---------|
| `s` | the text |
| `from` | the first character, 0 is the start |
| `count` | how many characters |

```lua
string s = "score 1200"
print(sub(s, 0, 5))         --> score
print(sub(s, 6, 99))        --> 1200
print(sub(s, len(s) - 2, 2))    --> 00
```

* It stops at the end of `s`. From past the end the result is `""`.

See also: `find`, `asc`, `len`

### `find(s, t) -> byte`

The position where `t` first appears in `s`, or `NOT_FOUND` (255).

```lua
string s = "name=Bob"
byte eq = find(s, "=")
if eq ~= NOT_FOUND then
    print(eq, sub(s, eq + 1, 64))       --> 4 Bob
end
print(find(s, "x") == NOT_FOUND)        --> true
```

* Capital and small letters are different: search in `lower(s)` to ignore that.
* 0 means found at the start: do not test for `~= 0`.

See also: `sub`, `lower`, `asc`

### `val(s) -> sword`

The number at the start of a text.

```lua
print(val("-45"), val("7up"), val(""))      --> -45 7 0
```

* It reads an optional minus sign and decimal digits, and stops at the first other character. A text without a number gives 0.
* The result is a `sword`: up to 32767.

See also: `str`, `asc`

### `str(x) -> string`

A number, a `fixed` or a `bool` as text, as `print` would show it.

```lua
string s = str(42)
print(len(s), str(1.5), str(true))          --> 2 1.5 true
```

* `..` converts by itself: `"n=" .. 5`.

To show a number with zeros in front:

```lua
function zeros(word n, byte width) -> string
    string s = str(n)
    while len(s) < width do s = "0" .. s end
    return s
end
print(zeros(75, 6))         --> 000075
```

See also: `val`, `print`, `chr`

### `asc(s, i) -> byte`

The code of the character at position `i`.

```lua
string s = "AbC"
byte capitals = 0
byte i = 0
while i < len(s) do
    byte c = asc(s, i)
    if c >= 'A' and c <= 'Z' then capitals += 1 end
    i += 1
end
print(asc(s, 0), capitals)      --> 65 2
```

* Outside the text it gives 0.

See also: `chr`, `len`

### `chr(c) -> string`

A text of one character, from its code.

```lua
string s = ""
for c = 'a', 'e' do s = s .. chr(c) end
print(s)                        --> abcde
```

* `chr(10)` is a line end: useful when writing a file.

See also: `asc`, `file_write`

### `upper(s) -> string`, `lower(s) -> string`

A copy of the text in capital or in small letters.

```lua
string answer = "Yes"
print(upper(answer), lower(answer) == "yes")    --> YES true
```

* Only the letters A to Z change.

See also: `find`, `asc`

### String constants

| Name | Value |
|------|-------|
| `NOT_FOUND` | 255, the result of `find` when the text is not there |
