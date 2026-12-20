## Structs and classes

Your own types: several values together, with or without functions.

### `struct`

A group of fields under one type name, which starts with a capital letter.

```lua
struct Vec
    sword x
    sword y
end
struct Player
    Vec pos
    byte hp = 100           -- the starting value
    byte items[4]
end

Player p
p.pos.x = 120
p.items[2] = 7
Player q = p                -- copies every field
q.hp -= 30
print(p.hp, q.hp, q.pos.x)  --> 100 70 120
```

* Fields: numbers, `bool`, `string`, arrays with constant sizes, and structs declared before.
* `a = b` copies the whole struct. As a parameter it is passed by reference.
* Starting values are constants, and only number fields have them.

See also: `class`, `function`, `far`

### Struct values

`{...}` lists the fields in their order; the type name called like a function does the same.

```lua
struct Vec
    sword x
    sword y
end
function add(Vec a, Vec b) -> Vec
    return Vec(a.x + b.x, a.y + b.y)
end
Vec a = {3, 4}
Vec path[] = {{1, 2}, {5}}          -- missing fields: 0
Vec c = add(a, {10, 10})
print(c.x, c.y, path[1].x)          --> 13 14 5
```

* A result must be stored before its fields can be used: `add(a, b).x` is an error.

See also: `init`, `struct`

### `class`, `self`

A struct with functions of its own (methods). Inside a method `self` is the object.

```lua
class Counter
    word n
    byte step = 1

    function tick() -> word
        self.n += self.step
        return self.n
    end
end
Counter c
Counter many[4]             -- arrays of objects work too
c.step = 5
c.tick()
many[2].tick()
print(c.tick(), many[2].n)  --> 10 1
```

* Fields are always written as `self.field` inside a method.
* A method call is a direct call, as fast as a function.

See also: `struct`, `init`, `extends`

### `init`

A method with this name is the constructor: it runs when the type name is called.

```lua
class Ship
    sword x
    byte hp = 3
    function init(sword x)
        self.x = x * 2
    end
end
Ship s = Ship(40)
print(s.x, s.hp)            --> 80 3
```

* First the starting values of the fields are stored, then `init` runs.
* `Ship s` alone does **not** call `init`: only the starting values are set.

See also: `class`, `super`

### `extends`, `super`

`class B extends A` gives B all fields and methods of A. `super.method()` calls the parent's version.

```lua
class Shape
    byte size
    function init(byte s) self.size = s end
    function name() -> string return "shape" end
end
class Box extends Shape
    byte colour
    function init(byte s, byte c)
        super.init(s)
        self.colour = c
    end
    function name() -> string return "box of " .. self.size end
end
Box b = Box(8, 2)
print(b.name(), b.colour)   --> box of 8 2
```

* The parent is declared first. A method with the same name replaces the parent's.
* A `Box` can be given where a `Shape` is expected, but the function then calls the methods of `Shape`: which method runs is decided when compiling (no virtual functions).

See also: `class`, `init`
