# LZ80N programozói kézikönyv

> A Lua egyszerűsége. Az eZ80 ereje.

Az LZ80N statikusan típusos, Lua ihlette programozási nyelv az **Agon
Light** és az **Agon Console8** számára. Az `lz80nc` fordító az LZ80N
forráskódot natív eZ80 gépi kódra fordítja, és MOS-programot (`.bin`) ír,
amely közvetlenül fut az Agonon vagy emulátorban. Nincs interpreter, nincs
virtuális gép és nincs szemétgyűjtő: amit leírsz, az eZ80 utasításokká
válik.

Ez a kézikönyv a nyelvet és a könyvtárait az 1.10.2-es verzió állapota szerint
írja le (lásd [`CHANGELOG.md`](../CHANGELOG.md)). Az angol változat: [`manual-en.md`](manual-en.md). A tömör műszaki
specifikáció: [`spec.md`](spec.md).

**Újdonságok az 1.10.0-ban:**

* összetett sprite-ok: `compose` és `attach` (16.2)
* a második joystick, `kempston(1)`, és a második gomb, `JOY_FIRE2` (12)
* egy könyvtári modul csak akkor kerül a programba, ha az használja: a „sprite”
  szó egy megjegyzésben már nem növeli meg a programot

---

## Tartalom

