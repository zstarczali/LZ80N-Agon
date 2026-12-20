## The frame interrupt

Code that runs in every frame, beside the main program.

### `interrupt`, `frame`

`interrupt frame` runs in every frame, 60 times a second.

```lua
word ticks = 0
interrupt frame
    ticks += 1
end
pause(5)
print(ticks >= 4)               --> true
```

* Keep it short: the main program stands still meanwhile.
* Do not print or draw in it.
* A function called from a handler cannot be called from the main program too, as its variables have fixed places: the compiler reports it. Copy the function under another name.
* A variable bigger than a byte may change while the main program reads it: read it twice, or keep the counter in a `byte`.

See also: `vsync`, `frames`
