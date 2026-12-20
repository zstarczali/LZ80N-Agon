## Functions

Parts of a program with a name, parameters and a result.

### `function`

`function name(type a, type b) -> type` declares a function. Without `->` it gives no result.

```lua
function area(byte w, byte h) -> word
    return w * h
end

function stars(byte n)
    for i = 1, n do write("*") end
    print("")
end

print(area(20, 30))         --> 600
stars(5)                    --> *****
```

* Declared at the top level only. It may be called from places above its declaration.
* Numbers and `bool` are passed **by value**: the function has a copy. Strings, structs and classes are passed **by reference**: the function works on the caller's variable and can change it.
* The result can be a number, a `bool`, a `string` or a struct.
* An array cannot be a parameter: make it global, or pass `addr(...)`.

See also: `return`, `struct`, `interrupt`

### `return`

Leaves the function, with its result when it has one.

```lua
function sign(sword n) -> sbyte
    if n < 0 then return -1 end
    if n > 0 then return 1 end
    return 0
end
print(sign(-300), sign(0), sign(7))     --> -1 0 1
```

* A function with `->` should return a value on every path.

See also: `function`, `break`

### Recursion

A function may call itself, directly or through another one.

```lua
function fact(word n) -> word
    if n <= 1 then return 1 end
    return n * fact(n - 1)
end
print(fact(8))              --> 40320
```

* Parameters and local variables have fixed places in memory, which makes ordinary calls fast. Only a recursive call saves them on the stack, so it costs more when the function has many of them: keep big local arrays out of it.
* Too deep recursion stops the program with "stack overflow".
* A function cannot be used both by the main program and by an `interrupt` handler.

See also: `interrupt`

### `asm`

Puts assembly lines into the program, up to `end`.

```lua
function quick_wait()
    asm
        ld b,200
.loop:  djnz .loop
    end
end
quick_wait()
print("done")               --> done
```

* The compiler keeps nothing in the registers between statements: use `AF BC DE HL IX IY` freely.
* Keep the stack balanced, and do not change the interrupt mode.
* A global variable `score` is the label `g_score`, the parameter `n` of the function `f` is `p_f_n`.
* Labels: local ones (`.loop`) or names used nowhere else.
* The code runs in ADL mode, `MB` = `$04`: `ld a,(g_score)` gets the `.SIS` suffix by itself; write `.lil` for a 24-bit address. Do not change `MB`.
* MOS is reached with `rst.lis $08`, the screen with `rst.lis $10`.

See also: `addr`, `memory`