1. [Első lépések](#1-első-lépések)
2. [Az első program](#2-az-első-program)
3. [A forráskód alapjai](#3-a-forráskód-alapjai)
4. [Típusok, változók és konstansok](#4-típusok-változók-és-konstansok)
5. [Kifejezések és operátorok](#5-kifejezések-és-operátorok)
6. [Vezérlési szerkezetek](#6-vezérlési-szerkezetek)
7. [Függvények](#7-függvények)
8. [Struktúrák és osztályok](#8-struktúrák-és-osztályok)
9. [Stringek](#9-stringek)
10. [Fixpontos számok és matematika](#10-fixpontos-számok-és-matematika)
11. [Szövegkiírás](#11-szövegkiírás)
12. [Bevitel: billentyűzet és joystick](#12-bevitel-billentyűzet-és-joystick)
13. [Idő és véletlenszámok](#13-idő-és-véletlenszámok)
14. [Grafika](#14-grafika)
15. [Paletták](#15-paletták)
16. [Sprite-ok és erőforrások](#16-sprite-ok-és-erőforrások)
17. [Hang és zene](#17-hang-és-zene)
18. [A képkocka-megszakítás](#18-a-képkocka-megszakítás)
19. [Memória, far tömbök és fájlok](#19-memória-far-tömbök-és-fájlok)
20. [Beépített assembly](#20-beépített-assembly)
21. [Gyors kód írása](#21-gyors-kód-írása)
22. [Hogyan fut egy program](#22-hogyan-fut-egy-program)
23. [Korlátok és tervek](#23-korlátok-és-tervek)
24. [Referenciatáblák](#24-referenciatáblák)
25. [A fordító és az IDE az Agonon](#25-a-fordító-és-az-ide-az-agonon)

---

## 1. Első lépések

### 1.1 Amire szükséged van

* **lz80nc**, a fordító. A generált kódot a beépített eZ80 assemblerével
  fordítja le, és megírja a MOS-programot. (Forrásból fordítás: lásd
  `README.md`.)
* Vagy a fordító és az IDE magán az Agonon (25. fejezet).
* Egy **Agon Light**, **Agon Light 2** vagy **Agon Console8** MOS 3-mal,
  vagy egy Agon-emulátor (például a Fab Agon Emulator).

A program az eZ80 ADL (24 bites) módjában fut, és a képernyőhöz, a
billentyűzethez, a hanghoz és a fájlokhoz a MOS-t és a VDP-t használja.

### 1.2 Egy program fordítása

```sh
lz80nc examples/hello.lz80n            # hello.asm és hello.bin
lz80nc game.lz80n -o build/game.bin    # a kimeneti fájl megadása
lz80nc game.lz80n -S                   # megáll az assembly (.asm) után
lz80nc game.lz80n -O0                  # peephole optimalizálás nélkül
lz80nc game.lz80n --sym                # szimbólumfájl (.sym) is
lz80nc --export-selfhost /path/lz80n   # a fordító és az IDE az Agonra (25)
```

A hibák formája `fájl:sor:oszlop: error: üzenet`. Az első szintaktikai
hibánál a fordító megáll; a többi hibát (típusok, nevek) egyszerre jelzi.

### 1.3 Futtatás

* **Agon**: másold a `.bin` fájlt az SD kártyára, majd a MOS promptnál
  `load hello.bin` és `run` (vagy tedd a `bin` mappába, és írd be a nevét).
* **Emulátor**: indítsd az emulátort úgy, hogy a `.bin` mappája legyen az
  SD kártyája, utána ugyanezek a parancsok.

Amikor a program véget ér, visszatér a MOS-hoz.

### 1.4 A projekt felépítése

```
compiler/      a Rust fordító (lexer, parser, kódgenerátor, futtatórendszer, assembler, tesztek)
docs/          ez a kézikönyv, a specifikáció, a tervezési dokumentum
examples/      futtatható példaprogramok (.lz80n) és erőforrásaik
benchmarks/    jellemző feladatok időmérése az Agonon
selfhost/      az LZ80N-ben írt fordító és IDE, az Agonra
```

---

## 2. Az első program

```lua
-- hello.lz80n
function square(byte x) -> word
    return x * x
end

ink(BRIGHT_YELLOW)
print("Hello, Agon!")
ink(WHITE)
for i = 1, 10 do
    print(i, square(i))
end
```

Néhány dolog, amit érdemes megfigyelni:

* Nincs `main` függvény. A legfelső szintű utasítások forrásbeli
  sorrendjükben alkotják a főprogramot. A függvények a fájlban bárhol
  deklarálhatók, a használatuk előtt vagy után is.
* Minden változónak van típusa (`byte`, `word` …). Az `i` ciklusváltozó a
  határokból kapja a típusát.
* Az `x * x` `word`-ként számolódik, mert a függvény `word`-öt ad vissza. Az
  eredmény nem vágódik le 8 bitre.
* A `print` a VDP-n keresztül ír a képernyőre, abban a képernyőmódban,
  amelyben a MOS éppen van.

Amikor a főprogram véget ér, a program visszatér a MOS-hoz, a képernyő
pedig úgy marad, ahogy volt.

---

## 3. A forráskód alapjai

### 3.1 Megjegyzések

```lua
-- egysoros megjegyzés
--[[ blokkmegjegyzés,
     több soron át ]]
```

### 3.2 Tördelés

Az újsorok és a behúzás nem számítanak. A blokkok `end`-del zárulnak. Az
utasítások közé nem kell elválasztó:

```lua
if x > 10 then x = 0 end
```

### 3.3 Literálok

| Literál | Példák | Típus |
|---------|--------|-------|
| decimális egész | `42`, `65_535` | egész konstans |
| hexadecimális | `0x7F`, `$7F` | egész konstans |
| bináris | `0b1010_0001` | egész konstans |
| tizedes tört | `1.5`, `0.25`, `-0.1` | `fixed` |
| karakter | `'A'`, `'\n'`, `'\''` | egész konstans (ASCII-kód) |
| string | `"Hello\n"` | string |
| logikai | `true`, `false` | `bool` |

A `_` jel tagolhatja a számjegyeket. A stringekben használható
escape-szekvenciák: `\n \t \\ \" \0`. A karakterliterálokban: `\n \t \\ \' \0`.
Egy string literál legfeljebb 255 karakter lehet.

### 3.4 Nevek

A nevek betűkből, számjegyekből és `_` jelből állnak, és nem kezdődhetnek
számjeggyel. A típusnevek (struktúrák és osztályok) nagybetűvel kezdődnek. A
kis- és nagybetű különbözik: a `score` és a `Score` két külön név.

### 3.5 Foglalt szavak

Az alábbi nevek nem használhatók változó, konstans, függvény, paraméter,
ciklusváltozó, típus vagy erőforrás (asset) neveként. A fordító ilyenkor ezt
jelzi: `` `név` is a reserved name ``.

**Kulcsszavak**

`and` `or` `not` `if` `then` `elseif` `else` `end` `while` `do` `for`
`function` `return` `break` `const` `var` `true` `false` `asm` `struct`
`class` `asset` `interrupt` `far` `include`

**Típusnevek és a `self`**

`bool` `byte` `sbyte` `word` `sword` `fixed` `long` `fixed16` `string`, valamint a `self` (az
objektum a metóduson belül).

**Beépített függvények** (a fordító valósítja meg őket)

`print` `write` `at` `ink` `cls` `border` `vsync` `pause` `frames` `key` `kempston` `any_key` `wait_key` `cpu_speed` `random` `seed` `memory` `addr` `dma_copy` `dma_fill` `plot` `point` `hline` `layer2_clear` `layer2_flip` `sprite_load` `sprite_picture` `ay_write` `note_period` `abs` `min` `max` `clamp` `sqrt` `sin` `cos` `atan2` `round` `len` `sub` `find` `val` `asc` `chr` `str` `upper` `lower` `draw_image` `draw_image_part` `image_width` `image_height` `layer2_mode` `layer2_width` `layer2_height` `sample_play` `sample_loop` `sample_stop` `sample_playing` `music_play` `music_once` `music_stop` `music_playing` `nextreg` `port`

(A `nextreg` és a `port` csak foglalt név: az Agonon nem használható.)

**A szabványos könyvtár nevei** (LZ80N-ben írt függvények, típusok és
konstansok). **Minden** programban foglaltak, akkor is, ha a program nem
használja az adott modult, így egy név jelentése sosem változik meg attól,
hogy a program elkezdi használni a modult:

| Modul | Nevek |
|-------|-------|
| sprite | `Sprite` `sprite` `sprites_visible` `sprites_hardware` `sprite_collision` |
| grafika | `layer2_visible` `rgb` `vline` `line` `rect` `fill_rect` `circle` `fill_circle` `ellipse` `fill_ellipse` `triangle` `fill_triangle` `layer2_scroll` `band_scroll` `vdu_batch` `vdu_flush` `vdp_sync` `TRANSPARENT` `L2_256` `L2_320` `L2_640` `L2_200` |
| paletta | `palette` `palette9` `palette_select` `rgb9` `PAL_LAYER2` `PAL_SPRITES` `PAL_TEXT` (és a többi `PAL_` név) |
| hang | `sound_reset` `sound_mix` `tone` `noise` `volume` `sound_off` `beep` `play` `play_loop` `playing` `sound_tick` `sound_wave` |
| fájl | a `file_` és `FILE_` kezdetű nevek |
| copper | `copper_begin` `copper_wait` `copper_move` `copper_start` `copper_stop` (foglalt, az Agonon nincs ilyen) |

A **`snd_`** kezdetű nevek a hangmodul belső változóinak és függvényeinek,
az **`l2_`** kezdetűek a grafikus modul segédfüggvényeinek vannak fenntartva.

**Beépített konstansok** (már léteznek, ezért globálisként újra
deklarálni hiba):
`BLACK` … `WHITE`, `BRIGHT_BLACK` … `BRIGHT_WHITE`, `KEY_…`, `JOY_…`,
`NOT_FOUND`, `MHZ_3` `MHZ_7` `MHZ_14` `MHZ_28` (a `cpu_speed`-hez),
`TARGET_AGON`, `TARGET_NEXT`.

**Egy névtér.** A függvények, a típusok és a globális változók nevei közösek:
egy változó nem kaphatja egy függvény vagy típus nevét.

**Struktúrán és osztályon belül szabad.** A mező- és metódusnevek a saját
típusukhoz tartoznak, így a kulcsszavakon kívül bármi lehet a nevük: egy
osztálynak lehet `line` mezője vagy `update()` metódusa.

### 3.6 Több forrásfájl: `include`

A program több fájlra bontható. Az `include "fájl"` egy másik forrásfájlt
illeszt be a beillesztő fájl legfelső szintjén:

```lua
-- game.lz80n
include "lib/screen.lz80n"     -- title(), status()
include "lib/enemies.lz80n"    -- az Enemy osztály

title("My game")
```

* Az útvonal az `include`-ot tartalmazó fájlhoz képest relatív (a `lib/`
  mappában lévő fájl a szomszédjait így éri el: `include "other.lz80n"`).
* Minden fájl **egyszer** kerül be: ugyanannak a fájlnak a második
  `include`-ja kimarad. A fájlok így maguk is beilleszthetik, amire
  szükségük van, és akár kölcsönösen is hivatkozhatnak egymásra.
* Az `include` csak a fájl legfelső szintjén állhat, függvényen, osztályon
  vagy blokkon belül nem. A beillesztett fájlban bármi lehet, ami egy
  programban: függvények, osztályok, globális változók, konstansok,
  erőforrások és legfelső szintű utasítások (ezek ott futnak le, ahol az
  `include` áll).
* Az erőforrások útvonala (`asset x = "..."`) az erőforrást deklaráló
  fájlhoz képest relatív.
* Minden egyetlen programmá áll össze, egyetlen névtérrel: az egyik fájlban
  deklarált név az utána következő összes fájlban látszik, és ugyanaz a név
  két fájlban hiba. A hibaüzenet megnevezi a fájlt:
  `lib/enemies.lz80n:12:5: error: ...`
* A `modules.lz80n` példa a `lib/screen.lz80n` és `lib/ball.lz80n` fájlokat
  használja.

---

## 4. Típusok, változók és konstansok

### 4.1 Alaptípusok

| Típus | Méret | Tartomány | Megjegyzés |
|-------|-------|-----------|------------|
| `bool` | 1 bájt | `false` / `true` | számokkal nem keverhető |
| `byte` | 1 | 0 … 255 | előjel nélküli |
| `sbyte` | 1 | -128 … 127 | előjeles |
| `word` | 2 | 0 … 65535 | előjel nélküli |
| `sword` | 2 | -32768 … 32767 | előjeles |
| `fixed` | 2 | -128 … 127,996 | 8.8 fixpontos, lépésköz 1/256 |
| `long` | 4 | -2 147 483 648 … 2 147 483 647 | előjeles 32 bites (10.4) |
| `fixed16` | 4 | -32768 … 32767,99998 | 16.16 fixpontos, lépésköz 1/65536 (10.4) |
| `string` | 65 | 0 … 64 karakter | szöveg |

A legkisebb, még elegendő típust válaszd: a 8 bites műveletek a
leggyorsabbak.

### 4.2 Változók

```lua
byte lives = 3
word score            -- kezdőérték nélkül: 0
sword dx = -2
bool alive = true
var x = 1000          -- a típus az értékből: word
```

* A függvényeken kívül deklarált változók **globálisak**, és mindenhonnan
  láthatók.
* A blokkon belül (függvényben, `if`-ben, ciklusban …) deklarált változók
  **lokálisak** az adott blokkra.
* A kezdőérték nélküli skalár változók 0-ról indulnak.

### 4.3 Konstansok

```lua
const SPEED = 2
const GRAVITY = 0.25        -- fixed konstans
const TITLE = "SPACE RACE"  -- string konstans
```

A konstansok fordítási idejű értékek. Nem foglalnak memóriát, és a csak
konstansokból álló kifejezéseket a fordító számolja ki. Egy egész konstans
annak a helynek a típusát veszi fel, ahol használod, és bele kell férnie.

### 4.4 Tömbök

```lua
byte map[256]
word scores[10]
string names[4]
Enemy enemies[8]      -- struktúrák tömbje (lásd a 8. fejezetet)

map[5] = 1
scores[i] += 10
```

* A méret konstans kifejezés. Az indexelés 0-tól indul.
* A kezdőérték nélküli tömbök nullákkal teltek (a stringek üresek).
* Az indexeket futás közben **nem ellenőrzi** a program, így a kód gyors marad.
  A konstans indexeket a fordító ellenőrzi.
* Egy teljes tömböt nem lehet egyben értékül adni. Használj ciklust vagy
  `dma_copy`-t.

A **többdimenziós tömböknek** dimenziónként egy méretük van (legfeljebb 4):

```lua
byte grid[24][32]                 -- 24 sor, soronként 32 elem
grid[y][x] = 1
grid[y][x + 1] += grid[y][x]
word table[4][3] = {{1, 2, 3}, {4, 5, 6}}   -- a sorok beágyazott listák
byte flat[2][3] = {1, 2, 3, 4, 5, 6}        -- vagy egy lapos lista, soronként
string names[][2] = {{"Ann", "Bob"}, {"Cid"}}   -- [] : a sorok száma a listából
Enemy wave[3][8]                  -- struktúrából is
struct Map
    byte cells[16][16]            -- és struktúramezőként is
end
```

* Az elemek soronként követik egymást (az utolsó index változik a
  leggyorsabban), így a `grid[y][x]` a `y * 32 + x` helyen van.
* Önmagában a `grid[y]` egy sor, amit csak tovább lehet indexelni.
* Csak az első méret lehet `[]`. A beágyazott lista rövidebb sorait nullák
  egészítik ki.

### 4.5 Tömb-kezdőértékek

```lua
byte heights[] = {20, 45, 80, 120}        -- [] : a méret a listából adódik
word scores[10] = {500, 400, 300}         -- a többi elem 0
sbyte dx[] = {-1, 0, 1}
fixed speed[] = {0.5, 1, -1.25}
bool solid[] = {true, false, true}
byte keys[] = {'Q', 'A', 'O', 'P'}
string menu[] = {"Start", "Options", "Quit"}
const N = 3
word table[] = {N * 100, N * 200}         -- konstans kifejezés is lehet
```

* Az értékeknek az elemtípusnak megfelelő **fordítási idejű konstansoknak**
  kell lenniük (számok, karakterek, nevesített konstansok, konstans
  kifejezések; `string` tömbnél string literálok és string konstansok).
* Ha kevesebb az érték, mint az elem, a többi 0 (illetve `""`). Ha több, az
  hiba.
* **Globális** tömböknél az értékek a programfájl részei. A kezdőérték
  beállítása nem kerül sem kódba, sem időbe.
* **Lokális** tömböknél (függvényen belül) az értékek minden alkalommal
  bemásolódnak (egy `LDIR`-rel), amikor a deklaráció lefut, így minden hívás
  az eredeti táblával indul.
* A struktúratömb elemenként egy `{...}` listát kap, szintén konstansokból
  (8.3).

### 4.6 Konverziók (típuskényszerítés)

Egy érték mindig **bővíthető** automatikusan: `byte` → `word`, `sbyte` →
`sword`, bármely egész → `long`, `fixed` → `fixed16`. A **szűkítést** ki kell írni:

```lua
word w = 1000
byte b = byte(w)        -- 232: az alsó 8 bit marad
sword s = sword(w)
fixed f = fixed(b)      -- egész -> fixed
sword n = sword(f)      -- fixed -> egész (lefelé kerekít)
```

Az azonos szélességű előjelváltás (`word` ↔ `sword`, `byte` ↔ `sbyte`)
automatikus.

---

## 5. Kifejezések és operátorok

### 5.1 Operátorok

| Erősség (gyenge → erős) | Operátorok |
|---|---|
| 1 | `or` |
| 2 | `and` |
| 3 | `==  ~=  !=  <  <=  >  >=` |
| 4 | `\|` (bitenkénti vagy) |
| 5 | `~` (bitenkénti kizáró vagy) |
| 6 | `&` (bitenkénti és) |
| 7 | `<<  >>` |
| 8 | `..` (stringösszefűzés) |
| 9 | `+  -` |
| 10 | `*  /  %` |
| 11 | egyoperandusú `-  not  ~` |

A `~=` és a `!=` egyaránt „nem egyenlő”. Az egyoperandusú `~` bitenkénti
negálás, a kétoperandusú `~` kizáró vagy (mint a Lua 5.3-ban).

Összetett értékadások: `+=  -=  *=  /=  %=  &=  |=  <<=  >>=`.
Az `a[i] /= 2` jelentése `a[i] = a[i] / 2`.

### 5.2 Hogyan számol az aritmetika

* **Az egész aritmetika körbefordul.** `byte b = 250  b += 10` eredménye 4.
  Túlcsordulási hiba nincs.
* **A cél határozza meg a szélességet.** Egy kifejezés annak a változónak,
  paraméternek vagy visszatérési értéknek a szélességén számolódik, amely
  megkapja:

  ```lua
  byte a = 200
  byte b = 100
  word sum = a + b        -- 300: 16 biten számol
  byte low = a + b        -- 44: 8 biten számol
  ```

* **Előjel**: a művelet előjeles, ha bármelyik operandus vagy a cél előjeles.
* **Osztás**: nulla felé csonkít; a `%` eredménye az osztandó előjelét veszi
  fel. Konstans 0-val osztás fordítási hiba. Futás közben az
  előjel nélküli `x / 0` a legnagyobb értéket adja (8 biten 255, 16 biten
  65535); előjelesnél az eredmény nem használható.
* Eltolás: a `>>` előjeles típusnál aritmetikai (megtartja az előjelet),
  előjel nélkülinél logikai.

### 5.3 A feltétel `bool`

A feltételnek `bool` értéknek kell lennie. A Lua és a C „a 0 hamis”
szabályát az LZ80N szándékosan nem veszi át:

```lua
if count ~= 0 then ... end      -- helyes
if count then ... end           -- hiba: a feltételnek bool-nak kell lennie
```

Az `and` és az `or` rövidzáras: a jobb oldal csak akkor értékelődik ki, ha
szükség van rá.

---

## 6. Vezérlési szerkezetek

```lua
if hp == 0 then
    game_over()
elseif hp < 10 then
    ink(RED)
else
    ink(GREEN)
end

while not key(KEY_SPACE) do
    vsync()
end

for i = 0, 9 do ... end          -- 0, 1, ..., 9 (mindkét határ benne van)
for i = 10, 0, -2 do ... end     -- 10, 8, ..., 0
for x = left, right do ... end   -- változó határok

while true do
    if done then break end
end
```

A `for` ciklus:

* A ciklusváltozó új lokális változó, típusa a határokból adódik.
* A végértéket a program **egyszer** számolja ki, a ciklus indulása előtt.
* A lépésköz nem nulla konstans.
* A ciklus soha nem „fut túl”: `byte` változóval a `for i = 0, 255` pontosan
  256-szor fut, a `for i = 3, 2` egyszer sem.
* Ha egy határ `long` (vagy `word`-nél nagyobb konstans), a ciklus
  `long`-gal számol: `for i = 0, 1000000, 1000 do`.
* A `break` a legbelső ciklusból lép ki.

---

## 7. Függvények

```lua
function add(byte a, byte b) -> word
    return a + b
end

function clear_line(byte row)
    at(row, 0)
    write("                                        ")
end

word total = add(200, 100)       -- 300
clear_line(5)
```

* A paramétereket a típusukkal együtt kell megadni. A visszatérési típus a
  `->` után áll. A `->` nélküli függvény nem ad vissza értéket.
* A számok és a `bool` értékek **érték szerint** adódnak át.
* **A struktúrák, osztályok és stringek hivatkozás szerint adódnak át**: a
  függvény a hívó változóján dolgozik, és meg is változtathatja (mint a
  táblák a Luában).
* Függvény visszaadhat `string`-et (`-> string`) és struktúrát (`-> Vec`, 8.3).

### 7.1 Rekurzió

Egy függvény meghívhatja önmagát, közvetlenül vagy más függvényeken
keresztül is:

```lua
function factorial(word n) -> word
    if n <= 1 then return 1 end
    return n * factorial(n - 1)
end

function hanoi(byte n, byte from, byte to, byte via)
    if n == 0 then return end
    hanoi(n - 1, from, via, to)
    hanoi(n - 1, via, to, from)
end
```

Hogyan működik, és mibe kerül:

* A gyors hívások érdekében minden függvény paraméterei és lokális változói
  **rögzített memóriacímen** vannak (statikus keretek). Ha egy hívás
  visszatérhet a hívóhoz (a hívott maga a hívó, vagy újra meghívhatja), a
  hívó a hívás előtt a veremre másolja a saját keretét, utána pedig
  visszaállítja. A közönséges hívások ezért semmivel sem lassabbak.
* Egy rekurzív hívás ára a hívó keretével nő: a paraméterek és lokális
  változók minden bájtja néhány órajelciklus. Nagy lokális tömböt ne
  tegyél rekurzív függvénybe (legyen globális).
* A verem 4 KB az adatszegmensben. A túl mély rekurzió "stack overflow
  (recursion too deep)" üzenettel megállítja a programot és visszatér a
  MOS-hoz, nem írja felül a memóriát.
* Egy függvényt nem használhat egyszerre a főprogram és a
  képkocka-megszakítás kezelője (18. fejezet): a megszakítás akkor is jöhet, amikor a
  főprogram éppen benne jár. A fordító ezt hibaként jelzi.

A `recursion.lz80n` példa fraktálfát rajzol, és megoldja a Hanoi tornyait.

---

## 8. Struktúrák és osztályok

### 8.1 Struktúrák

```lua
struct Vec2
    sbyte x
    sbyte y
end

struct Player
    word x
    word y
    Vec2 speed           -- beágyazott struktúra
    byte health = 100    -- alapérték
    byte items[8]        -- tömb mező
end

Player p
p.x = 120
p.speed.x = -1
```

* A mezők **tömörítve**, a deklaráció sorrendjében, kitöltés nélkül kerülnek
  a memóriába.
* Egy struktúraváltozónak saját memóriája van. Az `a = b` a teljes
  struktúrát másolja.
* Az alapérték (`= 100`) egész konstans lehet, és csak `byte`, `sbyte`,
  `word`, `sword` és `long` mezőnek adható: a többit az `init`-ben (8.3) vagy
  `{...}` listával állítsd be. Minden alkalommal beíródik, amikor a
  deklaráció lefut: globálisnál a főprogram adott pontján, lokálisnál a
  blokkba lépéskor. Alapértékes struktúrákból egy közönséges tömbben
  legfeljebb 16 elem lehet (`far` tömbben bármennyi, 19.1).

### 8.2 Osztályok

Az osztály függvényekkel (metódusokkal) ellátott struktúra:

```lua
class Ball
    byte x = 16
    byte y = 12
    Vec2 vel

    function move() -> bool
        self.x += self.vel.x
        self.y += self.vel.y
        return self.x > 38
    end

    function draw()
        at(self.y, self.x)
        write("o")
    end
end

Ball balls[3]
balls[0].vel.x = 1
if balls[0].move() then balls[0].vel.x = -1 end
balls[0].draw()
```

* A metóduson belül a `self` maga az objektum. A mezőkre mindig
  `self.mező` alakban kell hivatkozni.
* Az `obj.method(...)` hívás közvetlen `CALL`: nincs virtuális függvény és
  nincs többletköltség.

### 8.3 Struktúraértékek: listák, konstruktorok, visszatérési értékek

Egy struktúraérték megadható a mezői `{...}` listájával, deklarációs
sorrendben, vagy **konstruktorral**, amikor a típus nevét függvényként
hívjuk:

```lua
struct Vec
    sword x
    sword y
end

Vec a = {3, 4}                  -- mezők sorrendben; ami hiányzik: alapérték / 0
Vec b = Vec(10, 20)             -- konstruktor
a = {a.y, a.x}                  -- az értékek tetszőleges kifejezések lehetnek
Vec pts[] = {{1, 2}, {3, 4}, {5}}   -- struktúratömb: elemenként egy lista

function add(Vec p, Vec q) -> Vec    -- függvény visszaadhat struktúrát
    return Vec(p.x + q.x, p.y + q.y)
end

Vec c = add(a, {1, 1})          -- lista és konstruktor argumentumként is jó
var d = add(c, c)               -- a `var` az értékből veszi a típust
```

* Ha az osztálynak van `init` metódusa, az építi fel: a `Ship(10, 20)`
  először beírja a mezők alapértékeit, aztán meghívja az új objektumon az
  `init(10, 20)`-at. `init` nélkül az argumentumok sorban a mezőkbe kerülnek.
* Beágyazott struktúrához és tömbmezőhöz beágyazott lista kell:
  `Pix p = {{1, 2}, rgb(7, 0, 0)}`.
* A csak konstansokból álló lista betöltéskor semmibe sem kerül
  (globális), illetve egy `LDIR` (lokális); a többi lista és a konstruktor
  mezőnként épül fel.
* A struktúrát visszaadó függvény egy statikus pufferbe ír, amit a hívó
  azonnal átmásol, így az eredmény önálló érték.
* Struktúraérték tárolható, visszaadható és átadható; kifejezésben
  közvetlenül nem használható (`add(a, b).x`), előbb változóba kell tenni.

### 8.4 Öröklődés

```lua
class Shape
    Vec pos
    byte colour = 255
    function init(sword x, sword y)
        self.pos = Vec(x, y)
    end
    function move() ... end
    function draw() ... end
end

class Ball extends Shape
    byte radius = 6                 -- az új mezők a szülőéi után jönnek
    function init(sword x, sword y, byte r)
        super.init(x, y)            -- a szülő változata
        self.radius = r
    end
    function draw()                 -- felülírja a Shape.draw-t
        fill_circle(self.pos.x, self.pos.y, self.radius, self.colour)
    end
end

Ball b = Ball(100, 50, 8)
b.move()                            -- örökölt
b.draw()                            -- a Ball saját metódusa
```

* A leszármazott osztályban elöl, ugyanazokon az eltolásokon vannak a
  szülő mezői, utánuk a sajátok; a metódusokat örökli, hacsak nem írja
  felül őket.
* A `super.m(...)` a szülő metódusát hívja a `self`-en; a
  `Shape.m(obj, ...)` egy adott osztály metódusát hívja kifejezetten.
* `Ball` átadható ott, ahol `Shape` kell, és értékül adható `Shape`
  változónak (csak a `Shape` rész másolódik).
* A metódusok fordításkor kötődnek (**nincs virtuális hívás**): a `Shape`-et
  váró függvény a `Shape` metódusait hívja akkor is, ha `Ball`-t kap. A
  `Ball` saját metódusaiban a `self.draw()` a `Ball.draw`. Így minden hívás
  közvetlen `CALL` marad.
* A szülőt a leszármazott előtt kell deklarálni.

Az `inherit.lz80n` példa mindezt bemutatja.

---

## 9. Stringek

```lua
string name = "Agon"
string s = "Hello, " .. name .. "! Score: " .. 42
print(s)                          -- Hello, Agon! Score: 42
if find(s, "Agon") ~= NOT_FOUND then print(upper(name)) end
```

### 9.1 A stringek tárolása

* Egy `string` változó **legfeljebb 64 karaktert** tárol: egy hosszbájtot és
  utána a szöveget (összesen 65 bájt).
* Nincs heap és nincs szemétgyűjtő. Minden stringváltozónak saját,
  rögzített helye van.
* A hosszabb eredmény **64 karakternél levágódik**; ez nem hiba.
* Az értékadás lemásolja a szöveget. Az `s = "x" .. s` biztonságos.
* A string **literálok és konstansok** 255 karakteresek is lehetnek, így
  hosszú szöveget vagy dallamot közvetlenül ki lehet írni vagy le lehet
  játszani. Ha egy ilyen változóba kerül, az első 64 karaktere marad meg.

### 9.2 Műveletek

* A `..` összefűz. A számok, `fixed` és `bool` értékek automatikusan szöveggé
  alakulnak: `"x=" .. x`.
* Az `==  ~=  <  <=  >  >=` szótári (bájt-) sorrend szerint hasonlít.
* A pozíciók **0-tól** számolódnak.

| Függvény | Eredmény | Leírás |
|----------|----------|--------|
| `len(s)` | byte | a karakterek száma |
| `sub(s, from, count)` | string | `s` egy része; `s` végénél levágódik |
| `find(s, t)` | byte | `t` első előfordulása `s`-ben, vagy `NOT_FOUND` (255) |
| `val(s)` | sword | az `s` elején álló szám: `"-45"` → -45, `"7up"` → 7, `""` → 0 |
| `str(x)` | string | szám, `fixed` vagy `bool` érték szövegként |
| `asc(s, i)` | byte | az `i`. karakter kódja (0 a stringen kívül) |
| `chr(c)` | string | egykarakteres string |
| `upper(s)`, `lower(s)` | string | nagy- / kisbetűsítés (ASCII betűk) |

### 9.3 Stringfüggvények

```lua
function greet(string who) -> string
    return "Hi " .. who .. "!"
end

function shout(string s)       -- hivatkozás szerint: a hívó stringjét változtatja
    s = upper(s)
end

string n = "bob"
shout(n)
print(greet(n))                -- Hi BOB!
```

---

## 10. Fixpontos számok és matematika

### 10.1 Miért `fixed` és nem lebegőpontos

Az eZ80-nak nincs lebegőpontos egysége. Egy szoftveres lebegőpontos művelet
több száz vagy több ezer órajelciklusba kerül. Ezért az LZ80N egy 16 bites,
**8.8 fixpontos** típust ad: 8 bit egészrész és 8 bit törtrész. A játékok
is ezt használják sima mozgáshoz, sebességhez és gravitációhoz.

```lua
fixed y = 10
fixed vy = 0
const G = 0.2

vy = vy + G        -- az esési sebesség nő
y = y + vy
plot(100, byte(y), 255)
```

### 10.2 Szabályok

* A tizedesponttal írt szám `fixed`: `1.5`, `-0.25`. Az értékek 1/256-ra
  kerekednek: a `0.1` tárolt értéke 26/256 = 0,1016.
* Az egész **konstansok** automatikusan illeszkednek: `f + 1`, `f > 2`,
  `fixed v = 0`.
* Az egész **változókat** át kell alakítani: `f + fixed(n)`. Kivétel, mert
  pontos és olcsó: `fixed * egész`, `egész * fixed` és `fixed / egész`.
* A `fixed * fixed` és `fixed / fixed` gyors futtatórendszer-rutint hív. Az eredmény
  nulla felé csonkul.
* Konverziók: `fixed(n)`, `sword(f)` / `byte(f)` (lefelé kerekít),
  `round(f)` → `sword` (a fél felfelé kerekedik).
* A `print` legfeljebb két tizedesjegyet ír ki: `1.5`, `-0.38`, `3`.

### 10.3 Matematikai függvények

| Függvény | Típusok | Leírás |
|----------|---------|--------|
| `abs(x)` | bármely szám | abszolút érték |
| `min(a, b)`, `max(a, b)` | bármely számok | kisebbik / nagyobbik |
| `clamp(x, lo, hi)` | bármely számok | `x` korlátozása `lo … hi` közé |
| `sqrt(x)` | egész → `byte`, `fixed` → `fixed` | négyzetgyök (lefelé kerekítve) |
| `sin(a)`, `cos(a)` | `byte` szög → `fixed` | szinusz / koszinusz táblázatból |
| `atan2(y, x)` | `sword` vagy `fixed` → `byte` szög | az (x, y) vektor iránya |
| `round(f)` | `fixed` → `sword` | kerekítés |

**A szögek bájtok**: a teljes kör 256 egység (64 = 90°, 128 = 180°). A szög
így ingyen körbefordul: `angle += 3`. Az `atan2` a +x irányra 0-t, a +y
irányra 64-et ad.

```lua
byte a = 0
while true do
    vsync()
    byte x = 128 + byte(sword(cos(a) * 60))
    byte y = 96 + byte(sword(sin(a) * 60))
    plot(x, y, rgb(7, 7, 0))
    a += 1
end
```

A szinusz- és arkusztangens-táblázat (kb. 0,6 KB) csak akkor kerül a
programba, ha a `sin`, `cos` vagy `atan2` szerepel benne.

### 10.4 32 bites számok: `long` és `fixed16`

Ha a 16 bit nem elég:

| Típus | Méret | Tartomány | Mire |
|-------|-------|-----------|------|
| `long` | 4 bájt | -2 147 483 648 … 2 147 483 647 | nagy pontszámok, számlálók, szorzatok |
| `fixed16` | 4 bájt | -32768 … 32767,99998, lépésköz 1/65536 | pontos pozíciók és fizika |

```lua
long score = 0
score += long(level) * 25000         -- szorzás előtt bővíts
long f = 1
for i = 2, 12 do
    f *= i                           -- 479001600
end

fixed16 x = 4
fixed16 vy = -3.5
vy += 0.05                           -- a kis lépések pontosan összeadódnak
plot(byte(x), byte(y), c)
```

* Az egészek (`byte` … `sword`) automatikusan `long`-gá bővülnek, a `fixed`
  `fixed16`-tá. A többi irányhoz konverzió kell: `long(f)`, `fixed16(n)`,
  `word(l)`, `byte(l)`, `fixed(f16)`. Fixpontosból egészbe lefelé kerekít.
* `long`-on minden operátor működik (`+ - * / % & | ~ << >>`,
  összehasonlítások; a `>>` megtartja az előjelet). A `fixed16`-nak
  `+ - * / %` és összehasonlítás van; a `fixed16 * egész` és
  `fixed16 / egész` pontos.
* A `print`, `write`, `str()` és `..` a `long`-ot teljes egészében, a
  `fixed16`-ot legfeljebb négy tizedessel mutatja. Az `abs`, `min`, `max`
  és `clamp` is működik.
* `long` és `fixed16` lehet változó, tömbelem (inicializálással is),
  `far` tömbelem, struktúramező, paraméter és visszatérési érték. Ha a
  `for` egyik határa `long`, a ciklus `long`-gal számol (`fixed16`-tal
  számoló ciklushoz `while` kell).
* Sebesség: az összeadás és az összehasonlítás néhány tucat órajelciklus; a
  szorzás és az osztás futtatórendszer-rutin (a szorzás az eZ80 `MLT`
  utasítását használja), és sokkal gyorsabb, ha mindkét érték elfér 16
  biten. Ahol elég, használj 16 bites típust.
* A tizedesponttal írt szám `fixed`, ha elfér 8.8-ban, különben `fixed16`.
  `fixed16` változóba írva a teljes pontosságát megtartja.
* A 32 bites rutinok a veremben dolgoznak, így a képkocka-megszakítás
  kezelője is használhat `long`-ot.

A `bignum.lz80n` példa mindkét típust használja.

---

## 11. Szövegkiírás

A szöveg a VDP-n keresztül (VDU parancsokkal) kerül a képernyőre. Egy
program, amely nem használ grafikát, abban a képernyőmódban ír, amelyben a
MOS éppen van (általában a 0-s mód: 80 × 60 karakter); egy grafikát
használó program (14. fejezet) grafikus módra vált, amelyben 30 sor van, 40
vagy 80 karakterrel.

| Hívás | Leírás |
|-------|--------|
| `print(a, b, …)` | értékek kiírása szóközzel elválasztva, utána új sor |
| `write(a, b, …)` | értékek kiírása elválasztás és új sor nélkül |
| `at(row, col)` | a kiírási pozíció beállítása |
| `ink(c)` | szövegszín 0–15 |
| `cls()` | a képernyő törlése, kurzor a 0,0 pozícióra |

```lua
cls()
at(2, 4)
ink(BRIGHT_CYAN)
write("SCORE ")
ink(BRIGHT_WHITE)
write(score)
print("")                 -- új sor
print("x =", x, "fixed:", 1.5, "ok:", true)
```

* A `print` és a `write` számot, `fixed` értéket, `bool` értéket és
  stringet fogad. A `\n` új sort kezd; a többi 32 alatti és a 126 feletti
  karakter (az ékezetes betűk is) helyén `?` látszik.
* A képernyőnél hosszabb sor a következő sorban folytatódik. A képernyő
  alján a szöveg felfelé gördül.
* Színek: `BLACK BLUE RED MAGENTA GREEN CYAN YELLOW WHITE` (0–7) és
  `BRIGHT_BLACK` … `BRIGHT_WHITE` (8–15).
* Grafikus módban a szöveg a grafika fölé kerül; kettős puffereléssel
  (`layer2_flip`) a program megőrzi, és minden új képbe újra kirajzolja.
* A `print` minden argumentumot a saját típusán számol ki: `byte m = 20`
  esetén a `print(m * 13)` 4-et ír ki (8 bites átfordulás). 260-hoz
  `word(m) * 13` kell.

---

## 12. Bevitel: billentyűzet és joystick

```lua
if key(KEY_O) then x -= 1 end
if key(KEY_P) then x += 1 end
if key(KEY_SPACE) then fire() end

byte j = kempston()
if j & JOY_FIRE ~= 0 then fire() end
if j & JOY_LEFT ~= 0 then x -= 1 end
```

| Hívás | Leírás |
|-------|--------|
| `key(KEY_x)` → bool | le van-e nyomva a billentyű |
| `kempston([n])` → byte | joystick bitek (`JOY_RIGHT`, `JOY_LEFT`, `JOY_DOWN`, `JOY_UP`, `JOY_FIRE`, `JOY_FIRE2`); `n`: 0 = az első joystick (ez az alapértelmezés), 1 = a második |
| `any_key()` → bool | le van-e nyomva bármelyik billentyű |
| `wait_key()` | megvárja, amíg minden billentyű felenged, aztán egy lenyomást |

Billentyűkonstansok: `KEY_A` … `KEY_Z`, `KEY_0` … `KEY_9`, `KEY_SPACE`,
`KEY_ENTER`, `KEY_CAPS` (Shift), `KEY_SYM` (Ctrl). A `key` a MOS
billentyűtérképét olvassa, így egyszerre több billentyű is lenyomva lehet.

A `kempston()` a Console8 1-es joystick-portját (fel, le, balra, jobbra,
bármelyik tűzgomb) a kurzorbillentyűkkel és a SPACE-szel együtt adja, így
egy játék mindkettővel működik. A `kempston(1)` csak a 2-es joystick-portot olvassa.
A második gomb a `JOY_FIRE2`-t és a `JOY_FIRE`-t is beállítja, ezért ha mást csinál,
előbb a `JOY_FIRE2`-t vizsgáld.

---

## 13. Idő és véletlenszámok

| Hívás | Leírás |
|-------|--------|
| `vsync()` | várakozás a következő képkockáig (másodpercenként 60) |
| `pause(n)` | `n` képkocka várakozás |
| `frames()` → word | képkockaszámláló (a MOS órája: képkockánként egy) |
| `random(n)` → word | véletlenszám 0 … n-1; a `random(0)` teljes 16 bites értéket ad |
| `seed(w)` | a véletlen sorozat indítása `w`-ből (ugyanaz a mag → ugyanaz a sorozat) |

Egy tipikus játékciklus:

```lua
while true do
    vsync()          -- képkockánként egyszer
    read_input()
    move_things()
    draw()
end
```

A `vsync()` a képkocka munkáját is elvégezteti a könyvtárral: megjelennek a
sprite-ok változásai, és lejátszik a hangmeghajtó (17. fejezet). Grafikus
módban előbb megvárja, hogy a VDP mindent kirajzoljon, amit előtte kapott,
így a következő kép egy képkocka elején indul (a `vdp_sync(false)` után
nem, 14.3).

Időmérés:

```lua
word t = frames()
do_work()
print("took", (frames() - t) * 50 / 3, "ms")
```

A `border(c)` és a `cpu_speed(s)` elfogadott, és nem csinál semmit: az
Agonnak nincs keretszíne, az eZ80 pedig 18,432 MHz-en fut.

---

## 14. Grafika

A grafikus függvények a VDP-n keresztül rajzolnak. Ha egy program
használja valamelyiket, 64 színű grafikus módban indul. A szín egy 8 bites
`RRRGGGBB` érték (`rgb(r, g, b)`); a VDP a vörös és a zöld felső két bitjét
és a kék mindkét bitjét mutatja (RRGGBB). A `TRANSPARENT` (`$E3`) feketét
rajzol.

A fordító a program szövegében keresi a neveket, a megjegyzésekben is: a
`point`, `rect`, `circle`, `sprite` vagy `palette` szó bárhol (akár egy
`points` nevű változóban) behúzza a modulját, a grafikai és a sprite-os
szavak pedig grafikus módra váltanak egy szöveges programot is.

| Hívás | Leírás |
|-------|--------|
| `layer2_clear(c)` | a képernyő kitöltése `c` színnel |
| `plot(x, y, c)` | egy képpont rajzolása |
| `point(x, y)` → byte | egy képpont kiolvasása (a VDP-től kéri) |
| `hline(x, y, len, c)` | vízszintes vonal |
| `vline(x, y, len, c)` | függőleges vonal |
| `line(x0, y0, x1, y1, c)` | vonal két pont között |
| `rect(x, y, w, h, c)` | téglalap körvonala |
| `fill_rect(x, y, w, h, c)` | kitöltött téglalap |
| `rgb(r, g, b)` → byte | szín összeállítása: r, g 0–7, b 0–3 |
| `circle(x, y, r, c)` | kör körvonala |
| `fill_circle(x, y, r, c)` | kitöltött kör |
| `ellipse(x, y, rx, ry, c)` | ellipszis körvonala, `rx` és `ry` sugárral |
| `fill_ellipse(x, y, rx, ry, c)` | kitöltött ellipszis |
| `triangle(x0, y0, x1, y1, x2, y2, c)` | háromszög körvonala |
| `fill_triangle(x0, y0, x1, y1, x2, y2, c)` | kitöltött háromszög (a csúcsok bármilyen sorrendben) |
| `draw_image(img, x, y)` | kép rajzolása (lásd 16.1) |
| `draw_image_part(img, x, y, sx, sy, w, h)` | a kép (`sx`, `sy`) kezdetű `w` × `h` részének rajzolása, pl. egy csempe (16.1) |
| `layer2_flip()` | kettős pufferelés: megmutatja az eddig rajzolt képet, a rajzolás a másik pufferben folytatódik |
| `layer2_mode(m)` | `L2_256`, `L2_320`, `L2_640` vagy `L2_200` (14.1) |
| `layer2_scroll(dx, dy)` | a kép eltolása `dx` képponttal jobbra (negatívval balra) és `dy`-nal lefelé (felfelé) (14.2) |
| `band_scroll(y, h, dx)` | csak az `y` … `y + h - 1` sorok eltolása `dx` képponttal jobbra (negatívval balra) (14.2) |
| `vdu_batch(on)` / `vdu_flush()` | a képkocka VDP-parancsai egy VDP-pufferként mennek / az eddig gyűjtöttek most mennek (14.3) |
| `vdp_sync(on)` | a `vsync()` megvárja-e, hogy a VDP utolérje (`true`, ez az alap) vagy nem (14.3) |
| `layer2_width()` / `layer2_height()` → word | az aktuális mód mérete |
| `layer2_visible(on)` | a teljesség kedvéért elfogadott: a képernyő mindig látszik |

A körök, ellipszisek és kitöltött háromszögek `sword` koordinátát kapnak, és
**vágódnak**: egy alakzat bármelyik szélen kilóghat a képernyőről. A sugár
0–255.

```lua
layer2_clear(rgb(0, 0, 1))
for x = 0, 255 do
    vline(byte(x), 0, 192, byte(x))     -- színsávok
end
line(0, 0, 255, 191, rgb(7, 7, 3))
fill_rect(100, 80, 56, 32, rgb(7, 0, 0))
```

**Kettős pufferelés villogás nélkül:** ha egy kép megrajzolása egy
képkockánál tovább tart, rajzolj a rejtett pufferbe, aztán cserélj:

```lua
while true do
    layer2_clear(0)
    draw_scene()
    layer2_flip()       -- egyszerre megmutatja, a rajzolás a másik pufferben megy tovább
end
```

Ha egy program meghívja a `layer2_flip`-et, a képernyőmódjának kettős
pufferelésű változatát kapja. A csere maga is megvárja a következő
képkockát, ezért a közvetlenül előtte vagy utána hívott `vsync()` nem vár
még egyet: a mindkettőt hívó ciklus így is minden képkockában új képet
rajzol (ha a rajzolás belefér egy képkockába). A sprite-ok a grafika és a szöveg fölé
kerülnek.

### 14.1 Képernyőmódok

```lua
layer2_mode(L2_256)        -- 256 x 192 a 320 x 240-es képernyő közepén (alapértelmezés)
layer2_mode(L2_320)        -- 320 x 240, az egész képernyő
layer2_mode(L2_640)        -- 640 x 240
layer2_mode(L2_200)        -- 320 x 200, az egész képernyő (70 Hz)
word w = layer2_width()    -- 256, 320 vagy 640
word h = layer2_height()   -- 192, 240 vagy 200
```

* Minden rajzoló hívás minden módban működik: x 639-ig mehet. Az alakzatok
  az aktuális méretre vágódnak; a `layer2_clear`, a `layer2_flip` és a
  `draw_image` is követi a módot.
* 640 × 240-ben egy képpont fele olyan széles, mint amilyen magas: egy kerek
  körhöz vízszintesen kétszeres sugár kell (`fill_ellipse(x, y, 2 * r, r, c)`).
* A 640 × 240-nek nincs kettős pufferelésű változata: ott a `layer2_flip`
  közvetlenül a képernyőre rajzol.
* A 320 × 200-nak 25 szövegsora van, a többi módnak 30; az `at` az utolsó
  sornál megáll.
* A módváltás törli a képernyőt.
* Minden módban 64 szín van; az Agonnak nincs ennél több színű módja.
* Az a program, amely `layer2_flip`-et használ, a végén kettős pufferelésű
  módban hagyja a képernyőt: a MOS ilyenkor a rejtett pufferbe ír, és csak a
  kurzor látszik. A program utolsó lépéseként állj vissza a MOS módjába, ezt a
  futtatórendszer az `rt_mos_mode`-ban őrzi:

```lua
vdu_batch(false)
asm
    ld a,22                 ; VDU 22,mode
    call rt_vdu
    ld a,(rt_mos_mode)
    call rt_vdu
end
```

A `hires.lz80n` példa a két széles mód között vált.

### 14.2 Görgetés

```lua
layer2_scroll(-2, 0)       -- minden 2 képponttal balra
layer2_scroll(0, 8)        -- 8 képponttal lefelé
```

A képpontokat maga a VDP mozgatja, ami sokkal gyorsabb, mint újrarajzolni
a képet: egy görgetős játék eltolja a képernyőt, majd csak a beúszott
csíkot rajzolja meg. A csík az utolsó `layer2_clear` színét kapja
(módváltás után feketét). A képernyőn lévő szöveg a képpel együtt mozog:
utána írd ki újra. A `dx` és a `dy` `sbyte` (-128…127). Kettős
pufferelésnél csak a rajzolás alatt álló puffer mozdul.

Az `examples/scroll.lz80n` egy tájat görget 320 × 200-ban, hangmintákkal.

**Sávok (parallax).** A `band_scroll(y, h, dx)` csak az `y` … `y + h - 1`
sorokat tolja el (a teljes szélességben) `dx` képponttal jobbra (negatívval
balra), a többi sor marad. A parallax táj egymást nem fedő sávokból áll,
mindegyik a saját sebességével mozog, és csak a beúszó csíkot kell
megrajzolni, `draw_image_part`-tal. Az `examples/christmas.lz80n` így
mozgat öt sávot, az Agonon másodpercenként 60 képpel.

```lua
band_scroll(144, 51, -4)                        -- a fák 4 képponttal balra
draw_image_part(trees, 316, 144, sx, 0, 4, 51)  -- a beúszott 4 oszlop
```

### 14.3 Sebesség az Agonon: a VDP

Minden rajzolás egy parancs, amelyet az eZ80 soros vonalon küld a VDP-nek
(kb. 115 KB másodpercenként, képkockánként mintegy 1900 bájt). A gépen
mérve:

* **A parancsok száma többet számít, mint a méretük.** A vonalon érkező
  két parancs között a VDP billentyűzetet, egeret és kurzort kezel: egy
  parancs kb. 50–90 µs-ba kerül neki, bármit csinál. VDP-pufferből futtatva
  ugyanaz a parancs kb. 2,5-ször olcsóbb.
* **`vdu_batch(true)`**: a program VDP-parancsait összegyűjti, és egy
  VDP-pufferként küldi el, amelyet aztán a VDP lefuttat: a `layer2_flip()`
  hívásakor (a cserével együtt), a `vsync()`-nél, a `vdu_flush()`-nál, és
  ha 2 KB összegyűlt. A képek és a hangminták továbbra is azonnal mennek. A
  képkocka közepén hívott `vdu_flush()`-sal a VDP már rajzol egy részt,
  miközben a program a következőt készíti.
* **`vdp_sync(false)`**: a `vsync()` nem várja meg, hogy a VDP kirajzolja,
  amit kapott (csak a képkockát várja), így az eZ80 már a következő képet
  készíti, amíg a VDP ezt rajzolja. Egy képernyővel és `vdu_batch`-csel a
  VDP minden képkocka parancsait a saját VSYNC-jénél futtatja, így egy kép
  sem mutat félkész képkockát.
* **A csere a `vsync()` előtt legyen, ne utána.** A csere a VDP-n megvárja
  a VSYNC-et. Ha közvetlenül egy VSYNC után kérjük (`vsync()`, aztán
  `layer2_flip()`), majdnem egy egész képkockát vár, és minden kép két
  képkockáig tart.

Egy gyors, kettős pufferelésű játék ciklusa:

```lua
vdu_batch(true)
vdp_sync(false)
while true do
    move_things()
    draw()                  -- a rejtett pufferbe, gyűjtve
    layer2_flip()           -- a parancsok és a csere egy pufferként mennek
    vsync()                 -- a következő képkocka
end
```

Még három dolog, amitől nyugodt marad a kép:

* A sprite-ok mozgatását a `layer2_flip()` **előtt** küldd el. Utána a VDP
  épp akkor foglalkozna velük, amikor a kép első sorai mennek ki, és a
  legfelső sor villoghat.
* Minden képkockában ugyanakkora lépéssel mozgass. Ha a lépést az előző kép
  idejéből számolod (1 vagy 2 képkocka), a mozgás egyenetlennek látszik.
* A képeket az elején, egy töltőképernyő alatt küldd el. Ehhez elég egyszer
  a képernyő alá rajzolni őket, pl. `draw_image_part(img, 0, 240, 0, 0, 1, 1)`.
  Különben az első használatukkor egy pillanatra megáll a játék.

Ezzel a shooter másodpercenként 30 helyett 57–60 képet rajzol, a karácsonyi
demó 30 helyett 58–60-at. Az `examples/fps.lz80n` gyűjtéssel és anélkül is
mér beállításokat (B).

---

## 15. Paletták

A grafikus módokban 64 elemű paletta van: az `n`-edik elem kezdetben az
`n` RRGGBB szín, vagyis amit az `rgb()` színek kiválasztanak. Egy elem
megváltoztatása mindent átszínez, amit vele rajzoltak, újrarajzolás nélkül:
színciklushoz, áttűnéshez, villanáshoz hasznos.

| Hívás | Leírás |
|-------|--------|
| `palette(layer, index, colour)` | az `index` elem beállítása 8 bites `RRRGGGBB` színre |
| `palette9(layer, index, colour)` | az `index` elem beállítása 9 bites `RRRGGGBBB` színre |
| `rgb9(r, g, b)` → word | 9 bites szín: r, g, b 0–7 |

A `layer` értéke `PAL_LAYER2` (az Agonnak egy palettája van, így a többi
`PAL_` név ugyanezt adja). A `palette_select` elfogadott, és nem csinál
semmit.

Az `i` (0–63) palettaelemet mutató rajzolószín:
`(i & 0x30) << 2 | (i & 0x0C) << 1 | i & 3`:

```lua
function entry(byte i) -> byte
    return (i & 0x30) << 2 | (i & 0x0C) << 1 | i & 3
end

-- színciklus: 16 palettaelem újraírása minden képkockában
byte phase = 0
while true do
    vsync()
    for i = 0, 15 do
        palette(PAL_LAYER2, 16 + i, rgb((i + phase) & 7, 0, 3))
    end
    phase += 1
end
```

Lásd: `examples/palette.lz80n` és `examples/hires.lz80n`.

---

## 16. Sprite-ok és erőforrások

### 16.1 Erőforrások (asset)

```lua
asset sheet = "assets/sprites.png"
```

Az `asset` fordításkor átalakul, és beépül a programba. Az útvonal a
forrásfájlhoz képest értendő.

* `.png`: a kép (szélessége és magassága 16 többszöröse) 16 × 16-os
  sprite-mintákra vágódik, balról jobbra és fentről lefelé, legfeljebb 64
  minta. Az átlátszó képpontok (alfa < 128) átlátszók maradnak.
  A minták a 64 KB-os adatszegmensben vannak, egyenként 256 bájton (64
  minta: 16 KB).
* `.spr`: nyers 8 bites `RRRGGGBB` sprite-minták (egyenként 256 bájt, a
  `$E3` átlátszó).
* `.wav`: hangminta (17.3).

**Képek**

```lua
asset title = image("assets/title.png")       -- legfeljebb 256 x 255 képpont
asset logo = image("assets/logo.png")

draw_image(title, 0, 0)                       -- teljes képernyős kép
draw_image(logo, x, y)                        -- x, y: sword, lehet a képernyőn kívül is
const LOGO_W = image_width(logo)              -- a méret fordításkor ismert
const LOGO_H = image_height(logo)
```

* A PNG fordításkor a VDP RGBA2222 képpontjaira alakul. Ezek a programkód
  után tárolódnak, nem a 64 KB-os adatszegmensben, így egy teljes
  256 × 192-es kép (48 KB) semmibe sem kerül az adatszegmensből.
* Első használatkor a kép bitmapként a VDP-hez kerül; utána a `draw_image`
  egyetlen rövid VDP-parancs, így az újrarajzolás gyors.
* Az átlátszó PNG képpontok (alfa < 128) nem rajzolódnak ki, így alattuk
  látszik a képernyő, mint a sprite-oknál.
* Az átlátszó képpont nélküli képet a könyvtár a VDP natív formátumában
  küldi el, ezt a VDP kb. 2-3-szor gyorsabban másolja. A nagy hátteret
  ezért érdemes átlátszatlan és átlátszó részekre vágni, ahogy az
  `examples/christmas.lz80n` teszi (a talajt és a hegyek, dombok alsó
  részét).
* A képpontok **tömörítve** kerülnek a programba, ha úgy kisebbek (a rajzolt,
  egyszínű részekből álló képek sokat fogynak: egy játék 407 KB
  helyett 200 KB). A forrásban semmit nem kell átírni: a kép tömörítve megy a
  VDP-hez, és az első használatkor a VDP bontja ki. Az Agonon futó fordító
  tömörítés nélkül tárolja a képeket.
* Az `image_width` és az `image_height` konstans.

**Csempék egy képből.** A `draw_image_part(img, x, y, sx, sy, w, h)` csak a
kép `w` × `h` méretű téglalapját rajzolja ki, amelynek bal felső sarka a
képben (`sx`, `sy`), a képernyőn (`x`, `y`) helyre. Így egy PNG egy játék
összes csempéjét tárolhatja, 8 × 8-asat, 16 × 16-osat vagy bármekkorát, és
bármelyik kirajzolható:

```lua
asset tiles = image("assets/tiles.png")         -- 16 x 16-os csempék, soronként 8
const PER_ROW = image_width(tiles) / 16

function put_tile(byte n, sword x, sword y)
    word sx = word(n % PER_ROW) * 16
    word sy = word(n / PER_ROW) * 16
    draw_image_part(tiles, x, y, sx, sy, 16, 16)
end
```

Az `x` és az `y` `sword`, a többi `word`. A részlet a képre és a
képernyőre vágódik, mint egy egész kép, és az átlátszó képpontjai is
kimaradnak. Az `examples/tiles.lz80n` egy csempekészletből rajzol térképet
hömpölygő folyóval.

### 16.2 Sprite-ok

A sprite-okat a VDP jeleníti meg: `sprite[0]` … `sprite[127]`.

```lua
sprite_load(0, sheet)              -- a minták feltöltése a 0. helytől
sprites_visible(true, false)       -- sprite-ok be
sprites_hardware(true)             -- hardveres sprite-ok (alapértelmezés)

sprite[0].position(152, 200)
sprite[0].show(0)                  -- 0. minta, látható

sprite[1].x = 60
sprite[1].y = 80
sprite[1].pattern = 2
sprite[1].mirror_x = true
sprite[1].scale = 1                -- 0..3: x1, x2, x4, x8
sprite[1].visible = true
sprite[1].update()                 -- a megváltozott mezők elküldése a VDP-nek
```

| Mező | Leírás |
|------|--------|
| `x`, `y` | pozíció (word, 0–511; a 448–511 a -64 … -1, épp a bal vagy a felső szélen túl). `L2_256`-ban a 256 × 192-es kép a 32, 32 pozíciónál kezdődik; a többi módban a (0, 0) a képernyő bal felső sarka |
| `pattern` | mintaszám |
| `visible`, `mirror_x`, `mirror_y`, `rotate` | bool |
| `scale` | 0–3 |
| `id` | a sprite sorszáma (csak olvasható) |
| `cols`, `rows` | méret mintákban, a `compose` állítja be (0: csatolt; csak olvasható) |

| Metódus | Leírás |
|---------|--------|
| `position(x, y)` | mozgatás és frissítés |
| `show(pattern)` | minta beállítása és megjelenítés |
| `hide()` | elrejtés |
| `update()` | a mezők elküldése a VDP-nek (csak ami változott) |
| `overlaps(other)` → bool | átfedik-e egymást a két sprite négyzetei? |
| `compose(cols, rows)` | egy nagy, `cols` × `rows` mintából álló sprite |
| `attach(dx, dy, pattern)` | az előtte lévő sprite részévé teszi |

* **Hardveres sprite-ok** (alapértelmezés): a VDP a kép minden sorára
  akkor teszi rá őket, amikor a képet kiküldi a képernyőre. A képhez nem
  nyúlnak, így bármennyi van belőlük, a VDP-nek nem jelentenek rajzolást
  (a `shooter1.lz80n` 77-et mozgat másodpercenként 60 képpel). Mindig a
  grafika és a szöveg fölött vannak; a nagyobb sorszámú a kisebb fölött.
  2.13.1-es vagy újabb VDP kell hozzájuk (legjobb a 2.16.0: a 2.15.0-n a
  firmware-frissítés lefagyhat, amíg hardveres sprite látszik); a régebbi
  VDP szoftveres sprite-ként kezeli őket. A VDP-nek egy sorra kevés ideje
  van: ha sok sprite van egymás mellett ugyanazokon a sorokon, a kép
  remeghet. Egy nagy figura ezért egyetlen sprite legyen `sprite_picture`-rel
  (lásd lejjebb), ne sok 16 × 16-osból rakd össze.
* A `sprites_hardware(false)` **szoftveres sprite-okra** vált, ezeket a
  VDP belerajzolja a képbe (a `sprites_hardware(true)` vissza); az eddig
  definiált és a később definiált sprite-okra is vonatkozik.
* A változások együtt, a következő `vsync()`-nél jelennek meg, így egy
  képkocka összes mozgása egyszerre látszik (egy hardveres sprite már a
  frissítésekor elmozdulhat).
* Az `update()` (és a `position`, a `show`, a `hide`) csak azt küldi el,
  ami a legutóbbi óta változott: a helyben maradó vagy rejtve maradó sprite
  nem terheli a VDP-t. A VDP képkockánként csak korlátozott számú parancsot
  bír (a valódi gépen kb. 70–80 rajzolóparancsot), így a sok sprite-os
  játékok tovább maradnak másodpercenként 60 képen. Egy sprite megtartja
  a VDP-n a mintáit, amelyeket már használt (legfeljebb 16-ot), így egy
  animáció újraküldés nélkül vált közöttük.
* Szoftveres sprite-ok kettős pufferelésű módban (`layer2_flip`): a VDP egyszer, a cserénél
  rajzolja bele a sprite-okat a képbe, a grafika és a szöveg fölé: a
  kép rajzolása közben a könyvtár csak a 0-s sprite-ot hagyja aktívan a
  VDP-n, mert az minden rajzolóparancs után újra kirajzolja az összes aktív
  sprite-ot. Ezért a 0-s sprite olyasmi legyen, ami többnyire rejtett
  (például egy robbanás). (Egyet sem hagyni nem lehet: ha a VDP sprite-listáját
  minden képkockában ki- és bekapcsoljuk, a VDP lefagyhat.)
* Szoftveres sprite-ok egy képernyőpufferrel: a VDP minden képkocka elején visszarakja, ami a
  sprite-ok alatt volt, és újra kirajzolja őket: az utolsó sprite-ot rakja
  vissza először, és az elsőt rajzolja ki először. Sok sprite-tal ez
  tovább tart, mint a képkocka üres sávja, ezért a kis sorszámú sprite-ok
  vannak a legrövidebb ideig eltűnve: ezeket a képernyő teteje felé járó
  sprite-ok kapják.
* Egy tükrözött, elforgatott vagy nagyított minta első használatkor saját
  VDP-bitmapet kap; utána nem kerül többe.
* A `palette` mező létezik, de nincs használva.

**Nagy sprite-ok.** A `sprite_picture(p, img)` egy egész képet tesz meg a
`p`-edik mintának (0–63), így egyetlen sprite bármekkora lehet 255 × 255
képpontig:

```lua
asset sleigh0 = image("assets/sleigh0.png")     -- 128 x 48
asset sleigh1 = image("assets/sleigh1.png")     -- a második mozdulat

sprite_picture(0, sleigh0)
sprite_picture(1, sleigh1)
sprite[1].position(60, 40)
sprite[1].show(0)                               -- show(1): a másik mozdulat
```

* A képernyő minden sorában egyetlen sprite-nak számít a VDP-n. Egy 8 × 3 kis
  sprite-ból álló szántól a valódi gépen remegett a kép, egyetlen nagy
  sprite-ként nem, és a program 24 mozgatás helyett egyet küld.
* Az átlátszó PNG képpontok átlátszók maradnak.
* A `mirror_x`, a `mirror_y`, a `rotate` és a `scale` nem hat rá, az
  `overlaps` és a `sprite_collision` pedig továbbra is 16 × 16-os négyzetnek
  veszi: hasonlíts téglalapokat a saját kódodban.
* Ha a képnek nincs átlátszó képpontja, ne rajzold ki `draw_image`-dzsel is:
  a VDP natív formátumú képe nem lehet sprite.

**Összetett sprite-ok.** A `sprite[n].compose(cols, rows)` egyetlen, 16 × 16-os
mintákból álló képpé fogja össze az `n`. sprite-ot és az utána következő
`cols * rows - 1` darabot. Ettől kezdve elég a `sprite[n]`-t kezelni: a többi vele
együtt mozog, jelenik meg, rejtőzik el, tükröződik, fordul és nő.

```lua
asset sheet = "assets/saucer.png"      -- 48 x 64: két kép, egyenként 3 x 2 minta
sprite_load(0, sheet)
sprites_visible(true, false)
sprite[1].compose(3, 2)                -- az 1..6. sprite, 48 x 32 képpont
sprite[1].position(100, 80)            -- a teljes kép bal felső sarka
sprite[1].show(0)                      -- a 0..5. minta
sprite[1].show(6)                      -- a második kép: a 6..11. minta
```

* **Melyiket válaszd?** A `sprite_picture` (fent) a VDP-nek egyetlen sprite és
  mozgatásonként egy parancs, a `compose` minden részre egy-egy, és ha sok
  sprite van egy sorban, remeghet a kép. A `compose` akkor jó, ha a nagy
  sprite-ot tükrözni, forgatni vagy nagyítani kell, vagy ha a program a Nexten
  is fut.
* A minták soronként követik egymást, ahogy a `sprite_load` feldarabol egy olyan
  PNG-t, amely éppen olyan széles, mint a nagy sprite.
* Az `x`, `y` minden irányban a bal felső sarok, az `overlaps` és a
  `sprite_collision` pedig a teljes téglalapot nézi.
* A `compose(1, 1)` bármelyik sprite-ot (egy részt is) újra önállóvá teszi. A
  többi rész csatolva marad: rejtsd el őket (`hide()`), vagy azokra is hívd meg.
* `L2_640` módban a részek nem érnek össze: ott a sprite helye duplázódik, a
  mérete nem.

A `sprite[n].attach(dx, dy, pattern)` egyetlen részt tesz bárhová, −128 … 127
képpontra az első sprite-tól; a `pattern` annak a mintájához adódik. A rész a
legközelebbi előtte lévő, nem csatolt sprite-hoz tartozik, ezért közvetlenül utána
következő sorszámot kapjon. Egy rész `position(dx, dy)`, `show(pattern)` és `hide()`
hívása csak azt a részt változtatja; a `mirror_x`, `mirror_y` és `rotate` (az `attach`
nullázza őket) a nagy sprite-éhoz adódik, az `overlaps` pedig vele `false`. Lásd:
`examples/composite.lz80n`.

### 16.3 Ütközésvizsgálat

```lua
if sprite_collision() then            -- átfedik-e egymást látható sprite-ok?
    for e = 1, 8 do
        if sprite[0].overlaps(sprite[e]) then
            -- a 0. sprite eltalálta az e-ediket
        end
    end
end
```

* `sprite[a].overlaps(sprite[b])` → bool: átfedik-e egymást a két sprite
  négyzetei (16 << `scale` képpont szélesek)? A mezőkből (`x`, `y`,
  `scale`, `visible`) dolgozik, így az `update()` nélkül beállított
  értékeket is látja. `false`, ha bármelyik sprite rejtett. Pontosabb
  találati téglalaphoz hasonlíts téglalapokat a saját kódodban, ahogy az
  `examples/shooter.lz80n` teszi.
* `sprite_collision()` → bool: átfedi-e egymást a látható sprite-ok
  bármelyik párja (a négyzeteik, mint az `overlaps`-nál)?

Lásd: `examples/sprites.lz80n`: egy osztály, amely sprite-okat irányít.

---

## 17. Hang és zene

A hangmodul a VDP hangrendszerének **9 csatornáját** használja (0–8):
négyszögjelet (vagy más hullámformát, `sound_wave`) a hangokhoz, zajt az
effektekhez. A dallamjelölés és a
hangjegyszámok szempontjából a csatornák három hármas csoportot alkotnak,
mint három hangchip: 0–2, 3–5 és 6–8.

### 17.1 Hangeffektek

```lua
beep(3, 60, 12)            -- 60-as hang (C5) a 3. csatornán 12 képkockáig; nem vár
tone(6, 300)               -- négyszögjel, periódus 300
volume(6, 12)              -- 0..15
noise(7, 18)               -- zaj a 7. csatornán
sound_off(6)
```

| Hívás | Leírás |
|-------|--------|
| `beep(ch, note, frames)` | egy hang lejátszása adott számú képkockáig, a háttérben |
| `tone(ch, period)` | négyszögjel; frekvencia = 109375 / periódus Hz (periódus 1–4095) |
| `noise(ch, period)` | zaj, periódus 0–31 (három csatornánként egy zajbeállítás) |
| `volume(ch, v)` | hangerő 0–15 |
| `sound_wave(ch, w)` | a csatorna hangjainak hullámformája: 0 négyszög (alapértelmezés), 1 háromszög, 2 fűrész, 3 szinusz |
| `sound_off(ch)` | egy csatorna elnémítása és a dallamának leállítása |
| `sound_reset()` | minden elnémítása |
| `note_period(n)` → word | az `n` hang periódusa |
| `playing(ch)` → bool | szól-e még hang vagy dallam |
| `ay_write(chip, reg, value)` | egy csatornacsoport (chip 0–2) regiszterének közvetlen írása: 0–5 a hangperiódusok, 6 a zajperiódus, 7 a keverő, 8–10 a hangerők |

A hangok számozása `n = oktáv × 12 + félhang`: C4 = 48, A4 = 57 (440 Hz),
C5 = 60.

A `sound_wave` a `tone`, a `beep` és a dallamok hangjára hat, és a következő
átállításig érvényes. A háromszög és a szinusz ugyanakkora hangerőn halkabb a
négyszögnél. A hangerő logaritmikus: a 12-es jóval halkabb a 15-ösnél.

Egy ereszkedő "lézer" hang, képkockánként frissítve:

```lua
byte laser = 15
word period = 40
while laser > 0 do
    vsync()
    tone(6, period)
    volume(6, laser)
    period += 25
    laser -= 1
end
sound_off(6)
```

### 17.2 Zene

```lua
play_loop(0, "o5 l12 e d c d e e e24 d d d24 e g g24")
play_loop(1, "o3 l24 c g c g c g < g > c")
play(2, "o4 l8 c e g >c")              -- egyszer
```

A dallamok jelölése a BASIC `PLAY` parancsához hasonló:

| Jel | Jelentés |
|-----|----------|
| `c d e f g a b` | hang. `#` vagy `+` = félhanggal fel, `-` = le. Utána szám = hossz képkockában: `c8`, `f#16` |
| `r` | szünet (ugyanazok a hosszszabályok) |
| `o4` | oktáv 0–8 (alapértelmezés 4) |
| `>` `<` | egy oktávval fel / le |
| `l10` | alapértelmezett hanghossz képkockában (alapértelmezés 10; 60 képkocka = 1 másodperc) |
| `v12` | hangerő 0–15 (alapértelmezés 12) |
| `~4` | lecsengés: minden hang hangereje 4 képkockánként eggyel csökken (`~0`, az alapértelmezés: nem csökken) |

A szóközök és más karakterek nem számítanak. Minden hang utolsó képkockája
néma, így az ismételt hangok külön hallatszanak.

A `play` és a `beep` **nem állítja meg a programot**. Egy LZ80N-ben írt
hangmeghajtó minden eltelt képkockára egyszer lépteti az összes csatornát; a
`vsync()`-ben fut (és a `pause`-ban és a `wait_key`-ben, amelyek hívják),
mert a VDP parancsfolyama megszakításból nem használható. Egy játék, amely
minden képkockában hívja a `vsync()`-et, ezért szünet nélkül hallja a
zenéjét.

**Zenélődoboz.** Lágy hullámforma és lecsengő hangok együtt harangszerűen
szólnak:

```lua
for ch = 0, 2 do sound_wave(byte(ch), 1) end    -- háromszög
play(0, "v15~4 o5 l16 e e e32 e e e32 e g c24 d8 e64")
play(1, "v12~5 o3 l32 c g c g c g c g")
play(2, "v11~4 o4 l16 r e r g r e r g r e r g r e r g")
```

A szólamok hullámformája legyen azonos, a lecsengésük hasonló, a kíséret pedig
legyen halkabb a dallamnál. Egy dallam legfeljebb 255 karakter, ezért a hosszú
dalt szakaszokra kell bontani: a következő szakaszt akkor indítsd minden
csatornán, amikor a `playing(0)` hamis.

Lásd: `examples/sound.lz80n`.

### 17.3 Minták (sample)

```lua
asset boom = "assets/boom.wav"
asset engine = "assets/engine.wav"

sample_play(boom)            -- egyszer
sample_loop(engine)          -- újra meg újra
if sample_playing() then ... end
sample_stop()

sample_loop(engine, 0)       -- három szólam: 0, 1 és 2
sample_play(boom, 1)         -- a motor szól tovább
if sample_playing(1) then ... end
sample_stop(0)               -- csak a motor
```

* A minta egy `.wav` fájl: tömörítetlen PCM, 8 vagy 16 bites, mono vagy
  sztereó, legfeljebb 65535 Hz. A fordító 8 bites monóvá alakítja (a
  csatornákat összekeveri), és megtartja a mintavételi frekvenciáját; a VDP
  ezen a frekvencián játssza le.
* A bájtjai a programkód után kerülnek, nem az adatszegmensbe. Az első
  `sample_play` vagy `sample_loop` átküldi a VDP-nek (egy hosszú mintánál
  ez eltart egy pillanatig); utána az indítás néhány VDP-parancs.
* Egyszerre három minta szólhat, mindegyik a saját **szólamán** (0, 1, 2;
  ez az utolsó argumentum, és ha elmarad, 0). Egy szólamon az új minta
  felváltja az ott szólót. A szólamok a 9., 10. és 11. hangcsatorna, így a
  17.1 és a 17.2 hangeffektjei és dallamai mellettük is megszólalnak.
* A `sample_playing(v)` igaz, amíg a `v` szólamon `sample_play`-jel indított
  minta nem ért a végére (képkockákban számolva), illetve `sample_loop`
  után a `sample_stop(v)`-ig. Argumentum nélkül a `sample_playing()` mindhármat
  nézi, a `sample_stop()` pedig mindhármat leállítja.
* Memória: egy másodperc 8000 Hz-en 8000 bájt. Effektekhez 8000–16000 Hz
  bőven elég.

### 17.4 Tracker-zene (`.pt3`)

```lua
asset tune = "assets/tune.pt3"

music_play(tune)             -- újra és újra (a modul ismétlési pontjától)
music_once(tune)             -- egyszer
if music_playing() then ... end
music_stop()
music_play(tune, 1)          -- a második csatornacsoporton (3-5)
```

* A `.pt3` fájl ProTracker 3 vagy Vortex Tracker II modul. A fordító egyszer
  végigjátssza, és minden lépés (másodpercenként 50) hangregisztereit a
  programkód után tárolja, csak azokat, amelyek változnak.
* A `vsync()` (és a `pause`, a `wait_key`) küldi el a változásokat a
  VDP-nek, hat képkockánként öt lépést, így a tempó a modulé. Az a program,
  amely minden képkockában meghívja a `vsync()`-et, szünet nélkül hallja.
* A második argumentum a háromcsatornás csoport (0–2, alapból 0): a 0–2.,
  3–5. vagy 6–8. csatorna. A többi csatornán a hangeffektek mellette
  szólnak; a zene csatornáin a `beep` és a `play` belezavar.
* Az Agonnak nincs AY-burkológörbéje: a burkológörbét használó szólam
  egyenletes hangerővel szól.
* A `music_stop()` és a `music_once` vége elnémítja a zene csatornáit.
* Az Agonon futó fordító (az IDE) még nem fogad `.pt3` fájlt.

Lásd: `examples/music.lz80n`.

---

## 18. A képkocka-megszakítás

```lua
word ticks = 0

interrupt frame             -- minden képkockában egyszer (másodpercenként 60-szor)
    ticks += 1
end
```

* A kezelő minden VBLANK-nél fut, a MOS saját kezelője előtt, minden
  regiszter mentésével. Utána a főprogram folytatódik.
* A kezelő legyen **rövid**.
* A kezelőből ne írj szöveget, ne rajzolj és ne szólaltass meg hangot: a
  VDP parancsfolyamán a főprogrammal osztozik.
* A kezelőből hívott függvényeket a főprogram nem hívhatja (statikus
  keretek, lásd 7.1).
* A program végén a kezelő kikerül.

---

## 19. Memória, far tömbök és fájlok

| Szerkezet | Leírás |
|-----------|--------|
| `memory[addr]` | egy bájt olvasása / írása az adatszegmens 16 bites címén |
| `addr(x)` → word | változó, tömb, elem vagy mező címe |
| `dma_copy(src, dst, len)` | memória másolása (`LDIR`) |
| `dma_fill(dst, len, value)` | memória kitöltése |

```lua
dma_copy(addr(level), addr(backup[0]), 256)
dma_fill(addr(map[0]), 256, 0)
byte first = memory[addr(map[0])]
```

A változók, tömbök és stringek egy **64 KB-os adatszegmensben** vannak
(`$040000`–`$04FFFF`, 22. fejezet), ezért a címük 16 bites.

### 19.1 `far` tömbök: adatok az adatszegmensen kívül

A nagy adatok az Agon többi memóriájában is lehetnek:

```lua
far byte level[22][720]                 -- 15840 bájt, az adatszegmensen kívül
far word scores[10000]
far fixed curve[] = {0.5, 1, 1.5, 2}    -- kezdőértékkel is
far byte map[64][64] = {{1, 1, 1}, {1, 0, 1}}

level[y][x] = 3
level[y][x + 1] += level[y][x]
scores[i] = scores[i - 1] + 10
```

* Elemtípus: `byte`, `sbyte`, `word`, `sword`, `fixed`, `long`,
  `fixed16`, `bool`, `string` és struktúrák (lásd lent); egy vagy több
  dimenzió; tömbönként legfeljebb 64 KB (egy string 65 bájt, így
  legfeljebb 1008 fér el). A legfelső szinten deklarálható.
* A tömbök a program után következnek a memóriában, `$0AF000`-ig (az Agon
  memóriájának vége a MOS-é és a `file_run`-é). A kezdőértékek a `.bin`
  fájl részei; a kezdőérték nélküli tömbök a program indulásakor
  nullázódnak.
* A `far noinit byte buf[60000]` nem nullázódik: amíg a program nem írja az
  elemeit, azok azt tartalmazzák, ami a memóriában volt. Nagy tömböknél,
  amelyeket olvasás előtt úgyis feltölt a program, megspórolja ezt az időt.
  Ilyen tömbnek nincs kezdőértéke.
* Egy elem ugyanúgy olvasható és írható, mint bármely tömbelem, 24 bites
  címmel: csak néhány órajelciklussal kerül többe, mint egy közönséges
  tömb. A képkocka-megszakítás kezelője is használhat `far` tömböt.
* `far` elem nem adható át referenciaként és nem használható `addr()`-ral;
  egy egész sor (`level[y]`) önmagában nem használható.

**Stringek.** Egy `far` string ugyanúgy használható, mint bármely
string; olvasáskor előbb egy ideiglenes helyre másolódik, ez egy 65 bájtos
másolásba kerül:

```lua
far string lines[] = {"Egy teremben vagy.", "Egy kapu vezet nyugatra."}
far string log[1000]

log[n] = "lepes " .. n
print(lines[room])
if find(log[k], "kapu") ~= NOT_FOUND then ... end
```

**Struktúratömbök.** Bármely struktúra lehet `far` elem:

```lua
struct Enemy
    sword x
    sword y
    byte hp = 3
    byte path[8]
end

far Enemy enemies[2000]                  -- 2000 * 13 bájt
far Enemy bosses[] = {{100, 50, 20}, {200, 50, 30}}

enemies[i].x += 2
enemies[i].path[k] = dir
if enemies[i].hp == 0 then ... end
```

* A mezők egyenként olvashatók és írhatók (`enemies[i].x`), vagy egy egész
  elem másolható: `Enemy e = enemies[i]`, `enemies[i] = e`,
  `enemies[i] = {10, 20}`, `enemies[j] = enemies[i]`. Ha egy ciklus több
  mezőt is módosít, gyorsabb kimásolni és visszamásolni az elemet, mint
  minden mezőhöz 24 bites címet számolni (lásd `examples/fireworks.lz80n`).
* Egy elem nem adható át függvénynek, és metódus sem hívható rajta: előbb
  másold egy közönséges változóba.
* A mezők alapértékei (`byte hp = 3`) a kezdőértékek, így egy ilyen tömb a
  `.bin` fájl része, mint a kezdőértékes tömbök (hacsak nem `far noinit`).

### 19.2 Fájlok az SD kártyán

A fájlmodul a MOS API-n keresztül olvas és ír fájlokat az SD kártyán. Akkor
része a programnak, ha az `file_` vagy `FILE_` kezdetű nevet használ.

| Függvény | Leírás |
|----------|--------|
| `file_open(name, mode)` → byte | fájl megnyitása: `FILE_READ`, `FILE_WRITE` (létrehozás vagy kiürítés) vagy `FILE_APPEND`; egy azonosító vagy `FILE_ERROR` |
| `file_close(h)` | fájl (vagy mappa) bezárása |
| `file_read(h, address, count)` → word | legfeljebb `count` bájt olvasása az `address` címre; a beolvasott szám, a végén 0 |
| `file_write(h, address, count)` → word | `count` bájt írása az `address` címről; a kiírt szám |
| `file_getc(h)` → word | a következő bájt, a végén `FILE_EOF` (pufferelt) |
| `file_seek(h, pos)`, `file_pos(h)` → long, `file_size(h)` → long | a pozíció és a méret |
| `file_exists(name)` → bool, `file_delete(name)` → bool | |
| `file_opendir(path)` → byte | mappa megnyitása (`"."`: az aktuális) a `file_readdir`-hez; azonosító vagy `FILE_ERROR` |
| `file_readdir(h, address)` → bool | a következő bejegyzés egy 280 bájtos pufferbe: attribútumok (4. bit: mappa), a név 0-val lezárva, idő, dátum (2 + 2 bájt), méret (4 bájt); a végén false |
| `file_exec(command)` → bool | MOS-parancs futtatása, pl. `file_exec("cd games")` |
| `file_run(name)` → bool | másik program indítása ennek a helyén (nem tér vissza; false, ha a fájl nincs meg) |
| `file_status` | az utolsó hívás MOS hibakódja (0: nincs hiba) |

```lua
byte h = file_open("scores.txt", FILE_WRITE)
if h ~= FILE_ERROR then
    string text = "hiscore " .. str(score) .. chr(10)
    file_write(h, addr(text) + 1, len(text))   -- a string bájtjai a hossza után jönnek
    file_close(h)
end

byte buf[280]
byte d = file_opendir(".")
while d ~= FILE_ERROR and file_readdir(d, addr(buf)) do
    -- buf[0]: attribútumok, buf[1..]: a név
end
if d ~= FILE_ERROR then file_close(d) end
```

A fájlnevek hosszú nevek is lehetnek, és mappát is tartalmazhatnak
(`levels/1.dat`). A címek az adatszegmens címei (bármely változó vagy tömb).

---

## 20. Beépített assembly

```lua
function beep_vdu()
    asm
        ld a,7                     ; VDU 7: csengő
        rst.lis $10
    end
end
```

* Az `asm` és az `end` közötti sorok változatlanul kerülnek a kimenetbe, és
  a beépített eZ80 assembler fordítja őket.
* A kód ADL módban fut, MB = `$04`-gyel: egy utasítás, amely 16 bites
  címmel olvas vagy ír memóriát (`ld a,(label)`, `ld (hl),a` …), az
  adatszegmenst éri el; az assembler `.SIS` utótagot tesz rá. 24 bites
  eléréshez írj `.lil`-t (`ld.lil a,(hl)`); a hívások, az ugrások és a verem
  24 bitesek.
* A MOS a `rst.lis $08` (API) és a `rst.lis $10` (VDU kimenet) utasítással
  érhető el.
* A fordító az utasítások között nem tart értéket regiszterben, így egy
  `asm` blokk szabadon használhatja az `AF BC DE HL IX IY` és az árnyék
  regisztereket.
* Az `SP`-t és a vermet egyensúlyban kell hagynia, az `MB`-t `$04`-en kell
  hagynia, és nem változtathatja meg a megszakítási módot.
* Bekapcsolt `vdu_batch` mellett előbb hívj `vdu_flush()`-t, vagy írj
  `call rt_vdu`-val (A = a bájt): a `rst.lis $10` megelőzné az összegyűjtött
  parancsokat.
* Használj lokális címkéket (`.loop`) vagy egyedi neveket.
* A peephole optimalizáló sosem változtat az `asm` blokkokon.

Egy változó címkéjét úgy találod meg, hogy `-S`-sel fordítasz, és megnézed
az `.asm` fájlt. A globálisok neve `g_<név>`, a paramétereké
`p_<függvény>_<név>`, a lokálisoké `l_<függvény>_<név>_<n>`.

---

## 21. Gyors kód írása

Az LZ80N natív kódra fordít, így a legtöbb program külön odafigyelés nélkül
is gyors. Ezek a szabályok akkor segítenek, amikor minden ciklus számít:

1. **A legkisebb típust használd.** A `byte` műveletek gyakran feleannyiba
   kerülnek, mint a `word` műveletek.
2. **A konstans szorzó és osztó olcsó.** Az `x * 10` eltolás és összeadás
   lesz. Az `x / 10` és az `x % 1000` (előjel nélkül) egy reciprokkal való
   szorzás lesz, osztóciklus nélkül. A kettő hatványai eltolássá és
   `&`-vé válnak.
3. **A változóval osztás a legdrágább alapművelet** (16 lépéses ciklus).
   Belső ciklusban kerüld.
4. **A ±1 lépésközű `for` ciklus** a leggyorsabb ciklus.
5. **A `fixed`-et válaszd az emulált lebegőpontos helyett.** A
   `fixed + fixed` egyetlen 16 bites összeadás.
6. **Rajzolj kevesebbet.** Minden rajzoló hívás egy VDP-parancs a soros
   vonalon: egy `fill_rect` sokkal olcsóbb sok `plot`-nál, és egy már a
   VDP-hez küldött kép (`draw_image`) egyetlen rövid parancs. Számold meg
   egy képkocka parancsait, és gyűjtsd őket (`vdu_batch`, 14.3).
7. **Kerüld a hosszú stringeket a belső ciklusokban.** Minden
   stringértékadás lemásolja a szöveget.
8. **Nézd meg a generált kódot.** Az `lz80nc -S` megírja az `.asm` fájlt, a
   forrássorokkal megjegyzésként.

### Sebességmérés

A `benchmarks/benchmark.lz80n` hét feladat idejét méri (ciklus,
aritmetika, prímszita, kiírás, stringek, négyzetgyök, képpontrajzolás). A
részletek és az eredmények a `benchmarks/README.md`-ben vannak.

---

## 22. Hogyan fut egy program

### 22.1 Indulás

1. A MOS a `.bin` fájlt a `$040000` címre tölti, és ADL módban elindítja.
2. A program elmenti a MOS-nak szükséges regisztereket, az `MB`-t `$04`-re
   (az adatszegmensre) állítja, és az adatszegmensben beállítja a vermet.
3. Megkeresi a MOS rendszerváltozóit és billentyűtérképét, kikapcsolja a
   szövegkurzort, fehér tintát állít be, és törli a képernyőt.
4. A kezdőérték nélküli `far` tömbök nullázódnak, és ha van
   képkocka-megszakítás, a kezelője beépül (ez előbb is futhat, mint hogy a
   főprogram beállítaná a globális változókat: addig 0 az értékük).
5. A program által használt könyvtári modulok inicializálódnak (hang,
   sprite-ok …); egy grafikát használó program átvált a képernyőmódjára.
6. Fut a főprogram.

Amikor a főprogram véget ér (vagy meghívja a `file_run`-t), a
képkocka-megszakítás kikerül, a kurzor visszakapcsol, és a program
visszatér a MOS-hoz.

### 22.2 Memóriatérkép

```
$040000         a MOS fejléc (jp az indulásra, "MOS" a $040040 címen)
$04xxxx         indítókód és futtatórendszer
                változók, tömbök, stringek (az adatszegmens: MB = $04,
                16 bites címek), utána a 4 KB-os verem
                a főprogram és a függvények (24 bites kód: túlnyúlhat a
                $050000 címen)
a kód után      képek (többnyire tömörítve), hangminták, zene és far tömbök
$0AF000         a file_run-é (a következő program betöltője)
```

Az adatszegmensben mindennek el kell férnie a 64 KB-ban: ha nem fér el, az
assembler hibával megáll. A kód, a képek és a `far` tömbök a memória többi
részét használhatják `$0AF000`-ig.

### 22.3 Szabványos modulok

Néhány könyvtár magában az LZ80N-ben készült (sprite-ok, grafikus
alakzatok, paletták, hang, fájlok). Csak akkor fordulnak bele a programba,
ha a program használja őket, így egy nem használt könyvtár nem foglal
memóriát. A soha meg nem hívott függvények is kimaradnak (az osztályok
metódusai bent maradnak).

### 22.4 A fordító

`lexer → parser → AST → típusellenőrzés és eZ80 kód → peephole optimalizáló
→ beépített eZ80 assembler → MOS .bin`.

A tesztkészlet (`cargo test`) kis programokat fordít, egy beépített
Agon-emulátorban futtatja őket (az eZ80 ADL módban, a MOS API, a VDP
szöveg-, grafika-, sprite- és hangparancsai, a billentyűzet és a
képkocka-megszakítás), és ellenőrzi a kimenetet, a képernyőt és a VDP-nek
küldött parancsokat.

---

## 23. Korlátok és tervek

Még nem támogatott:

* a változók, a stringek és a verem együtt több mint 64 KB-ja (a nagy
  táblák, a stringek és a struktúratömbök `far` tömbbe valók, 19.1)
* `.pt3` zene az Agonon futó fordítóban (az IDE-ben); az `lz80nc` fordítja
* tömörített képek az Agonon futó fordítóban: az változatlanul tárolja őket
* váltottsoros (interlaced) PNG-fájlok és 4096-nál több értékből álló
  kezdőérték-lista az Agonon futó fordítóban

Tervben: köztes reprezentáció és regiszterallokáció a kódgenerátorban (az
optimalizáló regiszter-gyorsítótára már most kihagyja azoknak az
értékeknek a betöltését, amelyek még egy regiszterben vannak).

---

## 24. Referenciatáblák

### 24.1 Beépített függvények

| Függvény | Fejezet |
|----------|---------|
| `print`, `write`, `at`, `ink`, `cls` | 11 |
| `key`, `kempston`, `any_key`, `wait_key` | 12 |
| `vsync`, `pause`, `frames`, `random`, `seed`, `border`, `cpu_speed` | 13 |
| `layer2_clear`, `layer2_flip`, `layer2_mode`, `layer2_width`, `layer2_height`, `layer2_scroll`, `band_scroll`, `vdu_batch`, `vdu_flush`, `vdp_sync`, `plot`, `point`, `hline`, `vline`, `line`, `rect`, `fill_rect`, `circle`, `fill_circle`, `ellipse`, `fill_ellipse`, `triangle`, `fill_triangle`, `rgb`, `layer2_visible` | 14 |
| `draw_image`, `draw_image_part`, `image_width`, `image_height` | 14, 16 |
| `palette`, `palette9`, `palette_select`, `rgb9` | 15 |
| `sprite_load`, `sprite_picture`, `sprites_visible`, `sprites_hardware`, `sprite[n]`, `sprite_collision` | 16 |
| `beep`, `tone`, `noise`, `volume`, `sound_off`, `sound_reset`, `play`, `play_loop`, `playing`, `sound_wave`, `note_period`, `ay_write` | 17 |
| `sample_play`, `sample_loop`, `sample_stop`, `sample_playing` | 17.3 |
| `music_play`, `music_once`, `music_stop`, `music_playing` | 17.4 |
| `memory[]`, `addr`, `dma_copy`, `dma_fill`, `far` tömbök | 19 |
| `file_open`, `file_close`, `file_read`, `file_write`, `file_getc`, `file_seek`, `file_pos`, `file_size`, `file_exists`, `file_delete`, `file_opendir`, `file_readdir`, `file_exec`, `file_run` | 19.2 |
| `len`, `sub`, `find`, `val`, `str`, `asc`, `chr`, `upper`, `lower` | 9 |
| `abs`, `min`, `max`, `clamp`, `sqrt`, `sin`, `cos`, `atan2`, `round` | 10 |

### 24.2 Beépített konstansok

| Konstansok | Értékek |
|------------|---------|
| `BLACK BLUE RED MAGENTA GREEN CYAN YELLOW WHITE` | 0–7 |
| `BRIGHT_BLACK` … `BRIGHT_WHITE` | 8–15 |
| `KEY_A` … `KEY_Z`, `KEY_0` … `KEY_9`, `KEY_SPACE`, `KEY_ENTER`, `KEY_CAPS`, `KEY_SYM` | billentyűkódok |
| `JOY_RIGHT JOY_LEFT JOY_DOWN JOY_UP JOY_FIRE JOY_FIRE2` | joystick bitek |
| `NOT_FOUND` | 255 |
| `TRANSPARENT` | `$E3` |
| `PAL_LAYER2` | a paletta |
| `L2_256 L2_320 L2_640 L2_200` | képernyőmódok |
| `FILE_READ FILE_WRITE FILE_APPEND FILE_ERROR FILE_EOF` | fájlok |

### 24.3 Példaprogramok

| Fájl | Mit mutat |
|------|-----------|
| `hello.lz80n` | számok, függvények, `for`, színek |
| `move.lz80n` | billentyűzet és joystick, `at` |
| `classes.lz80n` | struktúrák, osztályok, metódusok, objektumtömbök |
| `inherit.lz80n` | konstruktorok, öröklődés, struktúra visszatérési értékek, struktúralisták |
| `text.lz80n` | szövegkiírás, 16 szín |
| `editor.lz80n` | egyszerű szövegszerkesztő: 80 oszlop 640 × 240-ben (8 × 8-as betűk keskeny pixelekből) vagy 320 × 240-ben (4 × 8-as VDP-font, `VDU 23,0,&95`), a MOS billentyűeseményei, fájlok |
| `layer2.lz80n` | rajzolás, szöveg és sprite-ok a grafika fölött |
| `math.lz80n` | `fixed`, `sin`/`cos`/`atan2`/`sqrt`, kettős pufferelés |
| `palette.lz80n` | színciklus |
| `hires.lz80n` | a 320 × 240-es és a 640 × 240-es mód, palettaváltás |
| `scroll.lz80n` | a 320 × 200-as mód, `layer2_scroll`, hangminták két szólamon |
| `fireworks.lz80n` | 3000 szikra egy `far` struktúratömbben, egész elemek másolása |
| `christmas.lz80n` | karácsonyi demó: öt parallax sáv, amelyet a VDP tol el (`band_scroll`, csak a beúszó csík rajzolódik), kettős pufferelés és gyűjtött parancsok (60 FPS az Agonon), hardveres sprite-okból álló szán, hold és hó, zene, FPS a felső sorban |
| `fps.lz80n` | FPS-mérő a valódi Agonhoz: induláskor tizenkét beállítást mér (dobozok, hardveres vagy szoftveres VDP-sprite-ok, `vsync()` be / ki, gyűjtéssel vagy anélkül), és táblázatban mutatja a másodpercenkénti képeket, valamint hogy egy kép mennyi időt tölt rajzolással, a `vsync()`-ben és a `layer2_flip()`-ben; utána a dobozok és a sprite-ok kézzel állíthatók |
| `strings.lz80n` | stringek és stringfüggvények, futó felirat |
| `tables.lz80n` | tömb-kezdőértékek: menü, oszlopdiagram és színtáblák, `/=` `%=` |
| `life.lz80n` | életjáték 2D tömbökön, 2D kezdőértékek |
| `shapes.lz80n` | körök, ellipszisek, vágás, kettős pufferelés |
| `images.lz80n` | PNG képek, átlátszóság |
| `tiles.lz80n` | egy kép csempéiből rajzolt térkép, `draw_image_part` |
| `banks.lz80n` | `far` tömbök: 16 KB-os barlangtérkép az adatszegmensen kívül |
| `bignum.lz80n` | `long` és `fixed16`: nagy pontszámok, 12!, egy ágyúgolyó pályája |
| `recursion.lz80n` | rekurzió: fraktálfa, Hanoi tornyai, kölcsönös rekurzió |
| `modules.lz80n` | egy program három fájlban: `include`, `lib/screen.lz80n`, `lib/ball.lz80n` |
| `shooter.lz80n` | kis űrlövölde: képből kivágott játékos, ötféle 16x16-os pixel-art ellenfél, csillagok, hang, FPS a felső sorban; gyűjtött parancsok, a csere a `vsync()` előtt (57–60 FPS az Agonon) |
| `shooter1.lz80n` | ugyanez a játék egy képernyőpufferrel (`layer2_flip` nélkül): a csillagok is hardveres sprite-ok, összesen 77, így a program csak sprite-okat mozgat, a képbe semmit sem rajzol |
| `music.lz80n` | ProTracker 3 zene (`music_play`, `music_once`, `music_stop`) |
| `sound.lz80n` | háttérzene, `beep`, hangeffektek |
| `sprites.lz80n` | sprite-ok, PNG erőforrások |
| `composite.lz80n` | több sprite-ból álló nagy sprite (`compose`, `attach`) |
| `benchmarks/benchmark.lz80n` | sebességmérés |

---

## 25. A fordító és az IDE az Agonon

Az LZ80N magán az Agonon is fut: a fordító is LZ80N-ben készült, és az
`lz80nc` lefordítja az Agonra.

```sh
lz80nc --export-selfhost /path/lz80n   # a programok, a futtatórendszer fájljai, a kézikönyv
```

Másold a mappát az SD kártyára, majd a MOS promptnál:

```
cd lz80n
load ide.bin
run
```

A mappában van az öt program (`ide.bin`, `lexer.bin`, `assets.bin`,
`codegen.bin`, `asm.bin`), a `lib/`-ben a futtatórendszer, a modulok és a
kézikönyv, az `src/`-ben a fordító forrása. Egy program include-jai és
erőforrásai a saját mappájához képest értendők.

A kiadás `lz80n-<verzió>-agon-sdcard.zip` csomagjában ez a mappa készen
benne van, és az AC, az Agon Commander (kétpaneles fájlkezelő) is
`bin/ac.bin` néven: csomagold ki az SD kártyára, és a MOS promptnál az `ac`
elindítja.

### 25.1 Az LZ80N IDE

Az `ide.bin` teljes képernyős szerkesztő 80 × 30-as szöveges módban
(640 × 240, 16 szín; a Ctrl+5 vált 80 × 60-ra és vissza): menük (File, Edit, Search, Build, Help), legfeljebb
négy megnyitott fájl fülekben, szintaxiskiemelés, sorszámok, görgetősáv,
állapotsor, és az egér a VDP mutatójával (kattintás, húzással kijelölés,
dupla kattintás egy szóra, egy sorszámra kattintva az egész sor, egy fülre
kattintva a fájlja, a jobb gomb menüt nyit, a görgetősáv lapoz és húzható).
Nyitóképpel indul (Help -> About újra megmutatja).

| Billentyűk | |
|------------|---|
| kurzorbillentyűk, Page Up / Page Down | mozgás |
| Home / End | a sor eleje / vége |
| Ctrl + Home / Ctrl + End (vagy Ctrl + kurzor fel / le) | a szöveg eleje / vége |
| Backspace / Delete | törlés visszafelé / előre |
| F10 | a menük |
| Esc | mégse |
| Tab | a kurzor előtti név befejezése; máshol a sorok beljebb húzása |
| Shift + Tab | a sorok kijjebb húzása |
| Ctrl + SPACE | a kurzor előtti név befejezése |
| F1 | a kézikönyv a kurzor alatti szónál |
| Ctrl + N O S Q | új, megnyitás (fájlböngésző), mentés, bezárás |
| Ctrl + Shift + Q | kilépés a MOS-ba |
| Ctrl + W / Ctrl + 1 2 3 4 | a következő megnyitott fájl / az adott fül fájlja |
| Ctrl + Z / Ctrl + Y | visszavonás / újra |
| Ctrl + M A C X V K | jelölés, mindent kijelöl, másolás, kivágás, beillesztés, a sor törlése |
| Ctrl + - | a sorok megjegyzésbe tétele |
| Ctrl + I | a kód formázása |
| Ctrl + F J P E G | keresés, következő, előző, csere, ugrás egy sorra |
| Ctrl + D / Ctrl + U | a kurzor alatti szó definíciója / a függvények |
| Ctrl + 9 / Ctrl + 0 | könyvjelző be / ki, a következő könyvjelző |
| Ctrl + B / Ctrl + R | fordítás / fordítás és futtatás |
| Ctrl + 5 | 28 vagy 58 sornyi szöveg a képernyőn |
| Ctrl + L / Ctrl + H | a fordítás kimenete / a kézikönyv a kurzor alatti szónál |
| Ctrl + Shift + P M E F O | projekt mentése, főprogram, export, keresés minden fájlban, a sorban megnevezett fájl megnyitása |

**Fájlok.** Legfeljebb négy fájl lehet nyitva; a füleik a menüsor jobb
oldalán vannak (a megnyitott kiemelve, a változott fájl után `*`, a
főprogram zárójelben). A File -> New (Ctrl+N) és az Open (Ctrl+O) új fület
nyit; egy már megnyitott fájlnál csak a füle jelenik meg. A Ctrl+W a
következő fülre, a Ctrl+1–4 az adott fülre lép, egy fülre kattintás is. A
File -> Close (Ctrl+Q) bezárja a fájlt. Egy változott fájl előbb kérdez:
**Save the changes?** Y menti (egy új fájl nevet kér), N eldobja a
változásokat, Esc mégse. Négy nyitott fájlnál a New és az Open a
megnyitott fájl helyére tölt, ugyanezzel a kérdéssel. A File -> Exit (Ctrl+Shift+Q)
kilép a MOS-ba, és minden változott fájlnál ugyanezt kérdezi. A File -> Save all
minden névvel rendelkező fájlt ment. Egy fájl első mentése egy futásban a
régit `név.bak` néven megtartja. A File -> Recent files az utolsó 8
megnyitott fájlt sorolja fel (az `ide.rec`-ben). Egy fájl legfeljebb
2000 soros lehet; a megnyitott fájlok szövege együtt 160 KB-on osztozik
(egy sor minden megkezdett 64 karaktere 64 bájtot foglal: szokásos hosszú
sorokkal együtt kb. 2500 sor). Az a fájl, amely nem fér be, csak részben
töltődik be, és az IDE nem menti és nem fordítja: zárj be egy fájlt, és
nyisd meg újra.

**A képernyő** 28 sort mutat magas betűkkel, vagy 58-at fele olyan magas
betűkkel: Edit -> 58 lines / 28 lines (Ctrl+5). A választást az IDE az
`ide.cfg`-ben őrzi meg.

**Visszavonás.** Az Edit -> Undo (Ctrl+Z) visszavonja az utolsó változást,
az Edit -> Redo (Ctrl+Y) újra elvégzi; az IDE 4 KB változást őriz meg. A
gépelés szavanként vonódik vissza, egy törléssorozat egyszerre, a többi
parancs (beillesztés, kivágás, mindent cserél, formázás ...) egyenként. Ha a
változások a mentett szövegig vonódnak vissza, a `*` eltűnik. Ennél
nagyobb változás nem vonható vissza (az állapotsor jelzi).

**Gépelés.** Az ENTER megtartja a sor behúzását, egy blokk első sora után
(`function`, `if ... then`, `else`, `while ... do`, nyitott zárójel ...)
eggyel (4 szóközzel) többet. Az egyedül begépelt `end`, `else` vagy
záró zárójel visszaugrik a blokkja behúzására. Az Edit -> Indent (Tab) és
Unindent (Shift+Tab) a kijelölés (vagy a kurzor sorának) sorait 4 szóközzel
mozgatja; az Edit -> Comment (Ctrl+-) `-- `-t tesz eléjük, vagy elveszi,
ha mindegyiken ott van.

**Nevek befejezése.** A Tab (vagy Ctrl+SPACE) egy név első betűi után beírja a többit, vagy
listát mutat az így kezdődő nevekről, a függvényeket a paramétereikkel: a
kurzorbillentyűk választanak, az ENTER beírja, további betűkre a lista
szűkül, az Esc bezárja. Ismeri a könyvtárat, a megnyitott fájlokat és amit azok
beszúrnak (`include`), pont után pedig a változó mezőit és metódusait. Ha egy
pillanatra megállsz a gépeléssel, az utolsó sor megmutatja, mit vár a kurzor
körüli függvény (a soron következő paraméter kiemelve), vagy a könyvtár így
kezdődő neveit. Ahol nem kezdődik név, a Tab behúzza a sort.

**Keresés.** A Find (Ctrl+F) kijelöli a találatot (gépeléssel felülírható);
a Ctrl+J és a Ctrl+P a következőt és az előzőt keresi, a szöveg végén
körbefordulva. A betűk kis- és nagybetűtől függetlenül egyeznek, hacsak a
Search -> Match case nincs bekapcsolva. A Replace (Ctrl+E) bekéri a
szöveget és az újat, aztán minden találatnál: Y cseréli, N a következőre
lép, A mindet cseréli a szövegben, Esc megáll. A Search -> Definition
(Ctrl+D) a kurzor alatti szót definiáló `function`, `struct`, `class`,
`interrupt`, `const` vagy `asset` sorra ugrik: ebben a fájlban, a többi
megnyitott fájlban, aztán a program által beemelt fájlokban (fülben
megnyitva). A Search -> Functions (Ctrl+U) felsorolja a fájl függvényeit,
struktúráit, osztályait és megszakításkezelőit; az ENTER odaugrik. A
könyvjelzőket (Ctrl+9 be- vagy kikapcsol egyet, Ctrl+0 a következőre ugrik)
`>` jelzi a sorszámoknál. A kurzornál álló zárójel és a párja, valamint egy
blokkszó (`function`, `if`, `do` ... és az `end`-je) kiemelődik.

**Fordítás** (Build -> Compile, Ctrl+B): menti a változott fájlokat, és
elindítja a fordítót; az eredménnyel és ugyanazokkal a megnyitott
fájlokkal tér vissza az IDE-be (egy új fájl szövege is megmarad). A
lefordított program a főfájl, ha a megnyitott fájlt az emeli be, különben
a megnyitott fájl. Munka közben a fordító egy ablakban mutatja az üzeneteit
(és a lépések idejét); az IDE utána újra megmutatja őket (Build -> Build
output, Ctrl+L). A hiba piros, és a kurzort a sorára teszi (beemelt fájlnál
fülben megnyitja azt). A **Compile & run** el is indítja a programot, ha
lefordult; amikor a program véget ér, kiírja: „Press a key to go
back”, és egy billentyű után visszatér az IDE, a fájlokkal úgy, ahogy voltak.
(A soha véget nem érő programból csak reset visz vissza.)

**Projektek.** A projekt összefogja, ami egy programhoz tartozik: a
főprogramot, a megnyitott fájlokat és mindegyikben a kurzor sorát. A File ->
Save project (Ctrl+Shift+P) először nevet kér, és kiírja a `név.prj` fájlt; ezt
ugyanúgy kell megnyitni, mint a többit (File -> Open, Recent files), és minden
úgy jön vissza, ahogy volt. Amíg nyitva van egy projekt, az állapotsor mutatja
a nevét, a fordítás és a futtatás pedig mindig a főprogramot veszi, bármelyik
fájlban állsz. A Build -> Main program (Ctrl+Shift+M) a megnyitott fájlt teszi meg
főprogramnak. A File -> Close project menti a fájlokat és a projektet, aztán
bezárja őket. A projektfájl szöveg, az útvonalak a saját mappájától indulnak,
ezért a mappa áthelyezhető és másolható.

**A kész program.** A Build -> Export (Ctrl+Shift+E) lefordítja a programot, és a
saját nevén a forrása melletti `export` mappába teszi (a `game/main.lz80n`-ből
`game/export/main.bin` lesz), a forrás melletti `data` mappa másolatával
együtt, ha van ilyen: ide tedd azokat a fájlokat, amelyeket a program futás
közben nyit meg. Az `asset`-tel megadott képek és hangok már a programban
vannak.

**Keresés minden fájlban.** A Search -> In all files (Ctrl+Shift+F) a
főprogramban, minden általa beemelt fájlban és a megnyitott fájlokban keres
egy szöveget, és felsorolja a sorokat (legfeljebb 255-öt); az ENTER odaugrik.
A változott fájlokban azt keresi, ami a képernyőn van.

**Amit a sor megnevez.** A Search -> File in line (Ctrl+Shift+O) megnyitja azt a
fájlt, amelynek a neve idézőjelben áll a kurzor sorában: a beemelt forrás
fülön nyílik meg, a `.png` kép és a `.spr` lap megjelenik, a `.wav` megszólal; utána egy
billentyű visszahozza az IDE-t.

**Edit -> Format code** (Ctrl+I): minden sort a blokkjai szerint húz be,
szintenként 4 szóközzel: a `function`, `if`, `while` / `for` ... `do`,
`struct`, `class`, `interrupt` és `asm` szintet nyit, az `end` zárja, az
`else` és az `elseif` egy szinttel kijjebb áll, a nyitott zárójelen belüli
sorok (egy több soros `{...}` lista) eggyel beljebb. A sorvégi szóközöket is
eltávolítja. Az `asm` blokk sorai maradnak, ahogy vannak; a stringek és a
megjegyzések nem számítanak. Az állapotsor megmondja, hány sor változott,
vagy hogy egy blokk vagy zárójel nincs lezárva.

**File -> Open** fájlböngésző: egy mappa almappái és programfájljai
(`.lz80n`, `.asm`, `.txt`, `.md`, `.bas`, `.log`) a méretükkel, elöl a
mappák; az ENTER vagy a dupla kattintás megnyit egyet, egy betű az azzal
kezdődő nevekre ugrik, a `<type a name>` nevet kér.

A **Help -> Language manual** a nyelvi súgót nyitja meg (angolul): témánként
egy oldal (típusok, szövegek, rajzolás, hang, fájlok, hibaüzenetek, receptek
...), ahol minden függvénynek, kulcsszónak és konstansnak van leírása,
paraméterlistája és egy kis példaprogramja, utánuk a kézikönyv fejezetei. A
balra / jobbra az előző / következő témára lép, az ENTER megnyitja, amit a sor
megnevez (a tartalom egy sorát, a „See also” alatti szót), a Backspace
visszalép, a C a tartalmat, az I az összes szó mutatóját mutatja, az F minden
témában keres, az N újra keresi. Az F1 (vagy Ctrl+H) a kurzor alatti szó súgóját
nyitja meg. A témák fájlok az SD-kártyán (`lib/help/`), a memóriában mindig
csak az éppen látható van. A menüből ott nyílik meg újra, ahol bezártad.
Egérrel: a felső sáv (Back, Contents, Index, Find, Previous, Next, Close),
egy sorra másodszor kattintva megnyílik, a jobb gomb visszalép.

### 25.2 A fordítás lépései

A fordító lépésekben fut, mindegyik egy MOS-program, amely elindítja a
következőt: `lexer.bin` (tokenek, include-ok és modulok) -> `assets.bin`
(képek, sprite-minták és hangminták; csak ha a programnak vannak erőforrásai) ->
`codegen.bin` (az assembly, `out.asm`) -> `asm.bin` (a program, a forrása
nevén és mellette: az `examples/christmas.lz80n`-ből
`examples/christmas.bin` lesz; IDE nélkül `out.bin`). Kézzel, az
IDE nélkül: mentsd a programot `in.lz80n` néven, aztán

```
load lexer.bin
run
```

A hibák a `codegen.err`, az `asm.err` vagy az `assets.err` fájlba kerülnek;
a `build.log` a lépések üzeneteit tartalmazza, amelyek a képernyőn is
megjelennek. Egy kis program kb. 1,5 másodperc (plusz a lépések betöltése
az SD kártyáról). A futtatórendszer magja előre lefordítva érkezik
(`lib/rt_core.bin`), így az assembler csak a programot és a
futtatórendszer általa használt részeit fordítja le. Csak azok a függvények fordulnak le,
amelyeket a program meghívhat (egy modulban sok olyan van, amit nem
használ), és a szabványos modulok tokenizálva érkeznek (`lib/*.tok`).

Korlátok: egy program legfeljebb 8000 token, 5200 szintaxisfa-csomópont,
1500 név és 14000 bájtnyi név és szöveg lehet, az általa használt
modulokkal együtt (a fordító saját forrása ennél nagyobb: az Agonon nem
tudja lefordítani önmagát). A példák beleférnek: a legnagyobbaknak kb. 9000
bájt kell.

A nyelv ugyanaz, mint az `lz80nc`-vel a PC-n (a részleteket a
`selfhost/README.md` sorolja fel).
