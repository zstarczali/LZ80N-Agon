## Memory

Reading and writing addresses, and copying blocks.

### `memory[address]`

One byte of the memory.

```lua
byte t[] = {10, 20, 30}
word a = addr(t)
memory[a + 1] = 99
print(memory[a], t[1])          --> 10 99
```

* The address is 16 bits, inside the data segment (`$040000` to `$04FFFF`): variables, arrays and strings are there.
* Writing to a wrong address can stop the program.

See also: `addr`, `dma_copy`, `far`

### `addr(x) -> word`

Where a variable, an array, an element or a field is in the memory.

```lua
word scores[4]
print(addr(scores[2]) - addr(scores[0]))    --> 4
```

* A string starts with its length: the characters are from `addr(s) + 1` on.
* Not for `far` arrays and constants.

See also: `memory`, `file_write`

### `dma_copy(src, dst, len)`

Copies `len` bytes from the address `src` to `dst`, much faster than a loop.

```lua
byte level[] = {1, 2, 3, 4}
byte backup[4]
dma_copy(addr(level), addr(backup), 4)
print(backup[3])                --> 4
```

* For an array of words `len` is twice the number of elements.

See also: `dma_fill`, `addr`

### `dma_fill(dst, len, value)`

Fills `len` bytes from the address `dst` on with one value.

```lua
byte map[768]
dma_fill(addr(map), 768, 7)
print(map[0], map[767])         --> 7 7
```

See also: `dma_copy`

### `nextreg`, `port`

Reserved names that do nothing on the Agon: they belong to the ZX Spectrum Next. Use `asm` for the Agon's hardware.

See also: `asm`

### `copper_begin`, `copper_wait`, `copper_move`, `copper_start`, `copper_stop`

Names reserved for the ZX Spectrum Next, not available on the Agon.
