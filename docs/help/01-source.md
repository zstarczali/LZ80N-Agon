## Source text

Comments, numbers, texts, names and programs in several files.

### Comments

`--` starts a comment that ends with the line. `--[[` starts one that ends at `]]`, any number of lines later.

```lua
-- the whole line is a comment
byte lives = 3      -- or the end of it
--[[ several
     lines ]]
print(lives)        --> 3
```

* The compiler finds out which libraries a program needs from the words in its text, **comments included**. The word `sprite` in a comment brings the sprite library in, and the program gets bigger.

### Layout

Line ends and indentation do not matter, and there is no `;` between statements. A block ends with `end`. Edit -> Format code in the IDE indents a program by its blocks.

```lua
byte x = 12
if x > 10 then x = 0 end
print(x)            --> 0
```

### Numbers

| Form | Examples |
|------|----------|
| decimal | `42`, `65_535` |
| hexadecimal | `0x7F`, `$7F` |
| binary | `0b1010_0001` |
| with a fraction | `1.5`, `-0.25` |
| character code | `'A'`, `'\n'` |

`_` may separate digits. A whole number has no type of its own: it takes the type of the place where it is used, and must fit there. A number with a fraction is a `fixed` (or a `fixed16` when it is too big for one).

```lua
word a = $1000 + 0b11
byte c = 'A' + 1
print(a, c, chr(c))         --> 4099 66 B
```

See also: `fixed`, `byte`, `asc`

### Texts

A text stands between double quotes, at most 255 characters. A character constant stands between single quotes and is a number, its ASCII code.

| Escape | Means |
|--------|-------|
| `\n` | new line (10) |
| `\t` | tab (9) |
| `\\` | a backslash |
| `\"` | a double quote (in a text) |
| `\'` | a single quote (in a character constant) |
| `\0` | the code 0 |

```lua
print("He said \"go\"")     --> He said "go"
```

See also: `string`, `chr`

### Names

Letters, digits and `_`, not starting with a digit. Upper and lower case are different: `score` and `Score` are two names. The name of a struct or a class starts with a **capital letter**.

* Functions, types and global variables share one set of names, so a variable cannot have the name of a function.
* Keywords, type names, built-in functions and the names of the standard libraries are reserved, in every program: the error is "is a reserved name". Names starting with `snd_` and `l2_` are reserved too.
* Fields and methods of a struct or class may have any name except keywords.

### `include`

`include "file"` puts another source file into the program, at the top level of the file.

```
include "lib/screen.lz80n"
include "lib/enemies.lz80n"

title("My game")        -- a function of lib/screen.lz80n
```

* The path is relative to the file with the `include`.
* A file is included once; a second `include` of it is skipped, so files can include what they need themselves.
* The file may contain anything a program can. Its statements run where the `include` stands.
* Everything is one program with one set of names. An error in an included file opens that file in the IDE.
* `examples/modules.lz80n` is a program in three files.

See also: `asset`, `function`
### `TARGET_AGON`, `TARGET_NEXT`

Constants that name the machine the program is compiled for: here `TARGET_AGON` is 1 and `TARGET_NEXT` is 0. An `if` whose condition is known when compiling leaves the other branch out.

```lua
if TARGET_AGON == 1 then
    print("Agon")               --> Agon
else
    print("Next")
end
```

See also: `if`, `const`
