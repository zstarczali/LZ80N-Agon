## Error messages

What the compiler means, and what to do. `...` stands for names and numbers of your program.

### The program text

| Message | What to do |
|---------|------------|
| unexpected end of file (missing `end`?) | a block is not closed. Edit -> Format code shows where the indents go wrong |
| expected ..., found ... | something is missing just before this place: often `then`, `do`, `)` or a name |
| expected expression, found ... | a value is missing after an operator, `=` or `(` |
| expression statement must be a function call | a value alone does nothing: assign it, or call a function with `()` |
| unterminated string literal | the closing `"` is missing in the line |
| unexpected character ... | the language has no such sign: `;`, `!` alone, `?` |
| functions and interrupts can only be declared at top level | an `end` is missing above the function |
| `break` outside a loop | `break` belongs into a `while` or `for` |

### Names

| Message | What to do |
|---------|------------|
| undefined variable ... | it is misspelled, or local to another block or function |
| undefined function ... | it is misspelled, or the file with it is not included |
| ... is a reserved name | a keyword or a library has this name: choose another one |
| ... is already defined | two things have the same name; functions, types and globals share theirs |
| ... expects ... argument(s) | the number of values in the brackets is wrong: look the function up here |
| no field ..., no method ... | the struct or class does not have it |

### Types

| Message | What to do |
|---------|------------|
| condition must be `bool` | write a comparison: `if n ~= 0 then` |
| cannot implicitly narrow `word` to `byte` | say it: `b = byte(w)`, or make the variable a `word` |
| constant ... does not fit in ... | the number is too big for the type |
| expected `fixed`, found ... | convert the whole number: `fixed(n)` |
| expected a string, found ... | convert it: `str(n)`, or join it with `..` |
| cannot compare a string with a number | `val(s) == 5` or `s == "5"` |
| cannot assign to a whole array | copy it with a loop or `dma_copy` |
| array size must be a compile-time constant | use a number or a `const`, not a variable |
| index ... out of bounds | the last element is the size - 1 |

### Functions and interrupts

| Message | What to do |
|---------|------------|
| this function returns no value | it was used as a value: add `-> type` and `return` |
| ... is called both from the main program and from ... | give the interrupt a function of its own |
| `far` arrays are declared at the top level | move the declaration out of the function |

### Size

| Message | What to do |
|---------|------------|
| the data segment does not fit | move big arrays and strings into `far` arrays |
| too many symbols, too many syntax tree nodes | the program is too big for the compiler on this machine; `lz80nc` on a PC takes it |

### While the program runs

| Message | What to do |
|---------|------------|
| stack overflow (recursion too deep) | a function calls itself without end, or has too many local variables |

* A program that behaves strangely often writes past the end of an array: indexes are not checked while it runs. Print the index, or limit it with `min`.
* A loop that never ends: `while i >= 0` with a `byte`, or a counter that is too small for its limit.

See also: `bool`, `byte`, `function`
