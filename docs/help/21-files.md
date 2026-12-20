## Files

Reading and writing files on the SD card.

### `file_open(name, mode) -> byte`

Opens a file and gives a number for it (a handle), which the other functions need.

| Mode | Meaning |
|------|---------|
| `FILE_READ` | read a file that exists |
| `FILE_WRITE` | make a new file, or empty the old one |
| `FILE_APPEND` | write at the end of the file |

```lua
byte h = file_open("hello.txt", FILE_WRITE)
if h ~= FILE_ERROR then
    string text = "Hello" .. chr(10)
    file_write(h, addr(text) + 1, len(text))
    file_close(h)
end
print(file_exists("hello.txt"))     --> true
```

* `FILE_ERROR` means that it could not be opened: `file_status` says why.
* Close every file: few can be open at the same time.
* The name may contain folders: `levels/1.dat`.

See also: `file_close`, `file_read`, `file_write`, `file_status`

### `file_close(h)`

Closes a file or a folder. What was written is safe only after this.

See also: `file_open`, `file_opendir`

### `file_read(h, address, count) -> word`

Reads up to `count` bytes into the memory at `address`, and gives how many were read: 0 at the end of the file.

```lua
byte map[100]
byte h = file_open("level.dat", FILE_READ)
if h ~= FILE_ERROR then
    word n = file_read(h, addr(map), 100)
    file_close(h)
    print(n, "bytes")
else
    print("no file")                --> no file
end
```

* Give the size of the array, never more: it would overwrite other variables.
* For a `far` array read pieces into an ordinary one and copy them.

See also: `file_getc`, `addr`, `file_open`

### `file_write(h, address, count) -> word`

Writes `count` bytes from the memory at `address`, and gives how many were written.

```lua
word best[] = {900, 500, 100}
byte h = file_open("best.dat", FILE_WRITE)
if h ~= FILE_ERROR then
    file_write(h, addr(best), 6)        -- 3 words are 6 bytes
    print(file_size(h))                 --> 6
    file_close(h)
end
```

* For a string write from `addr(s) + 1`, `len(s)` bytes: the first byte is its length.

See also: `file_read`, `addr`, `file_open`

### `file_getc(h) -> word`

The next byte of the file, or `FILE_EOF` at the end. The easy way to read text.

```lua
word lines = 0
byte h = file_open("notes.txt", FILE_READ)
if h ~= FILE_ERROR then
    word c = file_getc(h)
    while c ~= FILE_EOF do
        if c == 10 then lines += 1 end
        c = file_getc(h)
    end
    file_close(h)
end
print(lines)                        --> 0
```

* The result is a `word`: keep it in one, or the end of the file is not recognised.

See also: `file_read`, `chr`

### `file_seek(h, pos)`, `file_pos(h) -> long`, `file_size(h) -> long`

Go to the byte `pos` of the file; where we are; how long the file is.

```lua
byte b[4]
byte h = file_open("ten.dat", FILE_WRITE)
file_write(h, addr(b), 4)
file_close(h)
h = file_open("ten.dat", FILE_READ)
file_seek(h, 3)
print(file_pos(h), file_size(h))    --> 3 4
file_close(h)
```

See also: `file_read`

### `file_exists(name) -> bool`, `file_delete(name) -> bool`

Is there such a file; delete it.

```lua
if file_exists("old.dat") then file_delete("old.dat") end
print(file_exists("old.dat"))       --> false
```

See also: `file_open`

### `file_opendir(path) -> byte`, `file_readdir(h, address) -> bool`

Lists a folder: `file_opendir` opens it (`"."` is the one we are in), every `file_readdir` gives the next name into a buffer of 280 bytes, and `false` at the end.

```lua
byte e[280]
byte d = file_opendir(".")
while d ~= FILE_ERROR and file_readdir(d, addr(e)) do
    word i = 1
    while e[i] ~= 0 do
        write(chr(e[i]))
        i += 1
    end
    if e[0] & 16 ~= 0 then write("/") end       -- a folder
    print("")
end
if d ~= FILE_ERROR then file_close(d) end
```

* The buffer: the attributes, the name ending with 0, then the time and date (4 bytes) and the size (4 bytes).

See also: `file_open`, `file_exists`

### `file_exec(command) -> bool`

Runs a command of MOS, as typed at its prompt.

```
file_exec("cd games")
```

See also: `file_run`

### `file_run(name) -> bool`

Starts another program in place of this one, and does not come back. `false` when there is no such file.

```
if not file_run("part2.bin") then print("part2.bin is missing") end
```

See also: `file_exec`

### `file_status`

A variable: the error code of the last file function, 0 when it went well.

```lua
byte h = file_open("nothing.dat", FILE_READ)
print(h == FILE_ERROR, file_status ~= 0)    --> true true
```

See also: `file_open`

### File constants

| Name | Value |
|------|-------|
| `FILE_READ` | mode: read |
| `FILE_WRITE` | mode: a new or emptied file |
| `FILE_APPEND` | mode: write at the end |
| `FILE_ERROR` | 255: `file_open` or `file_opendir` failed |
| `FILE_EOF` | 65535: `file_getc` at the end |

See also: `file_open`, `file_getc`
