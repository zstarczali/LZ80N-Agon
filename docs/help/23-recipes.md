## Recipes

Small complete programs to start from: copy them, run them, change them.

### The frame of a game

```lua
word score = 0
byte lives = 3

function title()
    cls()
    at(10, 14)
    ink(BRIGHT_YELLOW)
    write("MY GAME")
    at(14, 11)
    ink(WHITE)
    write("Press a key")
    wait_key()
    seed(frames())
end

function game()
    score = 0
    lives = 3
    cls()
    while lives > 0 do
        vsync()
        -- input, movement, collisions, drawing
        score += 1
        if key(KEY_Q) then lives -= 1 end
        at(0, 0)
        write("SCORE ", score, "  LIVES ", lives, " ")
    end
end

while true do
    title()
    game()
end
```

See also: `vsync`, `key`

### A ball that bounces

```lua
fixed16 x = 40
fixed16 y = 30
fixed16 vx = 1.5
fixed16 vy = 0
while not key(KEY_SPACE) do
    vy += 0.15                          -- gravity
    x += vx
    y += vy
    if x < 8 or x > 247 then vx = -vx end
    if y > 180 then
        y = 180
        vy = vy * -0.9                  -- it loses a little
    end
    layer2_clear(0)
    fill_circle(sword(x), sword(y), 8, rgb(7, 3, 0))
    layer2_flip()
end
```

See also: `fixed16`, `layer2_flip`

### A player and a shot, with sprites

```lua
asset sheet = "assets/sprites.png"
sprite_load(0, sheet)
sprites_visible(true, false)
word x = 150
word sy = 0                             -- 0: no shot
sprite[0].show(0)
while not key(KEY_Q) do
    vsync()
    byte j = kempston()
    if (key(KEY_O) or j & JOY_LEFT ~= 0) and x > 34 then x -= 2 end
    if (key(KEY_P) or j & JOY_RIGHT ~= 0) and x < 270 then x += 2 end
    sprite[0].position(x, 200)
    if sy == 0 and (key(KEY_SPACE) or j & JOY_FIRE ~= 0) then
        sy = 190
        sprite[1].position(x, sy)
        sprite[1].show(1)
        beep(6, 70, 4)
    end
    if sy > 0 then
        sy -= 5
        if sy < 32 then
            sy = 0
            sprite[1].hide()
        else
            sprite[1].position(sprite[1].x, sy)
        end
    end
end
```

See also: `sprite`, `kempston`

### Do two rectangles touch?

For a hit area smaller than the sprite, or of any size.

```lua
function hit(sword ax, sword ay, byte aw, byte ah, sword bx, sword by, byte bw, byte bh) -> bool
    return ax < bx + bw and bx < ax + aw and ay < by + bh and by < ay + ah
end
print(hit(10, 10, 8, 8, 15, 12, 8, 8), hit(10, 10, 8, 8, 30, 12, 8, 8))     --> true false
```

See also: `overlaps`

### A map of tiles

```lua
asset tiles = image("assets/tiles.png")
const PER_ROW = image_width(tiles) / 16
byte map[][8] = {
    {1, 1, 1, 1, 1, 1, 1, 1},
    {1, 0, 0, 0, 0, 2, 0, 1},
    {1, 0, 2, 0, 0, 0, 0, 1},
    {1, 1, 1, 1, 1, 1, 1, 1}}

for row = 0, 3 do
    for col = 0, 7 do
        byte n = map[row][col]
        draw_image_part(tiles, sword(col) * 16, sword(row) * 16,
                        word(n % PER_ROW) * 16, word(n / PER_ROW) * 16, 16, 16)
    end
end

function solid(word x, word y) -> bool          -- is there a wall at a pixel?
    return map[y / 16][x / 16] == 1
end
print(solid(5, 5), solid(40, 24))               --> true false
```

See also: `draw_image_part`

### A menu

```lua
string items[] = {"Start", "Options", "Quit"}

function menu() -> byte
    byte sel = 0
    cls()
    while true do
        for i = 0, 2 do
            at(8 + i * 2, 15)
            if i == sel then ink(BRIGHT_YELLOW) else ink(WHITE) end
            if i == sel then write("> ") else write("  ") end
            write(items[i])
        end
        wait_key()
        if key(KEY_Q) and sel > 0 then sel -= 1 end
        if key(KEY_A) and sel < 2 then sel += 1 end
        if key(KEY_ENTER) then return sel end
    end
    return 0
end
byte choice = menu()
```

See also: `wait_key`, `ink`

### A text that scrolls through a line

```lua
const TEXT = "          WELCOME TO LZ80N ... PRESS SPACE TO STOP ...          "
byte p = 0
while not key(KEY_SPACE) do
    pause(6)
    at(12, 15)
    write(sub(TEXT, p, 10))
    p += 1
    if p + 10 > len(TEXT) then p = 0 end
end
```

See also: `sub`, `pause`

### The best score in a file

```lua
word best = 0

function load_best()
    byte h = file_open("best.dat", FILE_READ)
    if h ~= FILE_ERROR then
        file_read(h, addr(best), 2)
        file_close(h)
    end
end

function save_best(word score)
    if score <= best then return end
    best = score
    byte h = file_open("best.dat", FILE_WRITE)
    if h ~= FILE_ERROR then
        file_write(h, addr(best), 2)
        file_close(h)
    end
end

save_best(1200)
best = 0
load_best()
print(best)                     --> 1200
```

See also: `file_open`, `addr`

### A clock that counts down

```lua
const SECOND = 60
byte left_s = 3
word last = frames()
while left_s > 0 do
    vsync()
    if frames() - last >= SECOND then
        last += SECOND
        left_s -= 1
        at(0, 0)
        write("TIME ", left_s, " ")
    end
end
```

See also: `frames`

### Stars

```lua
const N = 30
struct Star
    byte x
    byte y
    byte speed
end
Star stars[N]
for i = 0, N - 1 do
    stars[i] = {byte(random(256)), byte(random(192)), byte(random(3)) + 1}
end
layer2_clear(0)
while not key(KEY_SPACE) do
    vsync()
    for i = 0, N - 1 do
        plot(stars[i].x, stars[i].y, 0)
        stars[i].x -= stars[i].speed        -- a byte wraps around by itself
        plot(stars[i].x, stars[i].y, rgb(stars[i].speed * 2, stars[i].speed * 2, stars[i].speed))
    end
end
```

See also: `plot`, `random`, `struct`
