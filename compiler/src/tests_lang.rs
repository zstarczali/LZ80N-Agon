//! The language on the Agon: programs compiled for the Agon run on the
//! built-in Agon (agon_emu) and print what they should.

use crate::agon_emu::{Agon, Mos};
use std::collections::HashMap;
use std::path::PathBuf;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples")
}

fn compile(src: &str) -> Result<String, Vec<crate::diag::Diag>> {
    crate::compile_for(src, None, true, &examples())
}

fn ok(src: &str) -> String {
    match compile(src) {
        Ok(a) => a,
        Err(e) => panic!("unexpected errors: {:?}", e.iter().map(|d| d.to_string()).collect::<Vec<_>>()),
    }
}

fn err(src: &str) -> String {
    match compile(src) {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n"),
    }
}

/// The MOS executable and its symbols.
fn build_opts(_name: &str, src: &str, _bank_all: bool) -> Option<(Vec<u8>, HashMap<String, u32>)> {
    let asm = ok(src);
    let out = match crate::asm::assemble(&asm, &examples()) {
        Ok(o) => o,
        Err(e) => panic!(
            "assembler failed:\n{}\n--- asm ---\n{asm}",
            e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")
        ),
    };
    let syms = out.symbols.iter().map(|(k, v)| (k.clone(), *v as u32)).collect();
    Some((out.bin.expect("no MOS executable"), syms))
}

/// A machine with the program loaded, its printing watched.
fn machine(bin: &[u8], syms: &HashMap<String, u32>, files: &[(&str, &[u8])]) -> Agon {
    let mut m = Agon::new(bin, Mos::with_files(files));
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    m
}

/// Run a program on the Agon and return everything it printed.
fn run_opts(name: &str, src: &str, bank_all: bool, setup: impl FnOnce(&mut Agon)) -> Option<(String, Agon)> {
    let (bin, syms) = build_opts(name, src, bank_all)?;
    let mut m = machine(&bin, &syms, &[]);
    setup(&mut m);
    if let Err(e) = m.run(2_000_000_000) {
        panic!("emulator: {e}\noutput so far:\n{}", m.printed);
    }
    Some((m.printed.clone(), m))
}

fn run_with(name: &str, src: &str, setup: impl FnOnce(&mut Agon)) -> Option<(String, Agon)> {
    run_opts(name, src, false, setup)
}

fn run(name: &str, src: &str) -> Option<String> {
    run_with(name, src, |_| {}).map(|r| r.0)
}

/// Assert the printed output.
fn expect(name: &str, src: &str, want: &str) {
    if let Some(out) = run(name, src) {
        assert_eq!(out, want, "program:\n{src}");
    }
}



fn assembles(name: &str, src: &str) {
    build_opts(name, src, false);
}

fn write_test_png(name: &str) -> PathBuf {
    // 32x16 sheet = 2 patterns: left red square with transparent corner,
    // right solid colour that maps to $E3 (must be nudged to $E2)
    let (w, h) = (32u32, 16u32);
    let mut rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let px = if x < 16 {
                if x == 0 && y == 0 { [0, 0, 0, 0] } else { [255, 0, 0, 255] }
            } else {
                [0xE0, 0x00, 0xC0, 255]
            };
            rgba.extend_from_slice(&px);
        }
    }
    let dir = std::env::temp_dir().join("lz80nc_assets");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, crate::assets::encode_png(w, h, &rgba)).unwrap();
    path
}

fn include_compile(name: &str, files: &[(&str, &str)]) -> (PathBuf, Result<String, Vec<crate::diag::Diag>>) {
    let dir = std::env::temp_dir().join(format!("lz80nc_inc_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    }
    let main = dir.join("main.lz80n");
    let src = std::fs::read_to_string(&main).unwrap();
    let r = crate::compile_for(&src, Some(&main), true, &dir);
    (dir, r)
}

/// Run with these files on the SD card: the output and the files at the end.
fn run_sd(name: &str, src: &str, files: &[(&str, &[u8])]) -> (String, Mos) {
    let (bin, syms) = build_opts(name, src, false).unwrap();
    let mut m = machine(&bin, &syms, files);
    if let Err(e) = m.run(2_000_000_000) {
        panic!("emulator: {e}\noutput so far:\n{}", m.printed);
    }
    (m.printed.clone(), std::mem::take(&mut m.mos))
}

/// The programs of the language help (docs/help): all of them compile, and
/// those with `-->` comments print what these say.
#[test]
fn help_examples() {
    let mut bad = vec![];
    for (page, n, src) in crate::helpfiles::examples() {
        let name = format!("{page}, program {n}");
        let want = crate::helpfiles::example_output(&src);
        let r = std::panic::catch_unwind(|| match &want {
            Some(_) => run_sd("help", &src, &[]).0,
            None => {
                build_opts("help", &src, false);
                String::new()
            }
        });
        match (r, want) {
            (Err(e), _) => {
                let m = e.downcast_ref::<String>().map(|s| s.chars().take(300).collect::<String>()).unwrap_or_default();
                bad.push(format!("{name}: {m}"));
            }
            (Ok(got), Some(want)) => {
                let got: Vec<&str> = got.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
                if got.join("\n") != want {
                    bad.push(format!("{name}: printed {got:?}, not {want:?}"));
                }
            }
            _ => {}
        }
    }
    assert!(bad.is_empty(), "{} bad examples:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn spec_variables_and_loops() {
    assembles(
        "spec_vars",
        r#"
byte lives = 3
word score = 0
const speed = 2

if score > 100 then
    lives += 1
end

for i = 0, 9 do
    print(i)
end

while lives > 0 do
    lives -= 1
end
"#,
    );
}

#[test]
fn spec_function_widening() {
    let asm = ok(r#"
function add(byte a, byte b) -> word
    return a + b
end
word r = add(200, 100)
print(r)
"#);
    // operands must be widened to 16 bits before the addition
    assert!(asm.contains("add hl,de"), "{asm}");
    assembles("widen", "function add(byte a, byte b) -> word\n return a + b\nend\nprint(add(200,100))\n");
}

#[test]
fn all_operators_assemble() {
    assembles(
        "ops",
        r#"
byte a = 10
byte b = 3
sbyte sa = -5
word w = 1000
sword sw = -1000
bool f = a > b and not (b == 0) or false
byte buf[16]
word wb[8]

a = a + b - 1
a = a * b
a = a / b
a = a % b
a = a & b | 1 ~ 2
a = a << 2
a = a >> b
sa = sa >> 1
sa = -sa
w = w * 3 + word(a) * 7
w = w / 10
w = w % 7
w = w << b
w = w >> 5
w = a * b
sw = sw / -3
sw = sw >> b
buf[a] = 5
buf[3] = buf[a] + 1
wb[a] = w
wb[2] = wb[a]
memory[w] = a
a = byte(w)
if sa < -2 then print("neg", sa) elseif sw >= 0 then print(sw) else print(f, w) end
while true do
    if a == 0 then break end
    a -= 1
end
for i = 10, 0, -2 do print(i) end
for j = 0, 1000, 100 do print(j) end
vsync()
border(2)
"#,
    );
}

#[test]
fn local_and_nested_calls() {
    assembles(
        "calls",
        r#"
function sq(byte x) -> word
    word r = x * x
    return r
end
function sum(word a, word b) -> word
    return a + b
end
print(sum(sq(3), sq(4)))
"#,
    );
}

#[test]
fn errors() {
    assert!(err("byte x = 300").contains("does not fit"));
    assert!(err("word w = 5\nbyte b = w").contains("narrow"));
    assert!(err("print(y)").contains("undefined variable"));
    assert!(err("if 1 then end").contains("bool"));
    assert!(err("break").contains("outside"));
    assert!(err("byte a[4]\na[4] = 1").contains("out of bounds"));
    assert!(err("byte x = 1\nbyte x = 2").contains("already declared"));
    assert!(err("function f(byte a)\nend\nf()").contains("expects 1"));
    assert!(err("byte x = 1 / 0").is_empty() == false);
}

#[test]
fn run_hello_and_numbers() {
    expect("r_hello", r#"print("Hi", 42, true, -7)"#, "Hi 42 true -7\n");
}

#[test]
fn run_widening_add() {
    expect(
        "r_widen",
        "function add(byte a, byte b) -> word\n return a + b\nend\nprint(add(200, 100))\nbyte c = 200 + 100 - 256\nprint(c)",
        "300\n44\n",
    );
}

#[test]
fn run_byte_arithmetic_wraps() {
    expect(
        "r_wrap",
        r#"
byte a = 250
a += 10
print(a)
sbyte s = 127
s += 1
print(s)
byte m = 20
print(m * 13)
"#,
        "4\n-128\n4\n",
    );
}

#[test]
fn run_mul_div_mod() {
    expect(
        "r_muldiv",
        r#"
word w = 1234
word v = 56
print(w * v, w / v, w % v)
sword s = -1000
sword t = 7
print(s / t, s % t, s * t)
byte a = 200
byte b = 7
print(a / b, a % b)
sbyte x = -100
sbyte y = 9
print(x / y, x % y)
word q = 60000
word zero = 0
print(q / 3, q / zero)
byte i = 15
byte j = 17
word big = i * j
print(big)
"#,
        "3568 22 2\n-142 -6 -7000\n28 4\n-11 -1\n20000 65535\n255\n",
    );
}

#[test]
fn run_shifts_and_bits() {
    expect(
        "r_shift",
        r#"
byte a = 0b1011
byte n = 3
print(a << 2, a << n, a >> 1, a >> n)
sbyte s = -64
print(s >> 2, s >> n)
word w = 0x1234
print(w << 4, w >> 4, w << n, w >> 12)
sword sw = -4096
print(sw >> 4, sw >> n)
print(a & 6, a | 0x30, a ~ 0xFF, ~a)
word m = 0xF0F0
print(m & 0x0FF0, m | 0x000F, m ~ 0xFFFF)
"#,
        "44 88 5 1\n-16 -8\n9024 291 37280 1\n-256 -512\n2 59 244 244\n240 61695 3855\n",
    );
}

#[test]
fn run_comparisons() {
    expect(
        "r_cmp",
        r#"
byte a = 5
byte b = 200
sbyte sa = -3
sbyte sb = 4
word w = 1000
sword sw = -1000
print(a < b, a > b, a <= 5, a >= 6, a == 5)
print(sa < sb, sa > sb, sa < -2, sa >= -3, sb <= -4)
print(w > 999, w < 999, sw < 0, sw > -1001, sw >= w)
print(not (a < b) or a == 5 and b == 200)
"#,
        "true false true false true\ntrue false true true false\ntrue false true true false\ntrue\n",
    );
}

#[test]
fn run_control_flow() {
    expect(
        "r_flow",
        r#"
for i = 1, 3 do print(i) end
for j = 10, 0, -4 do print(j) end
word count = 0
for k = 0, 255 do count += 1 end
print(count)
for e = 5, 1 do print("never") end
byte n = 0
while true do
    n += 1
    if n == 2 then
        print("two")
    elseif n == 3 then
        print("three")
    else
        print("other")
    end
    if n >= 4 then break end
end
"#,
        "1\n2\n3\n10\n6\n2\n256\nother\ntwo\nthree\nother\n",
    );
}

#[test]
fn run_functions_and_arrays() {
    expect(
        "r_fn",
        r#"
word fib[20]
fib[0] = 0
fib[1] = 1
for i = 2, 19 do
    fib[i] = fib[i - 1] + fib[i - 2]
end
print(fib[10], fib[19])

function sq(byte x) -> word
    return x * x
end
function sum(word a, word b) -> word
    return a + b
end
print(sum(sq(3), sq(4)))

function fact(byte n) -> word
    word r = 1
    for i = 2, n do r = r * i end
    return r
end
print(fact(8))

byte buf[4]
byte idx = 2
buf[idx] = 77
buf[idx] += 3
print(buf[2], memory[0x4000 + 0])
"#,
        "55 4181\n25\n40320\n80 0\n",
    );
}

#[test]
fn run_structs() {
    expect(
        "r_struct",
        r#"
struct Point
    sword x
    sword y
end

struct PlayerState
    word x
    word y
    byte health = 100
    byte lives = 3
    Point vel
    byte inv[4]
end

PlayerState player
player.x = 100
player.vel.x = -2
player.inv[2] = 9
player.x += 5
print(player.x, player.y, player.health, player.lives)
print(player.vel.x, player.vel.y, player.inv[2])

Point pts[5]
for i = 0, 4 do
    pts[i].x = i * 10
    pts[i].y = -i
end
byte k = 3
print(pts[k].x, pts[k].y, pts[4].x)

PlayerState copy
copy = player
copy.lives -= 1
print(copy.x, copy.lives, player.lives, copy.vel.x)
"#,
        "105 0 100 3\n-2 0 9\n30 -3 40\n105 2 3 -2\n",
    );
}

#[test]
fn run_struct_params_by_reference() {
    expect(
        "r_struct_ref",
        r#"
struct Enemy
    byte hp = 10
    word score
end

function hit(Enemy e, byte dmg)
    if e.hp > dmg then
        e.hp -= dmg
    else
        e.hp = 0
        e.score += 50
    end
end

Enemy enemies[3]
hit(enemies[1], 4)
hit(enemies[1], 4)
hit(enemies[1], 4)
byte i = 2
hit(enemies[i], 1)
print(enemies[0].hp, enemies[1].hp, enemies[1].score, enemies[2].hp)
"#,
        "10 0 50 9\n",
    );
}

#[test]
fn run_classes() {
    expect(
        "r_class",
        r#"
class Player
    word x = 128
    word y = 96
    byte health = 100

    function move(sword dx, sword dy)
        self.x += dx
        self.y += dy
    end

    function hurt(byte n) -> bool
        if self.health <= n then
            self.health = 0
            return true
        end
        self.health -= n
        return false
    end

    function report()
        print(self.x, self.y, self.health)
    end
end

Player player
player.move(2, 0)
player.move(-10, 4)
player.report()
print(player.hurt(30), player.hurt(80))

Player team[2]
team[1].move(1, 1)
byte i = 1
team[i].move(1, 1)
team[i].report()
team[0].report()
"#,
        "120 100 100\nfalse true\n130 98 100\n128 96 100\n",
    );
}

#[test]
fn struct_errors() {
    assert!(err("struct P\n byte x\nend\nP p\nprint(p.z)").contains("no field"));
    assert!(err("struct P\n byte x\nend\nP p\nbyte b = p").contains("whole"));
    assert!(err("struct P\n P inner\nend").contains("itself"));
    assert!(err("Foo f").contains("unknown type"));
    assert!(err("class C\n function f()\n end\nend\nC c\nc.g()").contains("no method"));
    assert!(err("struct A\n byte x\nend\nstruct B\n byte x\nend\nA a\nB b\na = b").contains("not a `A`"));
}

#[test]
fn const_sized_arrays() {
    expect(
        "r_constarr",
        "const N = 4\nstruct S\n byte a[N * 2]\nend\nS s\nword w[N]\ns.a[7] = 5\nw[N - 1] = 1000\nprint(s.a[7], w[3])",
        "5 1000\n",
    );
}

#[test]
fn run_write() {
    expect("r_write", "write(\"a\", 1, true)\nwrite(-2)\nprint()\nprint(\"b\")", "a1true-2\nb\n");
}

/// A 16-bit stereo .wav file of `n` frames at 8000 Hz (left k, right -k).
fn write_test_wav(name: &str, n: usize) -> (PathBuf, Vec<u8>) {
    let mut pcm = Vec::new();
    let mut want = Vec::new();
    for i in 0..n {
        let k = ((i * 37) % 200) as i16 * 100 - 10000;
        pcm.extend(k.to_le_bytes());
        pcm.extend((k / 2).to_le_bytes());
        let (l, r) = ((k >> 8) as i32, ((k / 2) >> 8) as i32);
        want.push(((l + r) / 2 + 128) as u8);
    }
    let dir = std::env::temp_dir().join("lz80nc_assets");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, crate::assets::encode_wav(8000, 2, 16, &pcm)).unwrap();
    (path, want)
}

// 40000 bytes at 8000 Hz: 5 s, 300 frames
#[test]
fn run_samples() {
    let (path, want) = write_test_wav("boom.wav", 40000);
    let src = format!(
        r#"
asset boom = "{}"
write(sample_playing(), " ")
sample_play(boom)
write(sample_playing(), " ")
pause(240)
write(sample_playing(), " ")
pause(70)
print(sample_playing())
sample_loop(boom)
pause(300)
write(sample_playing(), " ")
sample_stop()
print(sample_playing())
sample_play(boom, 1)
byte v = 2
sample_loop(boom, v)
write(sample_playing(0), sample_playing(1), sample_playing(v), " ")
sample_stop(2)
pause(300)
print(sample_playing(1), sample_playing(2), sample_playing())
"#,
        path.display().to_string().replace('\\', "/")
    );
    let (out, m) = run_with("r_samples", &src, |_| {}).unwrap();
    assert_eq!(out, "false true true false\ntrue false\nfalsetruetrue false false false\n");
    assert_eq!(m.vdp.buffers.get(&0x6000), Some(&want), "the sample's bytes in buffer $6000");
    let cmds: Vec<&Vec<u8>> = m.vdp.audio.iter().map(|(_, c)| c).collect();
    // made a sample once: channel 9, 5,2, buffer $6000, format 9, 8000 Hz
    assert_eq!(cmds.iter().filter(|c| c[..2] == [9, 5]).count(), 1, "{cmds:?}");
    assert!(cmds.contains(&&vec![9, 5, 2, 0x00, 0x60, 9, 0x40, 0x1F]), "{cmds:?}");
    assert!(cmds.contains(&&vec![9, 4, 8, 0x00, 0x60]), "{cmds:?}");
    assert!(cmds.contains(&&vec![9, 0, 127, 0x0B, 0x02, 0, 0]), "played once: {cmds:?}");
    assert!(cmds.contains(&&vec![9, 0, 127, 0x0B, 0x02, 0xFF, 0xFF]), "looped: {cmds:?}");
    // sample_stop(): all three voices
    let w = cmds.windows(3).any(|w| w[0][..] == [9, 2, 0] && w[1][..] == [10, 2, 0] && w[2][..] == [11, 2, 0]);
    assert!(w, "stopped: {cmds:?}");
    // the three channels enabled once; voices 1 and 2 on channels 10 and 11
    for c in [9u8, 10, 11] {
        assert_eq!(cmds.iter().filter(|x| x[..] == [c, 8]).count(), 1, "{cmds:?}");
    }
    assert!(cmds.contains(&&vec![10, 0, 127, 0x0B, 0x02, 0, 0]), "{cmds:?}");
    assert!(cmds.contains(&&vec![11, 0, 127, 0x0B, 0x02, 0xFF, 0xFF]), "{cmds:?}");
    assert_eq!(cmds.last().unwrap()[..], [11, 2, 0], "{cmds:?}");
    assert!(err("asset b = \"x.wav\"\nsample_play(b, 3)").contains("voice") || err("asset b = \"x.wav\"\nsample_play(b, 3)").contains("cannot read"));
    assert!(err("sample_stop(1, 2)").contains("voice"));
    assert!(err("asset b = \"x.bin\"\nsample_play(b)").contains("sample asset") || err("asset b = \"x.bin\"\nsample_play(b)").contains("cannot read"));
    assert!(err("sample_play(3)").contains("sample asset"));
}

#[test]
fn png_conversion() {
    let path = write_test_png("conv.png");
    let a = crate::assets::load(&path).unwrap();
    assert_eq!(a.patterns, Some(2));
    assert_eq!(a.bytes[0], 0xE3); // transparent pixel
    assert_eq!(a.bytes[1], 0xE0); // red = 111 000 00
    assert_eq!(a.bytes[256], 0xE2); // would be $E3: nudged
}

/// `overlaps` compares the sprites' squares; `sprite_collision` reads the
/// pixel-exact hardware flag (pattern 0 has a transparent top-left pixel).
#[test]
fn sprite_collisions() {
    let png = write_test_png("coll.png");
    let src = format!(
        r#"
asset s = "{}"
sprite_load(0, s)
sprites_visible(true, false)
sprite[0].position(100, 100)
sprite[0].show(0)
sprite[1].position(85, 85)
sprite[1].show(0)
-- only B's bottom-right pixel touches A's transparent corner
print(sprite[0].overlaps(sprite[1]), sprite_collision())
sprite[1].position(86, 85)
print(sprite[0].overlaps(sprite[1]), sprite_collision())
sprite[1].position(84, 100)
print(sprite[1].overlaps(sprite[0]), sprite_collision())
sprite[1].scale = 1
sprite[1].update()
print(sprite[1].overlaps(sprite[0]), sprite_collision())
sprite[1].hide()
print(sprite[0].overlaps(sprite[1]), sprite_collision())
sprite[1].position(300, 200)
sprite[1].show(0)
sprite[2].position(300, 200)
sprite[2].show(1)
-- off the display: the squares overlap, the hardware clips them
print(sprite[1].overlaps(sprite[2]), sprite_collision())
sprites_visible(true, true)
print(sprite_collision())
"#,
        png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    );
    // (the Agon compares the sprites' squares: a transparent corner and the
    // part off the screen count too)
    if let Some(out) = run("r_sprite_coll", &src) {
        assert_eq!(
            out,
            "true true\ntrue true\nfalse false\ntrue true\nfalse false\ntrue true\ntrue\n"
        );
    }
}

#[test]
fn sprite_errors() {
    let png = write_test_png("err.png");
    let p = png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/");
    assert!(err(&format!("asset s = \"{p}\"\nsprite_load(63, s)")).contains("do not fit"));
    assert!(err("asset s = \"does_not_exist.png\"").contains("cannot read"));
    assert!(err("byte b = 1\nsprite_load(0, b)").contains("sprite asset"));
}

#[test]
fn run_widening_compound_mul() {
    // (6*40 + 16) overflows a byte; the outer *2 must be computed at word width
    expect(
        "r_widen_mul",
        "byte r = 6\nbyte c = 16\nword a = (r * 40 + c) * 2\nprint(a)\nbyte x = 200\nword b = (x + x) * 3\nprint(b)\nword d = x * 3\nprint(d)",
        "512\n1200\n600\n",
    );
}

#[test]
fn interrupt_errors() {
    assert!(err("function f()\nend\nf()\ninterrupt frame\n    f()\nend").contains("called both"));
    assert!(err("interrupt raster(100)\nend").contains("not available on the Agon"));
    assert!(err("interrupt frame\nend\ninterrupt frame\nend").contains("twice"));
    assert!(err("interrupt vblank\nend").contains("interrupt frame"));
    assert!(err("function f()\n    interrupt frame\n    end\nend").contains("top level"));
    // separate functions are fine
    ok("function g()\nend\ninterrupt frame\n    g()\nend\nfunction h()\nend\nh()");
}

#[test]
fn run_fixed_arith() {
    expect(
        "r_fixed",
        r#"
fixed a = 1.5
fixed b = -0.25
const G = 0.125
print(a, b, G, a + b, a - b, a * b, a / 4, a * 3)
print(a * a, a / b, fixed(7) / 2.0, -a, 2 * a)
byte n = 3
sword s = -2
print(a * n, a / n, fixed(n) + a, fixed(s), sword(b), sword(a), round(a), round(b), byte(fixed(200 / 2)))
print(a > b, a == 1.5, b < 0, a >= 2, 0.1, 100.0 + 27.5)
fixed v = 0
for i = 1, 10 do v += 0.1 end
print(v)
v *= 2
v -= 1
print(v, 1.0 / 3.0)
"#,
        "1.5 -0.25 0.13 1.25 1.75 -0.38 0.38 4.5\n2.25 -6 3.5 -1.5 3\n4.5 0.5 4.5 -2 -1 1 2 0 100\ntrue true true false 0.1 127.5\n1.02\n1.03 0.33\n",
    );
}

#[test]
fn run_math_functions() {
    expect(
        "r_math",
        r#"
sbyte sb = -5
sword sw = -300
fixed f = -2.5
print(abs(sb), abs(sw), abs(f), abs(-7), abs(byte(9)))
print(min(3, 9), max(sw, 10), min(f, 1.0), max(f, -3), min(sb, sb), clamp(sw, -100, 100), clamp(f, -1, 1))
word big = 50000
word w2 = 60000
print(max(big, w2), min(big, w2), max(sw, sb))
print(sqrt(word(10000)), sqrt(word(2)), sqrt(word(65535)), sqrt(byte(0)), sqrt(2.0), sqrt(100.0), sqrt(0.25), sqrt(f))
print(sin(0), sin(64), sin(128), sin(192), cos(0), cos(128), sin(32))
print(atan2(0, 10), atan2(10, 0), atan2(0, -10), atan2(-10, 0), atan2(10, 10), atan2(-5, -5), atan2(0, 0), atan2(1.0, 1.0))
print(atan2(100, 3000), atan2(-30000, 20000))
"#,
        "5 300 2.5 7 9\n3 10 -2.5 -2.5 -5 -100 -1\n60000 50000 -5\n100 1 255 0 1.41 10 0.5 0\n0 1 0 -1 1 -1 0.71\n0 64 128 192 32 160 0 32\n1 216\n",
    );
}

#[test]
fn fixed_errors() {
    assert!(err("fixed a = 1.5\nbyte b = 2\nprint(a + b)").contains("fixed(x)"));
    assert!(err("fixed a = 1.5\nsword s = a").contains("found `fixed`"));
    assert!(err("fixed a = 200.0").contains("does not fit"));
    assert!(err("fixed a = 1.5\nprint(a & 1)").contains("bitwise"));
    assert!(err("fixed a = 1.5\nbyte n = 2\nprint(n / a)").contains("fixed(x)"));
    assert!(err("fixed a = 1.5 / 0").contains("division by zero"));
    assert!(err("function abs(byte x) -> byte\n    return x\nend").contains("reserved"));
    ok("struct P\n    fixed x\n    fixed y\nend\nP p\np.x = 1.25\nfixed arr[4]\narr[2] = p.x * 2\nfunction half(fixed v) -> fixed\n    return v / 2\nend\nprint(half(arr[2]))");
}

#[test]
fn run_strings_basic() {
    expect(
        "r_str_basic",
        r#"
string name = "Agon"
string s
print(len(s), len(name), name)
s = "Hello, " .. name .. "!"
print(s, len(s))
s = s .. " " .. 42 .. " " .. -7 .. " " .. 1.5 .. " " .. (3 > 2)
print(s)
byte n = 200
sword m = -1234
print("n=" .. n .. " m=" .. m)
print(str(word(n) * 2), str(m), str(name), chr(65) .. chr(66))
print(sub("abcdef", 1, 3), sub("abcdef", 4, 10), sub("abc", 5, 2) == "", len(sub("abc", 0, 0)))
print(find("hello world", "world"), find("hello", "x"), find("abc", ""), find("ab", "abc"))
print(val("123"), val("-45"), val("7up"), val(""), val(str(m)))
print(asc("ABC", 0), asc("ABC", 2), asc("ABC", 3))
print(upper("Hello, World 1"), lower("MiXeD"))
"#,
        "0 4 Agon\nHello, Agon! 12\nHello, Agon! 42 -7 1.5 true\nn=200 m=-1234\n400 -1234 Agon AB\nbcd ef true 0\n6 255 0 255\n123 -45 7 0 -1234\n65 67 0\nHELLO, WORLD 1 mixed\n",
    );
}

#[test]
fn run_strings_compare_and_self_reference() {
    expect(
        "r_str_cmp",
        r#"
string a = "apple"
string b = "banana"
print(a == "apple", a ~= b, a < b, b < a)
print("ab" < "abc", "abc" < "ab", a <= "apple", b >= a)
a = "x" .. a                -- the right side is built before a is overwritten
print(a)
a = a .. a
print(a)
string s = ""
for i = 1, 30 do s = s .. "ab" end
print(len(s))               -- capped at 64
s = s .. "more"
print(len(s), sub(s, 60, 10))
"#,
        "true true true false\ntrue false true true\nxapple\nxapplexapple\n60\n64 more\n",
    );
}

#[test]
fn run_strings_functions_structs_arrays() {
    expect(
        "r_str_fn",
        r#"
function greet(string who, byte times) -> string
    string r = ""
    for i = 1, times do
        r = r .. "hi " .. who .. " "
    end
    return r
end

function shout(string s)
    s = upper(s)            -- string parameters are references
end

struct Player
    string name
    word score
end

class Board
    string title
    function caption() -> string
        return "[" .. self.title .. "]"
    end
end

print(greet("Bob", 2))
print(greet("A", 1) .. greet("B", 1))
string t = "quiet"
shout(t)
print(t)
Player p
p.name = "Ann"
p.score = 1200
Player q
q = p
q.name = q.name .. "ie"
print(p.name, q.name, q.score)
string list[3]
list[0] = "zero"
list[2] = "two"
byte k = 2
print(list[0], len(list[1]), list[k], list[k] .. list[0])
Board bd
bd.title = "Top"
print(bd.caption(), len(bd.caption()))
print(find(greet("x", 1), "x"))
"#,
        "hi Bob hi Bob \nhi A hi B \nQUIET\nAnn Annie 1200\nzero 0 two twozero\n[Top] 5\n3\n",
    );
}

#[test]
fn string_errors() {
    assert!(err("string s = \"a\"\nbyte b = s").contains("string cannot be used as a number"));
    assert!(err("string s = \"a\"\nprint(s == 1)").contains("cannot compare a string"));
    assert!(err("string s = 5").contains("expected a string"));
    assert!(err("byte b = len(5)").contains("expected a string"));
    assert!(err("str(5)").contains("not used"));
    expect("r_notfound", "print(find(\"abc\", \"z\") == NOT_FOUND)", "true
");
    let long = format!("string s = \"{}\"", "x".repeat(256));
    assert!(err(&long).contains("longer than 255"));
    // a long literal is truncated to 64 characters when stored
    let src = format!("const L = \"{}\"\nstring s = L\nprint(len(L), len(s), len(s .. L), find(L, \"y\"))", "x".repeat(100) + "y");
    expect("r_long_lit", &src, "101 64 64 100\n");
    assert!(err("function f() -> string\n    return\nend").contains("missing return value"));
}

#[test]
fn char_literals() {
    expect("r_chars", "print('A', 'a' - 'A', '\\n', '0' + 7)\nbyte c = 'x'\nprint(chr(c) .. chr('!'))", "65 32 10 55\nx!\n");
    assert!(err("byte c = 'ab'").contains("one character"));
}

#[test]
fn sound_errors() {
    // the driver's helpers must not be called from the main program
    assert!(err("play(0, \"c\")\nsound_tick()").contains("called both"));
}

#[test]
fn run_division_cases() {
    // byte dividends, large divisors (>= $8000), signed, by-constant multiply
    let src = r#"
word a = 200
word b = 7
print(a / b, a % b, word(65535) / 3, word(65535) % 1000, word(40000) / 40001, word(50000) / 40000, word(50000) % 40000)
print(word(12345) / 1, word(12345) / 256, word(100) / 300, word(9) % 10)
sword n = -1000
print(n / 7, n % 7, n / -7)
word m = 1234
print(m * 7, m * 10, m * 100, m * 255, m * 1000)
byte z = 0
print(m / z, m % z)
"#;
    expect("r_div", src, "28 4 21845 535 0 1 10000\n12345 48 0 9\n-142 -6 142\n8638 12340 57864 52526 54352\n65535 1234\n");
}

#[test]
fn run_for_loop_forms() {
    let src = r#"
word c = 0
for i = 0, 255 do c += 1 end
for i = 65530, 65535 do c += 1 end
for i = 5, 1, -1 do c += 1 end
for i = 3, 2 do c += 100 end
byte hi = 4
for i = 1, hi do c += 1 end
hi = 0
for i = 1, hi do c += 100 end
for i = 10, 0, -2 do c += 1 end
word w = 300
for i = 299, w do c += 1 end
print(c)
"#;
    expect("r_for_forms", src, &format!("{}\n", 256 + 6 + 5 + 4 + 6 + 2));
}

#[test]
fn run_division_by_constants() {
    // every unsigned constant divisor path: powers of two, 16- and 17-bit magic
    let mut src = String::from("word x = 0\nbyte b = 0\nword s = 0\n");
    let divs = [1u32, 2, 3, 7, 10, 16, 100, 255, 641, 1000, 4096, 32767, 40000, 65535];
    let xs = [0u32, 1, 9, 99, 255, 256, 999, 1000, 12345, 32768, 39999, 40000, 65534, 65535];
    let mut want = 0u32;
    for &x in &xs {
        src.push_str(&format!("x = {x}\n"));
        for &d in &divs {
            src.push_str(&format!("s += x / {d} + x % {d}\n"));
            want = (want + x / d + x % d) & 0xFFFF;
        }
    }
    let mut bwant = 0u32;
    for x in [0u32, 1, 7, 100, 200, 255] {
        src.push_str(&format!("b = {x}\n"));
        for d in [1u32, 3, 5, 8, 10, 100, 255] {
            src.push_str(&format!("s += b / {d} + b % {d}\n"));
            bwant = (bwant + x / d + x % d) & 0xFFFF;
        }
    }
    src.push_str("print(s)\n");
    expect("r_div_const", &src, &format!("{}\n", (want + bwant) & 0xFFFF));
}

#[test]
fn run_array_initializers() {
    let src = r#"
const N = 3
byte primes[] = {2, 3, 5, 7, 11}
word big[4] = {1000, 65535, N * 100}      -- the rest is 0
sbyte delta[] = {-1, 0, 1}
fixed speed[] = {0.5, 1, -1.25}
bool solid[] = {true, false, true}
byte letters[] = {'L', 'Z', 'X'}
string names[] = {"Ada", "Bob", "Cy"}
print(primes[4], big[0], big[1], big[2], big[3], delta[0], delta[2])
print(speed[0], speed[1], speed[2], solid[0], solid[1], letters[1], names[1], len(names[2]))

function local_table(byte i) -> byte
    byte t[] = {10, 20, 30}
    t[0] += 1                         -- changed, but restored on the next call
    return t[i]
end
print(local_table(0), local_table(0), local_table(2))

function local_names() -> string
    string n[2] = {"hi"}
    return n[0] .. "/" .. n[1] .. "/" .. str(len(n[1]))
end
print(local_names())
"#;
    expect(
        "r_arrinit",
        src,
        "11 1000 65535 300 0 -1 1\n0.5 1 -1.25 true false 90 Bob 2\n11 11 30\nhi//0\n",
    );
}

#[test]
fn run_compound_assignments() {
    let src = r#"
word w = 1000
w /= 7
print(w)
w %= 10
print(w)
byte b = 3
b <<= 4
print(b)
b >>= 2
print(b)
sword s = -100
s /= 3
s %= 7
print(s)
byte a[3] = {100, 50, 9}
a[1] /= 5
a[2] <<= 1
print(a[1], a[2])
"#;
    expect("r_compound", src, "142\n2\n48\n12\n-5\n10 18\n");
}

#[test]
fn array_initializer_errors() {
    assert!(err("byte t[2] = {1, 2, 3}").contains("3 values for an array of 2"));
    assert!(err("byte t[] = {1, 300}").contains("constants that fit"));
    assert!(err("byte x = 5\nbyte t[] = {x}").contains("constants that fit"));
    assert!(err("byte t[]").contains("needs an initializer list"));
    assert!(err("byte t = {1}").contains("needs an array"));
    assert!(err("byte t[3] = 5").contains("initialised with a list"));
    assert!(err("var t[] = {1}").len() > 0);
    assert!(err("struct P\n byte x\nend\nP ps[] = {1}").contains("`{...}` list"));
    assert!(err("string s[] = {5}").contains("string constants"));
    assert!(err("print({1, 2})").len() > 0);
}

#[test]
fn library_names_are_reserved() {
    // reserved even when the module is not used by the program
    assert!(err("byte tone = 3").contains("standard library: sound"));
    assert!(err("function line(byte a)\nend").contains("standard library: graphics"));
    assert!(err("byte snd_x = 1").contains("sound"));
    assert!(err("for rgb = 1, 2 do end").contains("graphics"));
    assert!(err("function f(byte volume)\nend").contains("sound"));
    assert!(err("struct Sprite\n byte x\nend").contains("sprite"));
    // field and method names are scoped to their class
    expect("r_lib_methods", "class Box\n byte line\n function update() -> byte\n return self.line + 1\n end\nend\nBox b\nb.line = 4\nprint(b.update())", "5\n");
}

#[test]
fn run_circles_and_ellipses() {
    let src = r#"
fill_circle(100, 100, 10, 7)
print(point(100, 100), point(110, 100), point(111, 100), point(100, 90), point(100, 89), point(90, 100))
circle(50, 50, 20, 9)
print(point(70, 50), point(30, 50), point(50, 30), point(50, 70), point(50, 50), point(64, 64) + point(65, 64) + point(64, 65))
ellipse(128, 150, 40, 20, 5)
print(point(168, 150), point(88, 150), point(128, 130), point(128, 170), point(128, 150), point(169, 150))
fill_ellipse(200, 40, 30, 8, 3)
print(point(230, 40), point(231, 40), point(200, 48), point(200, 49), point(215, 44))
fill_circle(-5, 5, 20, 28)             -- clipped at the left and top
fill_circle(250, 188, 12, 224)         -- clipped at the right and bottom
print(point(0, 5), point(14, 5), point(250, 191), point(255, 188))
"#;
    // (the Agon's 64 colours: 7 reads back as 3, 5 as 1)
    expect("r_circles", src, "3 3 0 3 0 3\n9 9 9 9 0 9\n1 1 1 1 0 0\n3 0 3 0 3\n28 28 224 224\n");
}

#[test]
fn run_multi_dim_arrays() {
    let src = r#"
byte grid[3][4]
for y = 0, 2 do
    for x = 0, 3 do
        grid[y][x] = y * 10 + x
    end
end
print(grid[0][0], grid[1][2], grid[2][3])
byte r = 2
byte c = 1
grid[r][c] += 100
print(grid[r][c], grid[2][0], grid[1][3])
word big[2][3] = {{1000, 2000, 3000}, {4000, 5000}}
print(big[0][2], big[1][1], big[1][2])
byte flat[2][3] = {1, 2, 3, 4, 5, 6}
print(flat[1][0], flat[0][2])
string names[][2] = {{"a", "b"}, {"c", "d"}, {"e"}}
print(names[2][0], names[1][1], len(names[2][1]))
sbyte cube[2][2][2] = {{{1, -2}, {3, 4}}, {{5, 6}, {7, -8}}}
print(cube[0][0][1], cube[1][1][1], cube[1][0][0])
struct P
    byte x
    byte y
end
P pts[2][3]
pts[1][2].x = 7
pts[1][2].y = 9
print(pts[1][2].x + pts[1][2].y, pts[0][0].x)
function local_t() -> byte
    byte t[2][2] = {{1, 2}, {3, 4}}
    t[1][1] += 1
    return t[1][1] * 10 + t[0][1]
end
print(local_t(), local_t())
struct Map
    byte cells[2][5]
    byte w
end
Map m
m.cells[1][4] = 42
m.w = 5
print(m.cells[1][4], m.w)
"#;
    expect("r_multidim", src, "0 12 23\n121 20 13\n3000 5000 0\n4 3\ne d 0\n-2 -8 5\n16 0\n52 52\n42 5\n");
}

#[test]
fn multi_dim_errors() {
    assert!(err("byte g[2][3]\ng[0][3] = 1").contains("out of bounds"));
    assert!(err("byte g[2][3]\ng[2][0] = 1").contains("out of bounds"));
    assert!(err("byte g[2][3] = {{1, 2, 3, 4}}").contains("row of 3"));
    assert!(err("byte g[2][] = {1}").contains("only the first size"));
    assert!(err("byte g[2][3]\nprint(g[1])").contains("array used without an index"));
}

#[test]
fn run_triangles() {
    let src = r#"
fill_triangle(10, 10, 60, 10, 10, 60, 5)
print(point(10, 10), point(60, 10), point(10, 60), point(30, 30), point(40, 40), point(61, 10))
fill_triangle(200, 100, 150, 180, 250, 150, 6)    -- any corner order
print(point(200, 100), point(200, 150), point(150, 180), point(250, 150), point(150, 100))
fill_triangle(-20, 100, 40, -30, 40, 230, 7)      -- clipped
print(point(0, 100), point(39, 0), point(39, 191), point(30, 100))
triangle(100, 20, 140, 20, 120, 60, 8)
print(point(100, 20), point(120, 20), point(120, 60), point(110, 40), point(120, 30))
"#;
    // (the Agon's 64 colours: 5, 6, 7 read back as 1, 2, 3)
    expect("r_triangles", src, "1 1 1 1 0 0\n2 2 2 2 0\n3 3 3 3\n8 8 8 8 0\n");
}

#[test]
fn run_far_arrays() {
    let src = r#"
far byte big[30000]
far word w[10000]                       -- 20000 bytes: 3 pages
far sbyte grid[100][100]
far fixed speeds[] = {0.5, -1.25, 3}
far byte table[4][3] = {{1, 2, 3}, {4, 5, 6}}
for i = 0, 29999 do big[i] = byte(i & 255) end
word sum = 0
for i = 0, 29999 do sum += big[i] end
print(sum, big[8191], big[8192], big[29999])
w[0] = 1234
w[4095] = 4095
w[4096] = 4096                          -- first word of page 2
w[9999] = 65535
print(w[0], w[4095], w[4096], w[9999], w[5])
grid[99][99] = -7
grid[50][3] = 12
grid[50][3] += grid[99][99]
print(grid[50][3], grid[99][99], grid[0][0])
print(speeds[1], speeds[2], table[1][2], table[3][0])
byte j = 2
table[j][j] = big[j * 100] + table[1][1]   -- one far element into another
print(table[2][2])
"#;
    expect("r_far", src, "18920 255 0 47\n1234 4095 4096 65535 0\n5 -7 0\n-1.25 3 6 0\n205\n");
}

#[test]
fn far_array_pages_survive_interrupts() {
    // the frame handler reads another far array while the main loop works
    let src = r#"
far byte a[20000]
far byte b[20000]
byte seen = 0
interrupt frame
    seen = b[19999]
end
b[19999] = 9
for i = 0, 19999 do a[i] = 1 end
word s = 0
for i = 0, 19999 do s += a[i] end
print(s, seen)
"#;
    expect("r_far_irq", src, "20000 9\n");
}

/// 32-bit multiplication and division in the frame handler while the main
/// program multiplies and divides: their work areas are on the stack.
#[test]
fn long_math_survives_interrupts() {
    let src = r#"
long q = 0
interrupt frame
    long t = 123457
    q = t * 77 / 3
end
long bad = 0
long i = 1
while i < 6000 do
    long x = i * 65599
    if x / 65599 ~= i or x % 7 ~= (i * 65599) % 7 then bad += 1 end
    i += 1
end
print(bad, q, frames() > 0)
"#;
    expect("r_long_irq", src, "0 3168729 true\n");
}

/// 32-bit division and remainder against Rust (truncated division, the
/// remainder takes the dividend's sign), across the 16-bit divisor fast path
/// and the general one.
#[test]
fn long_division_matches_rust() {
    let mut pairs: Vec<(i32, i32)> = vec![
        (7, 3), (-7, 3), (7, -3), (-7, -3), (0, 5), (65535, 65535), (65536, 65535), (65535, 65536),
        (2147483647, 1), (2147483647, 65535), (2147483647, 65536), (-2147483647, 7), (123456789, 10),
        (-123456789, 100), (99999, 99999), (1, 65535), (1000000, 3), (65534, 65535), (16777215, 255),
        (16777216, 256), (1 << 30, 1 << 15), (1 << 30, (1 << 16) + 1), (-(1 << 30), 12345), (1234567, 2147483647),
        // divisors around 256 (below it: the loop with the remainder in A)
        (2147483647, 255), (2147483647, 254), (2147483647, 129), (2147483647, 128), (2147483647, 257), (255, 255),
        (254, 255), (256, 255), (65535, 200), (-65536, 255), (16777215, 1), (-2147483647, 255),
    ];
    let mut x: u32 = 12345;
    for _ in 0..40 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let a = (x as i32) >> (x % 9);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let b = ((x as i32) >> (x % 31)).max(1) * if x & 1 == 0 { 1 } else { -1 };
        pairs.push((a, b));
    }
    let mut src = String::new();
    let mut want = String::new();
    for (a, b) in &pairs {
        src.push_str(&format!("a = {a}\nb = {b}\nprint(a / b, a % b)\n"));
        want.push_str(&format!("{} {}\n", a.wrapping_div(*b), a.wrapping_rem(*b)));
    }
    expect("r_ldiv", &format!("long a = 0\nlong b = 0\n{src}"), &want);
}

/// Shifts of every width and signedness, by constants and by variables,
/// against Rust.
#[test]
fn shifts_match_rust() {
    let mut src = String::from("byte n = 0\nword w = 0\nsword sw = 0\nbyte b = 0\nsbyte sb = 0\n");
    let mut want = String::new();
    for &(wv, swv, bv, sbv) in &[(0xB5A3u16, -12345i16, 0xC9u8, -77i8), (1, 1, 1, 1), (0xFFFF, -1, 0xFF, -1), (0x8000, 32767, 0x80, 127)] {
        src.push_str(&format!("w = {wv}\nsw = {swv}\nb = {bv}\nsb = {sbv}\n"));
        for n in [0u32, 1, 2, 3, 5, 7, 8, 9, 12, 15, 16, 20] {
            src.push_str(&format!(
                "n = {n}\nprint(w << {n}, w >> {n}, sw >> {n}, w << n, w >> n, sw >> n, b >> {n}, sb >> {n}, b << n, b >> n, sb >> n)\n"
            ));
            let sh = |v: u16, l: bool| if n >= 16 { 0 } else if l { v << n } else { v >> n };
            let ssh = |v: i16| v >> n.min(15);
            let bsh = |v: u8, l: bool| if n >= 8 { 0 } else if l { v << n } else { v >> n };
            let sbsh = |v: i8| v >> n.min(7);
            want.push_str(&format!(
                "{} {} {} {} {} {} {} {} {} {} {}\n",
                sh(wv, true), sh(wv, false), ssh(swv), sh(wv, true), sh(wv, false), ssh(swv),
                bsh(bv, false), sbsh(sbv), bsh(bv, true), bsh(bv, false), sbsh(sbv)
            ));
        }
    }
    expect("r_shifts", &src, &want);
}

/// 32-bit multiplication against Rust (the low 32 bits), across the fast
/// path for factors below 65536 and the general one.
#[test]
fn long_multiplication_matches_rust() {
    let mut pairs: Vec<(i32, i32)> = vec![
        (0, 0), (1, 65535), (65535, 65535), (65535, 65536), (65536, 65535), (255, 257), (256, 256), (-1, 65535),
        (12345, 54321), (40000, 50000), (-40000, 50000), (65535, -1), (2147483647, 2), (-2147483647, -3), (100000, 100000),
    ];
    let mut x: u32 = 99991;
    for _ in 0..40 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let a = (x as i32) >> (x % 24);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let b = if x & 1 == 0 { (x & 0xFFFF) as i32 } else { (x as i32) >> (x % 20) };
        pairs.push((a, b));
    }
    let mut src = String::from("long a = 0\nlong b = 0\n");
    let mut want = String::new();
    for (a, b) in &pairs {
        src.push_str(&format!("a = {a}\nb = {b}\nprint(a * b)\n"));
        want.push_str(&format!("{}\n", a.wrapping_mul(*b)));
    }
    expect("r_lmul", &src, &want);
}

#[test]
fn far_long_fixed16_and_long_for() {
    expect(
        "far_long",
        r#"
far long big[3000]
far fixed16 f16[] = {1.5, -2.25, 30000.5}
far long init[] = {-1, 100000, 0x7FFFFFFF}
for i = 0, 2999 do big[i] = long(i) * 1000 end
long s = 0
for i = 0, 2999, 7 do s += big[i] end
big[2999] = -5
print(s, big[1], big[2998], big[2999], init[0], init[1], init[2])
f16[1] = f16[0] + f16[2]
print(f16[0], f16[1], f16[2])
long n = 0
for k = 65530, 65545 do n += 1 end
print(n)
for k = 100000, -100000, -40000 do write(k, " ") end
print()
for k = 2147483640, 2147483647 do n += 1 end
print(n)
for k = -2147483648, -2147483646 do write(k, " ") end
print()
long lo = 70000
long hi = 69999
for k = lo, hi do print("never") end
for k = 0, 1000000, 300000 do write(k, " ") end
print()
"#,
        "642642000 1000 2998000 -5 -1 100000 2147483647\n1.5 30002 30000.5\n16\n100000 60000 20000 -20000 -60000 -100000 \n24\n-2147483648 -2147483647 -2147483646 \n0 300000 600000 900000 \n",
    );
}

#[test]
fn far_struct_arrays() {
    expect(
        "far_struct",
        r#"
struct Vec2
    sword x
    sword y
end
struct Enemy
    Vec2 pos
    byte hp = 3
    long score
    bool alive
    byte hist[4]
end
far Enemy e[2000]
far Enemy boss[2][3] = {{{{1, 2}, 9, 100000, true}}, {{{0, 0}}, {{-5, 6}, 7}}}
for i = 0, 1999 do
    e[i].pos.x = sword(i) - 1000
    e[i].pos.y = sword(i % 7)
    e[i].score = long(i) * 1000
    e[i].alive = i % 3 == 0
    e[i].hist[i % 4] = byte(i)
end
long sum = 0
word n = 0
for i = 0, 1999 do
    if e[i].alive then
        sum += e[i].score
        n += 1
    end
end
print(sum, n)
print(e[1999].pos.x, e[1999].pos.y, e[5].hp, e[1999].hist[3], e[1998].hist[3])
e[7].hp -= 1
e[7].pos.x += 30
print(e[7].hp, e[7].pos.x)
byte j = 1
print(boss[0][0].pos.x, boss[0][0].pos.y, boss[0][0].hp, boss[0][0].score, boss[0][0].alive)
print(boss[j][1].pos.x, boss[j][1].pos.y, boss[j][1].hp, boss[j][0].hp, boss[j][2].alive)
"#,
        "666333000 667\n999 4 3 207 0\n2 -963\n1 2 9 100000 true\n-5 6 7 3 false\n",
    );
}

#[test]
fn far_struct_copies() {
    expect(
        "far_struct_copy",
        r#"
struct V
    sword x
    sword y
end
struct Ship
    V pos
    byte hp = 5
    long score
end
function make(sword x) -> Ship
    Ship s = {{x, x * 2}, 9, 70000}
    return s
end
far Ship fleet[1000]
far noinit Ship spare[4]
Ship a = {{1, 2}, 3, 123456}
word i = 999
fleet[i] = a                    -- in
Ship b = fleet[i]               -- out (a declaration)
print(b.pos.x, b.pos.y, b.hp, b.score)
spare[2] = fleet[999]           -- far to far
fleet[0] = {{-7, 8}}            -- a constant list (hp: its default)
fleet[1] = make(40)             -- a function's value
V v = {11, 12}
fleet[2].pos = v                -- a struct field
v = fleet[0].pos
function show(Ship s)
    print(s.pos.x, s.pos.y, s.hp, s.score)
end
Ship c
c = spare[2]
show(c)
c = fleet[0]
show(c)
c = fleet[1]
show(c)
print(v.x, v.y, fleet[2].pos.x, fleet[2].pos.y, fleet[2].hp, fleet[3].hp)
"#,
        "1 2 3 123456\n1 2 3 123456\n-7 8 5 0\n40 80 9 70000\n-7 8 11 12 5 5\n",
    );
}

#[test]
fn far_strings() {
    expect(
        "far_strings",
        r#"
far string rooms[] = {"Hall", "Kitchen", "a very long room name that goes on and on past the sixty four limit!"}
far string notes[1000]
struct Item
    string name
    byte weight = 2
end
far Item items[500]
far Item start[] = {{"lamp", 3}, {"key"}}
word i = 999
notes[i] = "note " .. i
notes[0] = rooms[1] .. "!"
items[499].name = upper(start[0].name)
Item it = start[1]
items[7] = it
string s = notes[i]
print(rooms[0], len(rooms[2]), notes[999], notes[0], s == notes[i])
print(items[499].name, items[499].weight, items[7].name, items[7].weight, len(notes[5]))
print(sub(rooms[1], 0, 3), find(notes[0], "!"), notes[0] < rooms[0])
"#,
        "Hall 64 note 999 Kitchen! true\nLAMP 2 key 2 0\nKit 7 false\n",
    );
}

#[test]
fn far_array_errors() {
    assert!(err("far byte a[10]\nprint(addr(a[1]))").contains("only be read or assigned"));
    assert!(err("far string s[1100]").contains("64 KB"));
    assert!(err("far string s[3]\nprint(addr(s[1]))").contains("only be read or assigned"));
    assert!(err("struct P\n byte x\nend\nfar P a[3]\nfunction f(P p)\nend\nf(a[1])").contains("only be read or assigned"));
    assert!(err("class P\n byte x\n function m()\n end\nend\nfar P a[3]\na[1].m()").contains("only be read or assigned"));
    assert!(err("struct P\n byte x\nend\nfar P a[3]\nprint(a[1])").contains("cannot be used as a value"));
    assert!(err("struct P\n byte x\nend\nfar P a[3]\na[3].x = 1").contains("out of bounds"));
    assert!(err("far byte a[70000]").contains("64 KB") || err("far byte a[70000]").contains("array"));
    assert!(err("far byte x = 3").contains("array declaration"));
    assert!(err("function f()\n far byte a[3]\nend").contains("top level"));
    assert!(err("far byte g[2][3]\nprint(g[1])").contains("without an index"));
    assert!(err("far byte a[10]\na[10] = 1").contains("out of bounds"));
}


#[test]
fn include_files_once_relative_paths() {
    // lib/b includes "a.lz80n" relative to lib/; a is included only once;
    // including main.lz80n again is ignored
    let (_, r) = include_compile(
        "once",
        &[
            ("main.lz80n", "include \"lib/a.lz80n\"\ninclude \"lib/b.lz80n\"\ninclude \"main.lz80n\"\nprint(twice(add(2, 3)))\n"),
            ("lib/a.lz80n", "function add(byte x, byte y) -> byte\n    return x + y\nend\n"),
            ("lib/b.lz80n", "include \"a.lz80n\"\nfunction twice(byte x) -> byte\n    return add(x, x)\nend\n"),
        ],
    );
    let asm = r.unwrap_or_else(|e| panic!("{:?}", e.iter().map(|d| d.to_string()).collect::<Vec<_>>()));
    assert!(asm.contains("f_twice") || asm.contains("twice"));
    // the program runs: same code through the normal test path
    expect(
        "include_run",
        "function add(byte x, byte y) -> byte\n    return x + y\nend\nfunction twice(byte x) -> byte\n    return add(x, x)\nend\nprint(twice(add(2, 3)))\n",
        "10\n",
    );
}

#[test]
fn include_errors_name_the_file() {
    // an error inside an included file reports that file
    let (_, r) = include_compile(
        "err",
        &[("main.lz80n", "include \"part.lz80n\"\nprint(1)\n"), ("part.lz80n", "byte a = 1\n\nbyte a = 2\n")],
    );
    let e = r.unwrap_err();
    assert!(e[0].file.as_deref().unwrap().ends_with("part.lz80n"), "{:?}", e[0].file);
    assert_eq!(e[0].pos.line, 3);
    // a missing file
    let (_, r) = include_compile("missing", &[("main.lz80n", "include \"nope.lz80n\"\n")]);
    let e = r.unwrap_err();
    assert!(e[0].msg.contains("cannot open") && e[0].file.is_none() && e[0].pos.line == 1, "{}", e[0]);
    // only at the top level
    let (_, r) = include_compile(
        "nested",
        &[("main.lz80n", "function f()\n    include \"x.lz80n\"\nend\n"), ("x.lz80n", "print(1)\n")],
    );
    assert!(r.unwrap_err()[0].msg.contains("top level"));
    // a syntax error in an included file
    let (_, r) = include_compile("syntax", &[("main.lz80n", "include \"s.lz80n\"\n"), ("s.lz80n", "print(1\n")]);
    let e = r.unwrap_err();
    assert!(e[0].file.as_deref().unwrap().ends_with("s.lz80n"));
}

#[test]
fn run_recursion() {
    expect(
        "rec_basic",
        "function fact(word n) -> word
    if n <= 1 then return 1 end
    return n * fact(n - 1)
end
function fib(byte n) -> word
    if n < 2 then return n end
    return fib(n - 1) + fib(n - 2)
end
-- the arguments read the caller's parameters, crossed over
function gcd(word a, word b) -> word
    if b == 0 then return a end
    return gcd(b, a % b)
end
-- mutual recursion
function is_even(byte n) -> bool
    if n == 0 then return true end
    return is_odd(n - 1)
end
function is_odd(byte n) -> bool
    if n == 0 then return false end
    return is_even(n - 1)
end
-- locals and a local array survive the inner calls
function sum_digits(word n) -> byte
    byte buf[6]
    byte d = byte(n % 10)
    buf[3] = d
    if n < 10 then return d end
    byte rest = sum_digits(n / 10)
    return buf[3] + rest
end
print(fact(8), fib(15), gcd(1071, 462))
print(is_even(10), is_odd(7), is_even(9))
print(sum_digits(59876))
",
        "40320 610 21\ntrue true false\n35\n",
    );
}

#[test]
fn run_long() {
    expect(
        "long_basic",
        "long a = 100000
long b = -250000
long big = 2147483647
print(a, b, a + b, a - b)
print(a * 3, a * -7, 123456 * 789)
print(b / 7, b % 7, 1000000000 / 3)
print(big, -big - 1, big + 1)
word w = 60000
byte k = 200
long c = w * 1000 + k        -- word and byte widen to long
print(c, long(w) * 30)
print(a << 4, b >> 3, a & $FF00, a | 1)
print(a ~ -1, ~a)
print(a > b, a < b, a == 100000, b ~= -250000, a >= 100000, b <= -250001)
print(abs(b), min(a, b), max(a, b), clamp(5000000, 0, 999999))
print(word(a), byte(a), sword(b), long(-5))
-- a long array, a long field, a long parameter and result
long tab[] = {1, 70000, -3, 4000000000 - 4000000000}
struct Acc
    long total
    byte n
end
Acc acc
function add(Acc x, long v) -> long
    x.total += v
    x.n += 1
    return x.total
end
for i = 0, 3 do
    add(acc, tab[i])
end
print(acc.total, acc.n, \"total: \" .. str(acc.total * 2))
long i = 0
long sum = 0
while i < 100000 do
    sum += i
    i += 1000
end
print(sum)
",
        "100000 -250000 -150000 350000\n300000 -700000 97406784\n-35714 -2 333333333\n2147483647 -2147483648 -2147483648\n60000200 1800000\n1600000 -31250 34304 100001\n-100001 -100001\ntrue false true false true false\n250000 -250000 100000 999999\n34464 160 12144 -5\n69998 4 total: 139996\n4950000\n",
    );
}

#[test]
fn run_fixed16() {
    expect(
        "fixed16_basic",
        "fixed16 a = 1000.5
fixed16 b = -2.25
fixed16 tiny = 0.0001
print(a, b, a + b, a - b)
print(a * b, a / b)
print(a * 3, a / 4, b * -2, fixed16(7), fixed16(-300))
fixed f = 1.5
fixed16 g = f                  -- fixed widens to fixed16
print(g, g * g, g / 3, fixed(a / 100), long(a), word(a), sword(b))
print(a > b, b < -2, a == 1000.5, tiny > 0)
fixed16 pi = 3.14159
fixed16 r = 12.5
print(pi * r * r)
fixed16 x = 0
for k = 1, 10 do
    x += 0.1
end
print(x, abs(b), -a, min(a, b), max(a, b))
fixed16 v[] = {0.5, -1.25, 2}
print(v[0] + v[1] + v[2])
",
        "1000.5 -2.25 998.25 1002.75
-2251.125 -444.6666\n3001.5 250.125 4.5 7 -300\n1.5 2.25 0.5 10 1000 1000 -3\ntrue true true true\n490.8727\n1 2.25 -1000.5 -2.25 1000.5\n1.25\n",
    );
}

#[test]
fn long_errors() {
    assert!(err("long a = 5\nword w = a").contains("narrow"));
    assert!(err("fixed16 a = 1.5\nlong l = a").contains("long(x)"));
    assert!(err("word w = 5\nfixed16 f = w").contains("fixed16(x)"));
    assert!(err("fixed16 f = 1.5\nfixed16 g = f & 1").contains("bitwise"));
    assert!(err("long a = 5\nlong b = a / 0").contains("division by zero"));
    assert!(err("long a = 5000000000").contains("invalid number"));
    assert!(err("fixed16 a = 1.5\nfor i = a, a do\nend").contains("`while`"));
    assert!(err("fixed f = 200.5").contains("does not fit"));
}

#[test]
fn run_struct_values() {
    expect(
        "struct_values",
        "struct Point
    sword x
    sword y
end
class Ship
    Point pos
    byte hp = 3
    string name
    function init(sword x, sword y)
        self.pos = Point(x, y)
        self.name = \"ship\"
    end
    function hit() -> byte
        self.hp -= 1
        return self.hp
    end
    function describe() -> string
        return self.name .. \" \" .. str(self.pos.x) .. \",\" .. str(self.pos.y) .. \" hp\" .. str(self.hp)
    end
end
class Boss extends Ship
    byte shield = 2
    function init(sword x, sword y)
        super.init(x, y)
        self.name = \"boss\"
        self.hp = 9
    end
    function hit() -> byte
        if self.shield > 0 then
            self.shield -= 1
            return self.hp
        end
        return super.hit()
    end
end
function add(Point a, Point b) -> Point
    return Point(a.x + b.x, a.y + b.y)
end
function mid(Point a, Point b) -> Point
    Point m = add(a, b)
    m.x /= 2
    m.y /= 2
    return m
end
function show(Ship s)
    print(s.describe())
end
Point p = Point(3, -4)
Point q = {10, 20}
Point r = add(p, q)
print(r.x, r.y)
r = mid(Point(0, 0), {8, 6})
print(r.x, r.y)
var z = add(r, r)
print(z.x, z.y)
p = Point(p.y, p.x)
print(p.x, p.y)
Point pts[] = {{1, 2}, {3, 4}, {5}}
print(pts[0].x, pts[1].y, pts[2].x, pts[2].y)
Ship s = Ship(1, 2)
Boss b = Boss(7, 8)
print(s.describe())
print(b.describe(), b.shield)
print(b.hit(), b.hit(), b.hit(), s.hit())
show(b)
Ship copy = b
print(copy.describe())
Ship fleet[] = {{{1, 1}, 5, \"a\"}, {{2, 2}}}
print(fleet[0].describe(), fleet[1].hp, fleet[1].name == \"\")
function local_test()
    Point a = {100, 200}
    Point c = Point(1)
    print(a.x + a.y, c.x, c.y)
    a.x = 0
end
local_test()
local_test()
",
        "13 16\n4 3\n8 6\n-4 3\n1 4 5 0\nship 1,2 hp3\nboss 7,8 hp9 2\n9 9 8 2\nboss 7,8 hp8\nboss 7,8 hp8\na 1,1 hp5 3 true\n300 1 0\n300 1 0\n",
    );
}

#[test]
fn struct_value_errors() {
    assert!(err("struct P\n byte x\nend\nbyte n = P(1)").contains("makes a `P`"));
    assert!(err("struct P\n byte x\nend\nP p = {1, 2}").contains("2 values"));
    assert!(err("struct P\n byte x\nend\nstruct Q\n byte x\nend\nQ q\nP p = q").contains("not a `P`"));
    assert!(err("class A extends B\nend").contains("unknown parent"));
    assert!(err("class A\n function f()\n  super.f()\n end\nend").contains("`super`"));
    assert!(err("struct P\n byte x\nend\nP p = P(1, 2)").contains("has 1 fields"));
}

#[test]
fn run_struct_lists_at_run_time() {
    expect(
        "struct_lists",
        "struct V
    sword x
    sword y
end
struct Pix
    V at
    byte c
end
V v = {3, 4}
v = {v.y, v.x}
print(v.x, v.y)
sword k = 7
V w = {k, k * 2}
Pix p = {{1, 2}, rgb(7, 0, 0)}
Pix q = {w, rgb(0, 7, 0)}
print(w.x, w.y, p.at.y, p.c, q.at.y, q.c)
",
        "4 3\n7 14 2 224 14 28\n",
    );
}

#[test]
fn run_struct_var_and_explicit_method() {
    expect(
        "struct_var",
        "struct Vec
    sword x
    sword y
end
function add(Vec p, Vec q) -> Vec
    return Vec(p.x + q.x, p.y + q.y)
end
class A
    byte n = 1
    function who() -> byte
        return self.n
    end
end
class B extends A
    function who() -> byte
        return 100 + A.who(self)
    end
end
var d = add({1, 2}, {3, 4})
B b
print(d.x, d.y, b.who(), A.who(b))
",
        "4 6 101 1\n",
    );
    assert!(err("struct V\n byte x\nend\nfunction f() -> V\n return {1}\nend\nbyte k = f().x").contains("in a variable first"));
}

#[test]
fn run_branches_match_bool_values() {
    // every condition as a jump (if) and as a value (bool v = ...) must agree
    let conds = [
        "x > 100 or not (x < 50 and x ~= 7)",
        "x > 254",
        "x <= 3",
        "not (x == 0)",
        "s < 0",
        "s >= 0",
        "s > -1",
        "s <= 126",
        "s > 126 or s < -127",
        "w == 0",
        "w ~= 0",
        "w > 65000",
        "w <= 1200",
        "sw < 0",
        "sw >= 0 and x ~= 3 or s < -100",
        "not (sw > -2) and not (w == 300)",
    ];
    let mut src = String::from("word bad = 0\nfor i = 0, 255 do\n    byte x = byte(i)\n    sbyte s = sbyte(x)\n    word w = word(x) * 300\n    sword sw = sword(w)\n");
    for (k, c) in conds.iter().enumerate() {
        src.push_str(&format!(
            "    bool v{k} = {c}\n    bool j{k} = false\n    if {c} then j{k} = true end\n    if v{k} ~= j{k} then bad += 1 end\n"
        ));
    }
    src.push_str("end\nword n = 0\nwhile n < 10 or n == 12 do n += 1 end\nprint(bad, n)\n");
    expect("r_branches", &src, "0 10\n");
}

#[test]
fn run_update_in_place() {
    // t op= x on struct array fields (address once) must match plain variables
    let src = r#"
struct T
    byte b
    sbyte s
    word w
    sword sw
    fixed f
end
T t[4]
byte b = 0
sbyte s = 0
word w = 0
sword sw = 0
fixed f = 0.0
word bad = 0
byte k = 2
for i = 0, 40 do
    byte v = byte(i * 37)
    sbyte sv = sbyte(v)
    t[k].b += v       b += v
    t[k].b -= 3       b -= 3
    t[k].b += 1       b += 1
    t[k].b -= 255     b -= 255
    t[k].b &= 0xF7    b &= 0xF7
    t[k].b |= v       b |= v
    t[k].s += sv      s += sv
    t[k].s -= 1       s -= 1
    t[k].w += v       w += v
    t[k].w += 1       w += 1
    t[k].w -= 700     w -= 700
    t[k].w = t[k].w ~ 0x0F0F   w = w ~ 0x0F0F
    t[k].w -= word(v) * 3   w -= word(v) * 3
    t[k].w += sv      w += sv
    t[k].sw += sv     sw += sv
    t[k].sw -= 1      sw -= 1
    t[k].sw -= sw / 4
    sw -= sw / 4
    t[k].f += 1.25    f += 1.25
    t[k].f -= f / 8.0
    f -= f / 8.0
    if t[k].b ~= b or t[k].s ~= s or t[k].w ~= w or t[k].sw ~= sw or t[k].f ~= f then bad += 1 end
end
print(bad, t[1].w, t[3].b)
"#;
    expect("r_inplace", src, "0 0 0\n");
}

#[test]
fn run_word_byte_loads() {
    let src = r#"
struct Q
    byte pad
    word w
    sword s
end
Q q[3]
word g = 0x1234
sword n = -2
q[2].w = 0xABCD
q[2].s = -300
word a[4] = {1, 0x0201, 0xFF80, 4}
byte i = 2
print(byte(g), byte(g >> 8), byte(n), byte(n >> 8))
print(byte(q[i].w), byte(q[i].w >> 8), byte(q[i].s), byte(q[i].s >> 8))
print(byte(a[i]), byte(a[i] >> 8), sbyte(a[i]))
"#;
    expect("r_wordbyte", src, "52 18 254 255\n205 171 212 254\n128 255 -128\n");
}

#[test]
fn run_field_by_field() {
    let src = r#"
struct M
    word x
    sword y
    byte bx
    sbyte dx
    word dw
    fixed f
    fixed df
end
M m[3]
byte j = 1
m[j].x = 1000  m[j].y = -5  m[j].bx = 250  m[j].dx = -3  m[j].dw = 0x0F0F
m[j].f = 1.5  m[j].df = 0.25
m[j].x += m[j].dx
m[j].y -= m[j].dx
m[j].bx += m[j].dx
m[j].dw = m[j].dw ~ m[j].x
m[j].dw |= m[j].bx
m[j].x &= m[j].dw
m[j].f -= m[j].df
m[j].dx = -m[j].dx
m[j].y = -m[j].y
print(m[j].x, m[j].y, m[j].bx, m[j].dw, m[j].f, m[j].dx)
print(m[0].x, m[2].y)
"#;
    // x = 997; y = -2; bx = 247; dw = $F0F ^ 997 = $CEA, | 247 = $CFF (3327);
    // x = 997 & 3327 = 229; f = 1.25; dx = 3; y = 2
    expect("r_fieldfield", src, "229 2 247 3327 1.25 3\n0 0\n");
}

#[test]
fn run_print_number_edges() {
    expect(
        "r_numedges",
        "word a[9] = {0, 9, 10, 99, 100, 1000, 10000, 60009, 65535}\nfor i = 0, 8 do write(a[i], \" \") end\nprint()\nsword s = -32768\nprint(s, sword(-1), sword(-10), str(word(40000)))",
        "0 9 10 99 100 1000 10000 60009 65535 \n-32768 -1 -10 40000\n",
    );
}

#[test]
fn run_sqrt16_all_values() {
    // floor(sqrt(w)) for every 16-bit w: s*s <= w < (s+1)*(s+1)
    let src = "word bad = 0\nword w = 0\nwhile true do\n    long s = long(sqrt(w))\n    long v = long(w)\n    if s * s > v or (s + 1) * (s + 1) <= v then bad += 1 end\n    if w == 65535 then break end\n    w += 1\nend\nprint(bad, sqrt(word(65535)), sqrt(word(0)), sqrt(word(48)), sqrt(word(49)))\n";
    expect("r_sqrt16", src, "0 255 0 6 7\n");
}

#[test]
fn run_long_add_constant() {
    expect(
        "r_longk",
        "long x = 65535\nx += 1\nprint(x)\nx -= 65537\nprint(x)\nx += 65536\nprint(x)\nx = x - 0\nx = x + 2147418112\nprint(x)\nfixed16 f = 1.5\nf += 2.75\nprint(f)\nf -= 10\nprint(f)",
        "65536\n-1\n65535\n2147483647\n4.25\n-5.75\n",
    );
}

/// The stepped half widths (`l2_ell_next`) equal the square-root formula
/// (`ref_halfw`) on every row, for small radii exhaustively and for a
/// spread of radii up to 255.

#[test]
fn run_vline_matches_plots() {
    let src = r#"
word bad = 0
function vref(word x, byte y, word len, byte c)
    while len ~= 0 do
        plot(x, y, c)
        len -= 1
        if y == 255 then break end
        y += 1
    end
end
function check(word x, byte y, word len, word w, byte h)
    vline(x, y, len, 2)
    vref(x, y, len, 1)
    vline(x, y, len, 3)
    for yy = 0, h do
        for xx = 0, w - 1 do
            byte p = point(xx, byte(yy))
            if p == 1 or p == 2 then bad += 1 end
        end
    end
    layer2_clear(0)
end
layer2_visible(true)
check(0, 0, 192, 256, 191)
check(255, 30, 1000, 256, 191)
check(17, 31, 2, 256, 191)
check(40, 191, 5, 256, 191)
check(40, 200, 5, 256, 191)
check(300, 10, 50, 256, 191)
check(9, 9, 0, 256, 191)
layer2_mode(L2_320)
check(319, 0, 256, 320, 255)
check(100, 250, 30, 320, 255)
check(320, 0, 10, 320, 255)
layer2_mode(L2_640)
check(639, 5, 100, 640, 255)
check(2, 200, 400, 640, 255)
print(bad)
"#;
    expect("r_vline_ref", src, "0\n");
}

#[test]
fn run_mode_200_and_scroll() {
    let src = r#"
layer2_mode(L2_200)
print(layer2_width(), layer2_height())
plot(10, 199, 0xE0)
plot(319, 5, 0x1C)
write(point(10, 199), " ", point(319, 5), " ")
layer2_clear(1)
plot(50, 60, 3)
layer2_scroll(3, -2)
write(point(53, 58), " ", point(50, 60), " ")
layer2_scroll(-3, 2)
print(point(50, 60), point(53, 58))
layer2_clear(3)
fill_rect(0, 0, 320, 200, 0xE0)
layer2_scroll(0, 5)
print(point(10, 2), point(10, 7))
layer2_mode(L2_256)
plot(0, 0, 0xE0)
layer2_scroll(0, 1)
print(point(0, 1), point(0, 0), layer2_height())
"#;
    expect("r_mode200", src, "320 200\n224 28 3 1 3 1\n3 224\n224 0 192\n");
}

#[test]
fn run_hline_matches_plots() {
    let src = r#"
word bad = 0
function check(word x, byte y, word len)
    hline(x, y, len, 2)
    for i = 0, 300 do
        if word(i) < len then plot(x + word(i), y, 1) end
    end
    hline(x, y, len, 3)
    for yy = 0, 191 do
        for xx = 0, 255 do
            byte p = point(xx, byte(yy))
            if p == 1 or p == 2 then bad += 1 end
        end
    end
    layer2_clear(0)
end
layer2_visible(true)
check(0, 0, 256)
check(10, 5, 31)
check(10, 6, 32)
check(10, 7, 33)
check(240, 100, 100)
check(0, 191, 300)
check(5, 192, 50)
check(256, 50, 10)
check(100, 33, 1)
check(100, 34, 0)
print(bad)
"#;
    expect("r_hline_ref", src, "0\n");
}

#[test]
fn run_hline_hires_matches_plots() {
    let src = r#"
word bad = 0
function check(word x, byte y, word len, word w)
    hline(x, y, len, 2)
    word i = 0
    while i < len do
        if x + i < w then plot(x + i, y, 1) end
        i += 1
    end
    hline(x, y, len, 3)
    for xx = 0, w - 1 do
        for yy = 0, 2 do
            byte p = point(xx, y + byte(yy))
            if p == 1 or p == 2 then bad += 1 end
        end
    end
    layer2_clear(0)
end
layer2_visible(true)
layer2_mode(L2_320)
check(0, 10, 320, 320)
check(31, 11, 2, 320)
check(30, 12, 70, 320)
check(300, 13, 100, 320)
check(64, 14, 1, 320)
check(320, 15, 5, 320)
check(5, 16, 0, 320)
layer2_mode(L2_640)
check(0, 10, 640, 640)
check(1, 11, 1, 640)
check(1, 12, 2, 640)
check(1, 13, 3, 640)
check(2, 14, 1, 640)
check(63, 15, 66, 640)
check(600, 16, 100, 640)
check(639, 17, 9, 640)
check(640, 18, 4, 640)
print(bad)
"#;
    expect("r_hline_hi", src, "0\n");
}

#[test]
fn run_string_append_in_place() {
    let src = r#"
string s = "ab"
s = s .. s .. "-" .. 42 .. str(word(7)) .. chr(65)
print(s)
string t = ""
for i = 1, 70 do t = t .. "x" end
print(len(t))
string u = "q"
function grab() -> string
    u = "zz"
    return "!"
end
u = u .. grab()
print(u)
"#;
    expect("r_sappend", src, "abab-427A\n64\nq!\n");
}

#[test]
fn run_plot_y_offset() {
    expect(
        "r_ploty",
        "layer2_visible(true)\nbyte y = 10\nword x = 300\nplot(5, y + 3, 7)\nplot(6, y - 2, 8)\nplot(x - 290, y + 250, 9)\nprint(point(5, 13), point(6, 8), point(10, 4))",
        "3 8 9\n", // (the Agon's 64 colours: 7 reads back as 3)
    );
}

#[test]
fn file_append_keeps_contents() {
    let (_, fs) = run_sd(
        "file_app",
        r#"
byte b[1]
b[0] = '!'
byte h = file_open("log.txt", FILE_APPEND)
file_write(h, addr(b), 1)
file_close(h)
"#,
        &[("log.txt", b"abc")],
    );
    assert_eq!(fs.files["log.txt"], b"abc!");
}



// ---- the Agon's hardware: keyboard, graphics, screen, interrupts ----

#[test]
fn run_keyboard() {
    let src = r#"
print(key(KEY_Q), key(KEY_SPACE), key(KEY_A))
byte k = KEY_SPACE
print(key(k), any_key())
"#;
    let (out, _) = run_with("r_keys", src, |m| {
        m.press(16); // Q
        m.press(98); // SPACE
    })
    .unwrap();
    assert_eq!(out, "true true false\ntrue true\n");
    expect("r_nokey", "print(any_key())", "false\n");
}

#[test]
fn run_layer2_pixels() {
    let src = r#"
layer2_visible(true)
layer2_clear(0)
plot(0, 0, 0xFF)
plot(255, 191, rgb(7, 0, 0))
plot(10, 200, 0x1C)            -- off screen: ignored
hline(250, 40, 20, 0x03)       -- clipped at x = 255
fill_rect(100, 60, 10, 5, 0x1C)
rect(20, 100, 30, 20, 0xFC)
line(0, 150, 63, 181, 0xE0)
print(point(0, 0), point(255, 191), point(1, 0), point(10, 200))
"#;
    let (out, m) = run_with("r_l2", src, |_| {}).unwrap();
    // RRRGGGBB -> the VDP's RGB222 and back: the low bits of R and G are lost
    assert_eq!(out, "255 224 0 0\n");
    let v = &m.vdp;
    // L2_256: 256x192 in the middle of the 320x240 screen
    let px = |x: i32, y: i32| v.pixel(x + 32, y + 24);
    assert_eq!(px(0, 0), 63);
    assert_eq!(px(255, 191), 0x30);
    assert!((250..256).all(|x| px(x, 40) == 0x03));
    assert_eq!(px(256, 40), 0, "hline clipped to the 256 wide area");
    assert!((100..110).all(|x| (60..65).all(|y| px(x, y) == 0x0C)));
    assert_eq!(px(110, 60), 0);
    assert_eq!(px(20, 100), 0x3C);
    assert_eq!(px(49, 119), 0x3C);
    assert_eq!(px(30, 110), 0, "rect is an outline");
    assert_eq!(px(0, 150), 0x30);
    assert_eq!(px(63, 181), 0x30);
    let on_line = (0..64).filter(|&x| (150..182).any(|y| px(x, y) == 0x30)).count();
    assert_eq!(on_line, 64, "one pixel per column for a shallow line");
}

#[test]
fn run_layer2_double_buffer() {
    let src = r#"
layer2_visible(true)
layer2_clear(0xE0)
layer2_flip()
layer2_clear(0x1C)
plot(5, 5, 0xFF)
print(point(5, 5), point(0, 0))
layer2_flip()
print(point(0, 0))
"#;
    let (out, m) = run_with("r_l2_flip", src, |_| {}).unwrap();
    assert_eq!(out, "255 28\n224\n");
    assert!(m.vdp.swaps >= 2);
    assert_eq!(m.vdp.shown_pixel(5 + 32, 5 + 24), 63, "the drawn buffer is now shown");
}

#[test]
fn run_double_buffered_text_200() {
    // 320x200 has 25 text rows: the kept text scrolls at the 25th
    let src = "layer2_mode(L2_200)\nfor i = 1, 30 do print(i) end\nlayer2_flip()\nat(40, 3)\nwrite(\"z\")\nlayer2_flip()";
    let (_, m) = run_with("r_dbl200", src, |_| {}).unwrap();
    let t = m.vdp.text();
    let rows: Vec<&str> = t.lines().collect();
    assert_eq!(rows[0].trim(), "7", "{t}");
    assert_eq!(rows[23].trim(), "30", "{t}");
    assert!(rows.len() > 24 && rows[24].get(3..4) == Some("z"), "{t:?}");
}

#[test]
fn run_frame_interrupt() {
    expect("r_frame_irq", "byte n = 0\ninterrupt frame\n    n += 1\nend\npause(5)\nprint(n >= 5, frames() >= 5)", "true true\n");
}

#[test]
fn run_text_screen() {
    let src = "for i = 1, 40 do print(i) end\nat(0, 5)\nwrite(\"x\")";
    let (_, m) = run_with("r_text", src, |_| {}).unwrap();
    let t = m.vdp.text();
    let rows: Vec<&str> = t.lines().collect();
    let last = rows.iter().rposition(|r| r.trim() == "40").expect(&t);
    assert_eq!(rows[last - 1].trim(), "39", "{t}");
    assert!(rows[0].starts_with(&format!("{}", 40 - last)[..]), "{t}");
    assert_eq!(&rows[0][5..6], "x", "{t}");
}

#[test]
fn file_write_read_seek_size() {
    let (out, fs) = run_sd(
        "file_rw",
        r#"
byte buf[16]
byte h = file_open("out.txt", FILE_WRITE)
print(h ~= FILE_ERROR, file_status)
for i = 0, 9 do buf[i] = '0' + i end
print(file_write(h, addr(buf), 10))
file_close(h)

h = file_open("out.txt", FILE_READ)
print(file_size(h))
file_seek(h, 4)
print(file_read(h, addr(buf), 16), buf[0] - '0', file_pos(h))
print(file_read(h, addr(buf), 16))
file_close(h)

h = file_open("out.txt", FILE_APPEND)
buf[0] = 'X'
file_write(h, addr(buf), 1)
file_close(h)

h = file_open("missing.txt", FILE_READ)
print(h == FILE_ERROR, file_status ~= 0)
print(file_delete("out.txt"), file_delete("out.txt"))
"#,
        &[],
    );
    assert_eq!(out, "true 0\n10\n10\n6 4 10\n0\ntrue true\ntrue false\n");
    assert!(fs.files.is_empty());
    assert_eq!(fs.open_handles(), 0);
}

#[test]
fn file_getc_and_load_into_far_array() {
    let data: Vec<u8> = (0..3000u32).map(|i| (i * 7 + i / 256) as u8).collect();
    let sum: u32 = data.iter().map(|&b| b as u32).sum();
    let (out, _) = run_sd(
        "file_getc",
        r#"
far byte big[20000]
byte chunk[256]
byte h = file_open("data.bin", FILE_READ)
word n = 0
word sum = 0
word c = file_getc(h)
while c ~= FILE_EOF do
    sum += c
    n += 1
    c = file_getc(h)
end
file_close(h)
print(n, sum)
h = file_open("data.bin", FILE_READ)
word total = 0
word got = file_read(h, addr(chunk), 256)
while got > 0 do
    for i = 0, got - 1 do big[total + i] = chunk[i] end
    total += got
    got = file_read(h, addr(chunk), 256)
end
file_close(h)
word s2 = 0
for i = 0, total - 1 do s2 += big[i] end
print(total, s2, big[2999])
"#,
        &[("data.bin", &data)],
    );
    assert_eq!(out, format!("3000 {}\n3000 {} {}\n", sum as u16, sum as u16, data[2999]));
}

#[test]
fn run_recursion_methods_strings_and_ordinary_calls() {
    expect(
        "rec_more",
        "class Node
    byte value
    function count(byte n) -> byte
        if n == 0 then return self.value end
        return self.value + self.count(n - 1)
    end
end
Node a
a.value = 3
function stars(byte n) -> string
    if n == 0 then return \"\" end
    return \"*\" .. stars(n - 1)
end
word moves = 0
function hanoi(byte n, byte from, byte to, byte via)
    if n == 0 then return end
    hanoi(n - 1, from, via, to)
    moves += 1
    hanoi(n - 1, via, to, from)
end
hanoi(10, 1, 3, 2)
print(a.count(4), stars(5), moves)
",
        "15 ***** 1023\n",
    );
    // a non-recursive call gets no save/restore code
    let asm = ok("function f(byte x) -> byte\n return x + 1\nend\nfunction g() -> byte\n return f(1)\nend\nprint(g())");
    assert!(!asm.contains("recursive call") && !asm.contains("call rt_stack_overflow"));
}

#[test]
fn recursion_stack_overflow_is_caught() {
    let src = "function down(word n) -> word\n    byte pad[40]\n    pad[0] = 1\n    return down(n + 1) + 1\nend\nprint(down(0))\n";
    let (bin, syms) = build_opts("rec_overflow", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    let handler = syms["rt_stack_overflow"];
    for _ in 0..20_000_000u64 {
        if m.pc == handler {
            return;
        }
        m.step().unwrap();
    }
    panic!("the stack overflow handler was not reached");
}

#[test]
fn run_large_main_program() {
    let (nblock, nline) = (60u16, 60u16);
    let mut src = String::from("word s = 1\nbyte pass = 0\nwhile true do\n    pass += 1\n    if pass > 2 then break end\n");
    for b in 0..nblock {
        src += &format!("    if s ~= {} or pass > 0 then\n", 70000 % 65536 + b as u32);
        for j in 0..nline {
            src += &format!("        s = s * 3 + {}\n", b * 7 + j);
        }
        src += "    end\n";
    }
    src += "end\nprint(s, pass)\n";
    let mut v: u16 = 1;
    for _ in 0..2 {
        for b in 0..nblock {
            for j in 0..nline {
                v = v.wrapping_mul(3).wrapping_add(b * 7 + j);
            }
        }
    }
    expect("r_big_main", &src, &format!("{v} 3\n"));
}

#[test]
fn include_assets_relative_to_their_file() {
    let dir = std::env::temp_dir().join("lz80nc_inc_asset_src_agon");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("gfx/pics")).unwrap();
    std::fs::copy(examples().join("assets/badge.png"), dir.join("gfx/pics/badge.png")).unwrap();
    std::fs::write(dir.join("gfx/pictures.lz80n"), "asset badge = image(\"pics/badge.png\")\n").unwrap();
    std::fs::write(dir.join("main.lz80n"), "include \"gfx/pictures.lz80n\"\nlayer2_visible(true)\ndraw_image(badge, 10, 10)\n").unwrap();
    let main = dir.join("main.lz80n");
    let src = std::fs::read_to_string(&main).unwrap();
    let r = crate::compile_for(&src, Some(&main), true, &dir);
    assert!(r.is_ok(), "{:?}", r.err().map(|e| e.iter().map(|d| d.to_string()).collect::<Vec<_>>()));
}

#[test]
fn run_dma_and_addr() {
    let src = r#"
byte src[8]
byte dst[8]
for i = 0, 7 do src[i] = i * 10 end
dma_copy(addr(src), addr(dst), 8)
print(dst[0], dst[3], dst[7])
dma_fill(addr(dst[2]), 4, 99)
print(dst[1], dst[2], dst[5], dst[6])
struct P
    word a
    byte b
end
P p
P q
p.a = 1234
p.b = 7
dma_copy(addr(p), addr(q), 3)
print(q.a, q.b, addr(q) - addr(p))
dma_copy(addr(src), addr(dst), 0)
"#;
    expect("r_dma", src, "0 30 70\n10 99 99 60\n1234 7 3\n");
}

#[test]
fn far_arrays_start_cleared() {
    let src = "far byte z[20000]\nfar byte t[3] = {7, 8, 9}\nprint(z[0], z[12345], z[19999], t[1])";
    let (bin, syms) = build_opts("r_far_zero", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    // garbage where the far arrays go
    let z = syms["far_z"];
    assert!(z >= 0x040000 + bin.len() as u32, "far_z at {z:06X}");
    for a in z..z + 20000 {
        m.mem[a as usize] = 0xAA;
    }
    m.run(2_000_000_000).unwrap();
    assert_eq!(m.printed, "0 0 0 8\n");
}

#[test]
fn long_data_lines() {
    let text = "r".repeat(200);
    let nums: Vec<String> = (0..150).map(|i| (i * 400).to_string()).collect();
    let longs: Vec<String> = (0..70).map(|i| (i * 100_000).to_string()).collect();
    let src = format!(
        "const T = \"{text}\"\nword w[] = {{{}}}\nlong q[] = {{{}}}\nprint(w[0], w[32], w[149], q[69])\nprint(T)",
        nums.join(", "),
        longs.join(", ")
    );
    let asm = ok(&src);
    for line in asm.lines().filter(|l| !l.trim_start().starts_with(';')) {
        for (d, size) in [("db ", 1), ("dw ", 2), ("dd ", 4)] {
            let values = line.trim_start().strip_prefix(d).or_else(|| line.split_once(&format!(": {d}")).map(|x| x.1));
            if let Some(v) = values {
                assert!(v.split(',').count() * size <= 128, "{line}");
            }
        }
    }
    let out = run("long_data", &src).unwrap();
    let first: Vec<&str> = out.split_whitespace().take(4).collect();
    assert_eq!(first, ["0", "12800", "59600", "6900000"]);
    assert_eq!(out.matches('r').count(), 200);
}

/// The AY registers the sound runtime keeps (3 chips x 16).
fn ay_regs(m: &Agon, syms: &HashMap<String, u32>) -> [[u8; 16]; 3] {
    let mut a = syms["rt_ay_regs"];
    if a < 0x10000 {
        a += 0x040000;
    }
    let mut r = [[0u8; 16]; 3];
    for (c, chip) in r.iter_mut().enumerate() {
        for (i, v) in chip.iter_mut().enumerate() {
            *v = m.peek(a + (c * 16 + i) as u32);
        }
    }
    r
}

#[test]
fn run_sound_direct() {
    let src = r#"
tone(0, 500)
volume(0, 15)
noise(4, 20)
volume(4, 9)
tone(8, note_period(57))    -- A4
print(note_period(57), note_period(69), note_period(0), playing(0))
vsync()
"#;
    let (bin, syms) = build_opts("r_snd_direct", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    m.run(2_000_000_000).unwrap();
    assert_eq!(m.printed, "249 124 4095 false\n");
    let ay = ay_regs(&m, &syms);
    assert_eq!((ay[0][0], ay[0][1], ay[0][8]), (244u8, 1u8, 15u8));
    assert_eq!(ay[0][7], 0x3F & !1, "chip 0: tone A on");
    assert_eq!(ay[1][6], 20);
    assert_eq!(ay[1][9], 9);
    assert_eq!(ay[1][7], 0x3F & !(8 << 1), "chip 1: noise B on");
    assert_eq!((ay[2][4], ay[2][5]), (249, 0));
    assert_eq!(ay[2][7], 0x3F & !(1 << 2));
    // the VDP was told: channels 0, 4 and 8 have a volume
    let vol = |ch: u8| m.vdp.audio.iter().rev().find(|(_, c)| c[0] == ch && c[1] == 2).map(|(_, c)| c[2]);
    assert!(vol(0).unwrap_or(0) > 0, "{:?}", m.vdp.audio);
    assert!(vol(4).unwrap_or(0) > 0);
    assert!(vol(8).is_some());
}

/// sound_wave and the fade of a tune's notes (~n): a sine on channel 0,
/// every note's volume dropping every 2 frames, held again after `~0`
#[test]
fn run_sound_wave_and_fade() {
    let src = r#"
sound_wave(0, 3)
play(0, "v15~2 c20 ~0 e20")
for i = 1, 50 do vsync() end
"#;
    let (bin, syms) = build_opts("r_snd_fade", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    m.run(2_000_000_000).unwrap();
    let ch0: Vec<&Vec<u8>> = m.vdp.audio.iter().map(|(_, c)| c).filter(|c| c[0] == 0).collect();
    assert!(ch0.iter().any(|c| c[1] == 4 && c[2] == 3), "a sine: {ch0:?}");
    // both notes' pitches go out (a sine is a tone, not the noise)
    // (C4 = 261 Hz, E4 = 330 Hz; the period's two registers are written
    // one by one, so a value between them may go out too)
    let freqs: Vec<u16> = ch0.iter().filter(|c| c[1] == 3).map(|c| c[2] as u16 | (c[3] as u16) << 8).collect();
    assert!(freqs.iter().any(|f| f.abs_diff(261) <= 3), "c: {freqs:?}");
    assert!(freqs.iter().any(|f| f.abs_diff(330) <= 3), "e: {freqs:?}");
    // the volumes sent: the first note fades step by step, the second is held
    let vols: Vec<u8> = ch0.iter().filter(|c| c[1] == 2).map(|c| c[2]).collect();
    let top = vols.iter().position(|&v| v == 127).expect("the note starts at full volume");
    let falling = vols[top..].windows(2).take_while(|w| w[1] < w[0]).count();
    assert!(falling >= 6, "the note fades: {vols:?}");
    assert!(vols.len() < 16, "the second note is held: {vols:?}");
}

#[test]
fn run_sound_play_and_beep() {
    let src = r#"
play(1, "o4 l4 c e8 r2 >c#")
beep(3, 69, 3)             -- A5 on chip 1, voice A
while true do vsync() end
"#;
    let (bin, syms) = build_opts("r_snd_play", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    let mut shots = vec![];
    for _ in 0..30 {
        m.run_frames(1).unwrap();
        shots.push(ay_regs(&m, &syms));
    }
    let period = |s: &[[u8; 16]; 3], chip: usize, v: usize| s[chip][v * 2] as u16 | (s[chip][v * 2 + 1] as u16) << 8;
    let c4 = 1_750_000.0 / (16.0 * 440.0 * 2f64.powf((48.0 - 57.0) / 12.0));
    let e4 = 1_750_000.0 / (16.0 * 440.0 * 2f64.powf((52.0 - 57.0) / 12.0));
    let cs5 = 1_750_000.0 / (16.0 * 440.0 * 2f64.powf((61.0 - 57.0) / 12.0));
    let seq: Vec<(u16, u8)> = shots.iter().map(|s| (period(s, 0, 1), s[0][9])).collect();
    let first_c = seq.iter().position(|&(p, v)| p == c4.round() as u16 && v == 12).expect("c4 plays");
    let at = |k: usize| seq[first_c + k];
    assert_eq!(at(2).1, 12);
    assert_eq!(at(3).1, 0, "gap before the next note");
    assert_eq!(at(4).0, e4.round() as u16);
    assert_eq!(at(4).1, 12);
    assert_eq!(at(12).1, 0, "rest");
    assert_eq!(at(14).0, cs5.round() as u16);
    assert_eq!(at(14).1, 12);
    let end = seq.iter().rposition(|&(_, v)| v != 0).unwrap();
    assert!(seq[end + 1..].iter().all(|&(_, v)| v == 0), "silent after the tune");
    let beep: Vec<u8> = shots.iter().map(|s| s[1][8]).collect();
    assert_eq!(beep.iter().filter(|&&v| v == 12).count(), 3, "beep lasts 3 frames: {beep:?}");
    assert_eq!(*beep.last().unwrap(), 0);
    // and the VDP heard channel 1 (frequency commands)
    assert!(m.vdp.audio.iter().any(|(_, c)| c[0] == 1 && c[1] == 3), "{:?}", &m.vdp.audio[..20.min(m.vdp.audio.len())]);
}

/// RRRGGGBB -> the VDP's colour index 00RRGGBB.
fn rgb222(p: u8) -> u8 {
    (p >> 6) << 4 | ((p >> 3) & 3) << 2 | (p & 3)
}

fn image_pixel(x: usize, y: usize) -> u8 {
    if (x, y) == (1, 1) { 0xE3 } else { ((x % 8) << 5 | (y % 8) << 2) as u8 }
}

/// A 100x90 picture: R = x % 8, G = y % 8, (1, 1) transparent.
fn test_picture() -> String {
    let (w, h) = (100usize, 90usize);
    let mut rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let a = if (x, y) == (1, 1) { 0 } else { 255 };
            rgba.extend([((x % 8) << 5) as u8, ((y % 8) << 5) as u8, 0, a]);
        }
    }
    let dir = std::env::temp_dir().join("lz80nc_assets");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("part-{:?}.png", std::thread::current().id()).replace(['(', ')'], ""));
    std::fs::write(&path, crate::assets::encode_png(w as u32, h as u32, &rgba)).unwrap();
    path.display().to_string().replace('\\', "/")
}

/// The 256x192 area (L2_256) against a function of the wanted RRRGGGBB colour.
fn check_l2_256(m: &Agon, want: impl Fn(i32, i32) -> u8) {
    for sy in 0..192i32 {
        for sx in 0..256i32 {
            assert_eq!(m.vdp.pixel(sx + 32, sy + 24), rgb222(want(sx, sy)), "pixel {sx},{sy}");
        }
    }
}

#[test]
fn run_draw_image() {
    let src = format!(
        "asset pic = image(\"{}\")\nlayer2_visible(true)\nprint(image_width(pic), image_height(pic))\n\
         draw_image(pic, -10, 120)\ndraw_image(pic, 200, -5)\ndraw_image(pic, 300, 0)\ndraw_image(pic, 0, -200)",
        test_picture()
    );
    let (out, m) = run_with("r_draw_image", &src, |_| {}).unwrap();
    assert_eq!(out, "100 90\n");
    check_l2_256(&m, |sx, sy| {
        let mut want = 0;
        for (ox, oy) in [(-10, 120), (200, -5)] {
            let (ix, iy) = (sx - ox, sy - oy);
            if (0..100).contains(&ix) && (0..90).contains(&iy) {
                let p = image_pixel(ix as usize, iy as usize);
                if p != 0xE3 {
                    want = p;
                }
            }
        }
        want
    });
    assert!(err("byte n = 1\ndraw_image(n, 0, 0)").contains("image asset"));
}

#[test]
fn run_draw_image_part() {
    let parts: [(i32, i32, i32, i32, i32, i32); 9] = [
        (20, 30, 5, 6, 16, 16),
        (250, 100, 90, 80, 30, 30),
        (-3, -4, 40, 50, 12, 12),
        (180, 150, 50, 75, 20, 12),
        (60, 120, 0, 85, 300, 300),
        (150, 10, 0, 0, 4, 4),
        (100, 60, 100, 0, 5, 5),
        (100, 60, 0, 90, 5, 5),
        (100, 60, 0, 0, 0, 5),
    ];
    let mut src = format!("asset pic = image(\"{}\")\nlayer2_visible(true)\n", test_picture());
    for (x, y, px, py, w, h) in parts {
        src += &format!("draw_image_part(pic, {x}, {y}, {px}, {py}, {w}, {h})\n");
    }
    src += "print(1)\n";
    let (out, m) = run_with("r_draw_image_part", &src, |_| {}).unwrap();
    assert_eq!(out, "1\n");
    check_l2_256(&m, |sx, sy| {
        let mut want = 0;
        for (x, y, px, py, w, h) in parts {
            let (ix, iy) = (sx - x + px, sy - y + py);
            if sx >= x && sx < x + w && sy >= y && sy < y + h && ix < 100 && iy < 90 {
                let p = image_pixel(ix as usize, iy as usize);
                if p != 0xE3 {
                    want = p;
                }
            }
        }
        want
    });
    assert!(err("asset s = \"x.bin\"\ndraw_image_part(s, 0, 0, 0, 0, 8, 8)").contains("image asset"));
}

#[test]
fn circle_outline_is_closed() {
    let shapes = ["circle(128, 96, 60, 0xFF)", "ellipse(128, 96, 100, 30, 0xFF)", "ellipse(128, 96, 20, 90, 0xFF)", "circle(20, 20, 3, 0xFF)"];
    for (i, src) in shapes.iter().enumerate() {
        let (_, m) = run_with(&format!("r_circle_closed{i}"), src, |_| {}).unwrap();
        let px: Vec<(i32, i32)> = (0..192)
            .flat_map(|y| (0..256).map(move |x| (x, y)))
            .filter(|&(x, y)| m.vdp.pixel(x + 32, y + 24) == 63)
            .collect();
        assert!(px.len() > 10, "{src}: {} pixels", px.len());
        let set: std::collections::HashSet<_> = px.iter().copied().collect();
        for &(x, y) in &px {
            let n = (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)))
                .filter(|&(dx, dy)| (dx, dy) != (0, 0) && set.contains(&(x + dx, y + dy)))
                .count();
            assert!(n >= 2, "{src}: pixel {x},{y} has {n} neighbours");
        }
    }
}

#[test]
fn run_scroll_and_at() {
    let src = "for i = 1, 30 do print(i) end\nat(0, 5)\nprint(\"x\")\ncls()\nprint(RED, frames() < 1000)\n";
    let (out, m) = run_with("r_scroll", src, |_| {}).unwrap();
    let want: String = (1..=30).map(|i| format!("{i}\n")).collect::<String>() + "x\n2 true\n";
    assert_eq!(out, want);
    assert_eq!(m.vdp.text().trim(), "2 true");
}

#[test]
fn run_print_fast_path() {
    // wrapping at the last column, newlines inside a string, unprintable characters
    let src = r#"
at(0, 75)    -- (80 columns)
write("abcdefgh")
write("x\ny")
print("")
print(str(5) .. "!")
at(5, 0)
write("q\tz")
"#;
    let (_, m) = run_with("r_print_fast", src, |_| {}).unwrap();
    let t = m.vdp.text();
    let lines: Vec<&str> = t.lines().collect();
    assert!(lines[0].trim_end().ends_with("abcde"), "{t}");
    assert!(lines[1].starts_with("fghx"), "{t}");
    assert!(lines[2].starts_with('y'), "{t}");
    assert!(lines[3].starts_with("5!"), "{t}");
    assert!(lines[5].starts_with("q?z"), "{t}");
}

#[test]
fn run_practical_builtins() {
    let src = r#"
cpu_speed(MHZ_7)
seed(1234)
byte bucket[10]
byte bad = 0
for i = 1, 500 do
    word r = random(10)
    if r >= 10 then bad += 1 else bucket[r] += 1 end
end
byte empty = 0
for i = 0, 9 do
    if bucket[i] < 20 then empty += 1 end
end
print(bad, empty)
seed(1234)
word a = random(0)
seed(1234)
print(a == random(0), any_key())
"#;
    let (out, _) = run_with("r_practical", src, |m| m.press(65)).unwrap();
    assert_eq!(out, "0 0\ntrue true\n");
}

#[test]
fn run_vsync_flip_one_frame() {
    // the VDP's swap waits for a VSYNC itself: vsync() + layer2_flip() in a
    // loop is one frame a picture, not two (vsync alone still waits)
    let src = r#"
layer2_mode(L2_320)
word f0 = frames()
for i = 1, 20 do
    plot(i, 5, 0xFF)
    vsync()
    layer2_flip()
end
word f1 = frames()
for i = 1, 20 do vsync() end
print(f1 - f0, frames() - f1)
"#;
    let (out, _) = run_with("r_vsync_flip", src, |_| {}).unwrap();
    let v: Vec<i32> = out.split_whitespace().map(|x| x.parse().unwrap()).collect();
    assert!((20..=22).contains(&v[0]), "vsync + flip: {out}");
    assert!((20..=21).contains(&v[1]), "vsync alone: {out}");
}

#[test]
fn example_fps_meter() {
    // examples/fps.lz80n: the table of the twelve set-ups (about 24 s), all
    // at 60 FPS in the emulator
    let src = std::fs::read_to_string(examples().join("fps.lz80n")).unwrap();
    let (bin, syms) = build_opts("fps", &src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    m.run_frames(2000).unwrap();
    let text = m.vdp.text();
    eprintln!("{text}");
    assert!(text.contains("BOX SPR VS"), "{text}");
    // with vsync() one picture a frame; without it the emulator's eZ80 does
    // not wait for the VDP
    assert_eq!(text.matches(" on  60.0   1.00").count(), 8, "{text}");
    assert_eq!(text.matches(" onb 60.0   1.00").count(), 2, "{text}");
}

#[test]
fn example_games_show_their_fps() {
    // the shooters and the christmas demo show the pictures a second; in
    // the emulator 60, and the shooters' sprites do not pile up frames
    for name in ["shooter", "shooter1", "christmas"] {
        let src = std::fs::read_to_string(examples().join(format!("{name}.lz80n"))).unwrap();
        let (bin, syms) = build_opts(name, &src, false).unwrap();
        let mut m = machine(&bin, &syms, &[]);
        m.run_frames(600).unwrap();
        let text = m.vdp.text();
        assert!(text.contains("FPS 60") || text.contains("FPS 59"), "{name}: {text}");
        let st = &m.vdp.stream;
        let adds = st.windows(3).filter(|w| *w == [23, 27, 0x26]).count();
        assert!(adds < 400, "{name}: {adds} frames added");
    }
}

/// A function's string result as an argument, next to another result of the
/// same function, or of a function that calls it again itself.
pub(crate) const STRING_RESULT_ARGS: &str = r#"
function j(string a, string b) -> string
    return a .. "/" .. b
end
function swap(string a, string b) -> string
    return b .. a
end
function two(string x, string y)
    print(x, y)
end
function again(string x)
    string t = j("z", "z")
    print(x, t)
end
struct Box
    byte n
    function name(string s) -> string
        return s .. self.n
    end
end
two(j("a", "1"), j("b", "2"))
two(j("a", "1"), "c")
again(j("a", "1"))
print(j(j("a", "1"), j("b", "2")), swap(swap("a", "b"), "c"))
Box b
b.n = 7
two(b.name("p"), b.name("q"))
function down(string s, byte n)
    if n > 0 then down(j(s, "x"), n - 1) end
    print(s)
end
down("d", 2)
"#;

#[test]
fn run_string_results_as_arguments() {
    let (out, _) = run_opts("strargs", STRING_RESULT_ARGS, false, |_| {}).unwrap();
    assert_eq!(out.trim_end(), "a/1 b/2\na/1 c\na/1 z/z\na/1/b/2 cba\np7 q7\nd/x/x\nd/x\nd");
}

#[test]
fn example_editor_half_width_font() {
    // examples/editor.lz80n: 80 columns in 640x240, or in 320x240 with a 4x8 font; text
    // typed, wrapped, scrolled, saved and read again; MOS's mode at the end
    const ESC: (u8, u8, u8) = (27, 0, 125);
    const ENTER: (u8, u8, u8) = (13, 0, 143);
    const F2: (u8, u8, u8) = (0, 0, 160);
    const PGDN: (u8, u8, u8) = (0, 0, 148);
    const UP: (u8, u8, u8) = (0, 0, 150);
    const DEL: (u8, u8, u8) = (0, 0, 130);
    const BS: (u8, u8, u8) = (8, 0, 132);
    let ctrl = |c: u8| (c - b'a' + 1, 1, 22 + c - b'a');
    let src = std::fs::read_to_string(examples().join("editor.lz80n")).unwrap();
    let (bin, syms) = build_opts("editor", &src, false).unwrap();
    let long = format!("{}\r\nend", (1..=60).map(|i| format!("row {i}")).collect::<Vec<_>>().join("\r\n"));
    let wide = "x".repeat(100);
    let mut m = machine(&bin, &syms, &[("long.txt", long.as_bytes()), ("wide.txt", wide.as_bytes())]);
    fn keys(m: &mut Agon, ks: &[(u8, u8, u8)]) {
        for &(a, mods, vk) in ks {
            m.key(a, mods, vk);
            m.run_frames(6).unwrap();
        }
    }
    fn typed(m: &mut Agon, s: &str) {
        for b in s.bytes() {
            keys(m, &[(b, 0, 0)]);
        }
    }
    let row = |m: &Agon, r: usize| m.vdp.row(r).trim_end().to_string();
    m.run_frames(120).unwrap();
    assert_eq!((m.vdp.mode, m.vdp.cols, m.vdp.rows), (4, 80, 30));
    assert!(row(&m, 0).ends_with("Esc Quit    8x8"), "{}", m.vdp.text());
    assert!(row(&m, 1).starts_with("HALF-WIDTH"), "{}", m.vdp.text());
    // the 4x8 letters, the normal ones and back
    keys(&mut m, &[F2]);
    m.run_frames(30).unwrap();
    assert_eq!((m.vdp.mode, m.vdp.cols), (9, 80));
    assert!(row(&m, 0).ends_with("Esc Quit    4x8"), "{}", m.vdp.text());
    keys(&mut m, &[F2]);
    m.run_frames(30).unwrap();
    assert_eq!((m.vdp.mode, m.vdp.cols), (9, 40));
    assert!(row(&m, 1).starts_with("HALF-WIDTH"), "{}", m.vdp.text());
    keys(&mut m, &[F2]);
    m.run_frames(30).unwrap();
    assert_eq!((m.vdp.mode, m.vdp.cols), (4, 80));
    // a word that does not fit goes to the next line whole
    keys(&mut m, &[ctrl(b'n')]);
    let a = "a".repeat(76);
    typed(&mut m, &format!("{a} word"));
    assert_eq!((row(&m, 1), row(&m, 2)), (a.clone(), "word".into()));
    // backspace, Enter, delete (joins), cut and paste
    keys(&mut m, &[BS, BS, ENTER]);
    typed(&mut m, "two");
    keys(&mut m, &[ctrl(b'x'), ctrl(b'v'), ctrl(b'v')]);
    assert_eq!((row(&m, 2), row(&m, 3), row(&m, 4)), ("two".into(), "two".into(), "wo".into()), "{}", m.vdp.text());
    keys(&mut m, &[DEL, UP, UP, (0, 0, 135), DEL, ctrl(b's')]);
    typed(&mut m, "t.txt");
    keys(&mut m, &[ENTER]);
    m.run_frames(60).unwrap();
    let want = format!("{a} \ntwotwo\no");
    assert_eq!(String::from_utf8_lossy(&m.mos.files["t.txt"]), want, "{}", m.vdp.text());
    // a CR LF file: scrolled to its end, saved as it was
    keys(&mut m, &[ctrl(b'o')]);
    typed(&mut m, "long.txt");
    keys(&mut m, &[ENTER]);
    m.run_frames(60).unwrap();
    assert_eq!(row(&m, 28), "row 28");
    keys(&mut m, &[PGDN, PGDN, PGDN]);
    assert_eq!((row(&m, 1), row(&m, 28)), ("row 34".into(), "end".into()), "{}", m.vdp.text());
    keys(&mut m, &[UP; 29]);
    assert_eq!((row(&m, 1), row(&m, 2), row(&m, 28)), ("row 32".into(), "row 33".into(), "row 59".into()));
    keys(&mut m, &[ctrl(b's'), ENTER]);
    m.run_frames(60).unwrap();
    assert_eq!(m.mos.files["long.txt"], long.as_bytes());
    // lines that are too long are cut: the file's name is not kept
    keys(&mut m, &[ctrl(b'o')]);
    typed(&mut m, "wide.txt");
    keys(&mut m, &[ENTER]);
    assert_eq!((row(&m, 1), row(&m, 2)), ("x".repeat(79), "x".repeat(21)));
    assert!(row(&m, 29).contains("cut in two"));
    // unsaved changes: asked first
    typed(&mut m, "y");
    keys(&mut m, &[ESC, (b'n', 0, 0)]);
    assert!(!m.exited);
    keys(&mut m, &[ESC]);
    m.key(b'y', 0, 0);
    m.run(m.cycles + 100_000_000).unwrap();
    assert_eq!((m.vdp.mode, m.vdp.cols), (0, 80));
    assert!(m.vdp.fonts.is_empty() && !m.vdp.buffers.contains_key(&1000));
}

#[test]
fn unchanged_sprites_and_colours_not_sent_again() {
    // the VDP takes only so many commands a frame: a sprite's selection,
    // position and visibility, and the graphics colour, go only when changed
    let png = write_test_png("resend.png");
    let src = format!(
        r#"
asset s = "{}"
layer2_mode(L2_320)
sprite_load(0, s)
sprites_visible(true, false)
for i = 1, 10 do
    sprite[3].position(100, 50)
    sprite[3].show(0)
    vsync()
end
sprite[3].position(101, 50)
sprite[3].hide()
sprite[3].hide()
for i = 1, 5 do plot(i, 1, 0xE0) end
plot(9, 1, 0x1C)
plot(9, 2, 0xE0)
"#,
        png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    );
    let (_, m) = run_with("r_resend", &src, |_| {}).unwrap();
    let st = &m.vdp.stream;
    let count = |pat: &[u8]| st.windows(pat.len()).filter(|w| *w == pat).count();
    assert_eq!(count(&[23, 27, 4, 3]), 2, "select: once defining, once updating");
    assert_eq!(count(&[23, 27, 13, 100, 0, 50, 0]), 1, "the same position once");
    assert_eq!(count(&[23, 27, 13, 101, 0, 50, 0]), 1);
    assert_eq!(count(&[23, 27, 11]), 1, "shown once");
    // hidden: sprites 0..3 when defined, sprite 3 when its first frame is
    // set (position() before show()), then once by the two hide()s
    assert_eq!(count(&[23, 27, 12]), 4 + 1 + 1);
    assert_eq!(count(&[18, 0, 0x30]), 2, "red: once, again after green");
    assert_eq!(count(&[18, 0, 0x0C]), 1);
    assert_eq!(m.vdp.shown_pixel(5, 1), 0x30);
}

#[test]
fn sprite_frames_kept_on_the_vdp() {
    // a sprite that changes its pattern again and again gets each bitmap
    // as a frame once; after that only VDU 23,27,10,k (no clear, no add:
    // on the VDP those slow down more and more)
    let png = write_test_png("frames.png");
    let src = format!(
        r#"
asset s = "{}"
sprite_load(0, s)
sprites_visible(true, false)
for i = 1, 60 do
    sprite[0].show(byte(i % 2))
    vsync()
end
"#,
        png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    );
    let (_, m) = run_with("r_frames", &src, |_| {}).unwrap();
    let st = &m.vdp.stream;
    let count = |pat: &[u8]| st.windows(pat.len()).filter(|w| *w == pat).count();
    assert!(count(&[23, 27, 5]) <= 2, "clears: {}", count(&[23, 27, 5]));
    assert!(count(&[23, 27, 0x26]) <= 3, "adds: {}", count(&[23, 27, 0x26]));
    // frame 0 is the blank bitmap of the definition
    assert!(count(&[23, 27, 10, 1]) >= 25 && count(&[23, 27, 10, 2]) >= 25);
}

#[test]
fn sprite_pictures() {
    // sprite_picture(p, img): pattern p is the whole picture (32x16 here),
    // one VDP bitmap uploaded once as RGBA2222 (format 1), the sprite's frame
    let png = write_test_png("pic.png");
    let src = format!(
        r#"
asset s = "{0}"
asset big = image("{0}")
layer2_mode(L2_320)
sprite_load(0, s)
sprite_picture(5, big)
sprites_visible(true, false)
sprite[1].position(100, 50)
for i = 1, 6 do
    sprite[1].show(byte(5 - (i % 2) * 5))
    vsync()
    layer2_flip()
end
"#,
        png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    );
    let (_, m) = run_with("r_pic", &src, |_| {}).unwrap();
    let st = &m.vdp.stream;
    let count = |pat: &[u8]| st.windows(pat.len()).filter(|w| *w == pat).count();
    // the picture's buffer ($5000): cleared and written once, a 32x16 bitmap
    assert_eq!(count(&[23, 0, 0xA0, 0x00, 0x50, 2]), 1);
    assert_eq!(count(&[23, 27, 0x21, 32, 0, 16, 0, 1]), 1);
    // added to the sprite as a frame (VDU 23,27,&26,buf;) once
    assert_eq!(count(&[23, 27, 0x26, 0x00, 0x50]), 1);
}

#[test]
fn hardware_sprites() {
    // by default the sprites are the VDP's hardware sprites: test flag 2 on,
    // VDU 23,27,19 for each sprite as it is defined, no gate around the swap;
    // sprites_hardware(false) turns the defined ones back (VDU 23,27,20)
    let png = write_test_png("hw.png");
    let src = format!(
        r#"
asset s = "{}"
layer2_mode(L2_320)
sprite_load(0, s)
sprites_visible(true, false)
sprite[0].position(100, 50)
sprite[0].show(0)
sprite[1].position(120, 50)
sprite[1].show(0)
for i = 1, 3 do
    layer2_clear(0)
    vsync()
    layer2_flip()
end
sprites_hardware(false)
vsync()
"#,
        png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    );
    let (_, m) = run_with("r_hw", &src, |_| {}).unwrap();
    let st = &m.vdp.stream;
    let count = |pat: &[u8]| st.windows(pat.len()).filter(|w| *w == pat).count();
    assert_eq!(count(&[23, 0, 0xF8, 2, 0, 1, 0]), 1, "the test flag once");
    let flag = st.windows(7).position(|w| w == [23, 0, 0xF8, 2, 0, 1, 0]).unwrap();
    let first_hw = st.windows(3).position(|w| w == [23, 27, 19]).unwrap();
    assert!(flag < first_hw, "the flag before the first hardware sprite");
    assert_eq!(count(&[23, 27, 19]), 2, "sprites 0 and 1");
    assert_eq!(count(&[23, 27, 20]), 2, "back to software");
    let swaps: Vec<usize> = st.windows(3).enumerate().filter(|(_, w)| *w == [23, 0, 0xC3]).map(|(i, _)| i).collect();
    assert!(swaps.len() >= 3);
    let between = &st[swaps[0]..swaps[2]];
    assert!(between.windows(3).all(|w| w != [23, 27, 7]), "no gate with hardware sprites");
}

#[test]
fn double_buffered_sprites_active_only_for_the_swap() {
    // the VDP redraws every active software sprite after each drawing
    // command: in a double-buffered mode they are switched on just for the swap
    let png = write_test_png("gate.png");
    let src = format!(
        r#"
asset s = "{}"
layer2_mode(L2_320)
sprite_load(0, s)
sprites_hardware(false)
sprites_visible(true, false)
sprite[0].position(100, 50)
sprite[0].show(0)
sprite[1].position(120, 50)
sprite[1].show(0)
for i = 1, 3 do
    layer2_clear(0)
    plot(i, 1, 0xE0)
    vsync()
    layer2_flip()
end
"#,
        png.display().to_string().replace(std::path::MAIN_SEPARATOR, "/")
    );
    let (_, m) = run_with("r_gate", &src, |_| {}).unwrap();
    let st = &m.vdp.stream;
    let count = |pat: &[u8]| st.windows(pat.len()).filter(|w| *w == pat).count();
    assert!(count(&[23, 27, 7, 2, 23, 0, 0xC3, 23, 27, 7, 1]) >= 3, "on for each swap, then only sprite 0");
    // between two swaps only sprite 0 is active while drawing
    let swaps: Vec<usize> = st.windows(3).enumerate().filter(|(_, w)| *w == [23, 0, 0xC3]).map(|(i, _)| i).collect();
    // after the setup the sprite list is never removed (VDU 23,27,7,0 races the VDP's scanline interrupt)
    assert!(st[swaps[0]..].windows(4).all(|w| w != [23, 27, 7, 0]), "the sprite list is never removed");
    let between = &st[swaps[0] + 7..swaps[1] - 4];
    assert!(between.windows(3).all(|w| w != [23, 27, 7]), "no activation between swaps");
}


#[test]
fn opaque_pictures_in_native_format() {
    // a picture without a transparent pixel goes to the VDP in its native
    // format (3): copied straight, no alpha test; one with a transparent
    // pixel stays RGBA2222 (1)
    let dir = std::env::temp_dir();
    let solid: Vec<u8> = (0..8 * 4).flat_map(|i| [i as u8 * 8, 100, 200, 255]).collect();
    let mut holed = solid.clone();
    holed[3] = 0;
    let ps = dir.join("lz80n_solid.png");
    let ph = dir.join("lz80n_holed.png");
    std::fs::write(&ps, crate::assets::encode_png(8, 4, &solid)).unwrap();
    std::fs::write(&ph, crate::assets::encode_png(8, 4, &holed)).unwrap();
    let path = |p: &std::path::Path| p.display().to_string().replace(std::path::MAIN_SEPARATOR, "/");
    let src = format!(
        r#"
asset a = image("{}")
asset b = image("{}")
layer2_mode(L2_320)
draw_image(a, 10, 10)
draw_image(b, 30, 10)
vsync()
"#,
        path(&ps),
        path(&ph)
    );
    let (_, m) = run_with("r_native", &src, |_| {}).unwrap();
    let st = &m.vdp.stream;
    let fmts: Vec<u8> = st.windows(8).filter(|w| w[0] == 23 && w[1] == 27 && w[2] == 0x21 && w[3] == 8 && w[5] == 4).map(|w| w[7]).collect();
    assert_eq!(fmts, vec![3, 1], "solid: native, with a hole: RGBA2222");
    // the emulator draws both (a native byte is an opaque RGBA2222 byte)
    assert_ne!(m.vdp.pixel(10, 10), m.vdp.pixel(9, 10));
}

/// tools/recv.lz80n takes the files the VDP hands over (VDU 23,28,1: each
/// byte a keyboard packet) and writes them to the SD card; it answers 'S'
/// and a code, the CRC32 checked.
#[test]
fn recv_writes_the_files_the_vdp_hands_over() {
    use crate::agon_emu::SYSVARS;
    let src = std::fs::read_to_string(examples().join("../tools/recv.lz80n")).unwrap();
    let (bin, syms) = build_opts("recv", &src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    // one packet: sysvar_keyascii, then sysvar_vkeycount + 1
    fn send(m: &mut Agon, b: u8) {
        m.poke(SYSVARS + 0x05, b);
        let c = m.peek(SYSVARS + 0x19);
        m.poke(SYSVARS + 0x19, c.wrapping_add(1));
        for _ in 0..300 {
            m.step().unwrap();
        }
    }
    fn send32(m: &mut Agon, v: u32) {
        for k in 0..4 {
            send(m, (v >> (8 * k)) as u8);
        }
    }
    // the VDP's answer: 'S' and a code, after what came before
    fn answer(m: &mut Agon, from: &mut usize) -> u8 {
        for _ in 0..2_000_000 {
            let st = &m.vdp.stream;
            if let Some(i) = st[*from..].iter().position(|&b| b == b'S') {
                if st.len() > *from + i + 1 {
                    let a = st[*from + i + 1];
                    *from += i + 2;
                    return a;
                }
            }
            m.step().unwrap();
        }
        panic!("no answer");
    }
    fn crc32(d: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 };
            }
        }
        !c
    }
    m.run_frames(5).unwrap();
    assert!(m.vdp.stream.windows(3).any(|w| w == [23, 28, 1]));
    let mut from = m.vdp.stream.len();
    send(&mut m, b'C');
    let data: Vec<u8> = (0..2500u32).map(|i| (i * 7 + i / 300) as u8).collect();
    send(&mut m, 1);
    send32(&mut m, 8);
    for &b in b"TEST.BIN" {
        send(&mut m, b);
    }
    send32(&mut m, data.len() as u32);
    assert_eq!(answer(&mut m, &mut from), b'1');
    for part in data.chunks(1024) {
        send(&mut m, 2);
        send32(&mut m, part.len() as u32);
        for &b in part {
            send(&mut m, b);
        }
        assert_eq!(answer(&mut m, &mut from), b'2');
    }
    send(&mut m, 3);
    send32(&mut m, crc32(&data));
    assert_eq!(answer(&mut m, &mut from), b'V');
    send(&mut m, 4);
    assert_eq!(answer(&mut m, &mut from), b'4');
    send(&mut m, 0);
    m.run(m.cycles + 50_000_000).unwrap();
    assert_eq!(m.mos.files.get("TEST.BIN").map(|d| d.as_slice()), Some(data.as_slice()));
    assert!(m.vdp.text().contains("1 file(s), 2500 bytes"), "{}", m.vdp.text());
}

/// vdu_batch(true): the same picture, the VDU output sent as VDP buffers
/// (VDU 23,0,&A0,&7E00;...) and run there.
#[test]
fn batched_vdu_output() {
    let body = "layer2_mode(L2_320)\n\
        asset pic = image(\"PIC\")\nfor i = 0, 3 do draw_image(pic, word(i) * 60, byte(i) * 30) end\n\
        word w = 0\nfor i = 0, 200 do\n    w = 300 - word(i)\n    fill_rect(word(i), byte(i), 7, 5, byte(i))\n    plot(w, byte(i), 0xE0)\nend\n\
        at(2, 3)\nwrite(\"batched\")\nvsync()\n\
        for i = 0, 50 do line(0, byte(i), 319, byte(239 - i), 0x1C) end\n\
        for i = 0, 1500 do\n    plot(i % 320, byte(60 + i / 9), byte(i))\n    if i % 100 == 0 then at(1, 1) write(i) end\nend\n\
        vsync()\n";
    let mut shots = vec![];
    for batch in [false, true] {
        let src = format!("{}{}", if batch { "vdu_batch(true)\n" } else { "" }, body.replace("PIC", &test_picture()));
        let (bin, syms) = build_opts("batched", &src, false).unwrap();
        let mut m = machine(&bin, &syms, &[]);
        m.run_frames(60).unwrap();
        let st = &m.vdp.stream;
        let calls = st.windows(6).filter(|w| *w == [23, 0, 0xA0, 0x00, 0x7E, 1]).count();
        if batch {
            assert!(calls >= 2, "{calls} buffer calls");
        } else {
            assert_eq!(calls, 0);
        }
        let px: Vec<u8> = (0..240).flat_map(|y| (0..320).map(move |x| (x, y))).map(|(x, y)| m.vdp.pixel(x, y)).collect();
        shots.push((px, m.vdp.text()));
    }
    assert!(shots[0].1.contains("batched"));
    assert_eq!(shots[0].1, shots[1].1);
    assert!(shots[0].0 == shots[1].0, "the pictures differ");
}

/// band_scroll(y, h, dx): only the band moves (VDU 23,7 in a viewport set by
/// two moves and VDU 23,0,&9D, never VDU 24); the next drawing makes the
/// viewport the whole screen again (not before: fewer VDP commands);
/// draw_image_part clips the same way.
#[test]
fn band_scroll_moves_one_band() {
    let src = "layer2_mode(L2_320)\n\
        for i = 0, 31 do fill_rect(word(i) * 10, 50, 10, 30, byte(i) + 1) end\n\
        band_scroll(50, 10, -7)\nband_scroll(60, 10, 5)\n\
        fill_rect(300, 200, 30, 30, 0x1F)\n\
        asset pic = image(\"PIC\")\ndraw_image_part(pic, 100, 150, 1, 0, 2, 2)\n";
    let (bin, syms) = build_opts("band", &src.replace("PIC", &test_picture()), false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    m.run_frames(5).unwrap();
    let p = |x: i32, y: i32| m.vdp.pixel(x, y);
    for x in [0, 13, 100, 305, 312] {
        // rows 50..59: 7 to the left (the strip on the right: background)
        let want = if x + 7 < 320 { p(x + 7, 75) } else { p(0, 0) };
        assert_eq!(p(x, 52), want, "row 52, x {x}");
        // rows 60..69: 5 to the right (rows 70..79 did not move)
        if x >= 5 {
            assert_eq!(p(x, 65), p(x - 5, 75), "row 65, x {x}");
        }
    }
    assert_ne!(p(0, 75), p(10, 75));
    assert_eq!(p(2, 65), p(0, 0), "the strip on the left");
    // the whole screen again: the last fill reaches the right edge
    assert_ne!(p(319, 229), p(0, 0));
    // the part: 2 x 2 pixels at 100, 150, nothing around it
    // (picture column 1 is black on the screen: red 1 loses its low bit)
    assert_ne!(p(101, 150), p(0, 0));
    assert_eq!(p(99, 150), p(0, 0));
    assert_eq!(p(102, 150), p(0, 0));
    assert_eq!(p(100, 152), p(0, 0));
    // the part's viewport stays until a drawing needs the whole screen
    assert_eq!(m.vdp.gvp, (100, 150, 101, 151));
}

/// After band_scroll / draw_image_part the viewport is narrow; a clear, a
/// layer2_scroll and a fill made afterwards work on the whole screen.
#[test]
fn whole_screen_after_a_band() {
    let src = "layer2_mode(L2_320)\n\
        band_scroll(50, 10, 3)\nlayer2_clear(rgb(7, 0, 0))\n\
        band_scroll(50, 10, 3)\nfill_rect(0, 0, 8, 240, rgb(0, 7, 0))\nlayer2_scroll(8, 0)\n\
        band_scroll(50, 10, 3)\nplot(319, 239, rgb(0, 0, 3))\n";
    let (bin, syms) = build_opts("band2", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    m.run_frames(5).unwrap();
    let p = |x: i32, y: i32| m.vdp.pixel(x, y);
    let (red, green) = (p(100, 0), p(10, 239));
    assert_ne!(red, green);
    assert_eq!(p(100, 239), red, "cleared everywhere");
    assert_eq!(p(10, 0), green, "scrolled everywhere");
    assert_eq!(p(2, 0), p(2, 239));
    assert_ne!(p(319, 239), red, "plotted at the corner");
}

/// christmas scrolls its bands (band_scroll + the strip that comes in): after
/// any number of frames every band is its picture, shifted as a whole.
#[test]
fn christmas_bands_stay_whole() {
    let src = std::fs::read_to_string(examples().join("christmas.lz80n")).unwrap();
    let (bin, syms) = build_opts("christmas", &src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    let bands = [("clouds", 22), ("mount", 48), ("hills", 99), ("trees", 144), ("ground", 195)];
    let pics: Vec<_> = bands
        .iter()
        .map(|(n, _)| crate::assets::load_image(&examples().join(format!("assets/winter_{n}.png"))).unwrap())
        .collect();
    // (a picture's pixels are RRRGGGBB; the screen's, RRGGBB)
    let px = |b: u8| (b >> 6) << 4 | (b >> 3 & 3) << 2 | b & 3;
    for (step, frames) in [30, 37, 160, 0, 25, 90].into_iter().enumerate() {
        if step == 3 {
            // O 20 times: from 8 to -12 pixels a frame (backwards)
            for _ in 0..20 {
                m.press(54);
                m.run_frames(1).unwrap();
                for i in 0..16 {
                    m.poke(crate::agon_emu::KBMAP + i, 0);
                }
                m.run_frames(1).unwrap();
            }
        }
        m.run_frames(frames).unwrap();
        for ((name, y0), pic) in bands.iter().zip(&pics) {
            let w = pic.width as usize;
            let fits = |o: usize| {
                (0..pic.height as usize).all(|r| {
                    (0..320).all(|x| m.vdp.pixel(x as i32, *y0 + r as i32) == px(pic.pixels[r * w + (o + x) % w]))
                })
            };
            assert!((0..w).any(fits), "{name} after {frames} more frames");
        }
    }
}


/// vdp_sync(false): vsync() asks the VDP nothing (VDU 23,0,&82), it only
/// waits for the frame; the default asks first, so the VDP catches up.
#[test]
fn vdp_sync_off_skips_the_catch_up() {
    for (on, want) in [("true", true), ("false", false)] {
        let src = format!("layer2_mode(L2_320)\nvdp_sync({on})\nfor i = 1, 5 do\n    plot(word(i), 1, 0xFF)\n    vsync()\nend\n");
        let (bin, syms) = build_opts("vdpsync", &src, false).unwrap();
        let mut m = machine(&bin, &syms, &[]);
        m.run_frames(20).unwrap();
        let asks = m.vdp.stream.windows(3).filter(|w| *w == [23, 0, 0x82]).count();
        assert_eq!(asks >= 5, want, "vdp_sync({on}): {asks} questions");
        assert_ne!(m.vdp.pixel(5, 1), 0);
    }
}

/// vdu_batch + vdp_sync(false): one screen runs each frame's batch at the
/// VDP's VSYNC (a buffer callback); with layer2_flip no callback (the swap
/// waits for the VSYNC itself; a callback could run a swap written but not
/// yet called, and the next call would swap again), and every frame's batch
/// is run with its swap.
#[test]
fn batched_flips_use_no_vsync_callback() {
    for (flip, want) in [("", true), ("layer2_flip()\n    ", false)] {
        let src = format!(
            "layer2_mode(L2_320)\nvdu_batch(true)\nvdp_sync(false)\nfor i = 1, 6 do\n    plot(word(i), 1, 0xFF)\n    {flip}vsync()\nend\n"
        );
        let (bin, syms) = build_opts("batchflip", &src, false).unwrap();
        let mut m = machine(&bin, &syms, &[]);
        m.run_frames(20).unwrap();
        let st = &m.vdp.stream;
        let cb = st.windows(8).filter(|w| *w == [23, 0, 0xA0, 0x01, 0x7E, 0x50, 0, 0]).count();
        assert_eq!(cb > 0, want, "{flip:?}: {cb} callbacks");
        if !want {
            let swaps = st.windows(3).filter(|w| *w == [23, 0, 0xC3]).count();
            let calls = st.windows(6).filter(|w| *w == [23, 0, 0xA0, 0x00, 0x7E, 1]).count();
            assert_eq!(swaps, 12, "each swap written once and run once");
            assert!(calls >= 6, "{calls} calls");
        }
    }
}

/// Double-buffered L2_256: text in the border rows (outside the picture,
/// where no drawing reaches) goes into each buffer once after a change;
/// text over the picture is drawn again at every flip.
#[test]
fn border_text_drawn_twice_only() {
    let src = "layer2_mode(L2_256)\nat(0, 1)\nwrite(\"QZX\")\nat(10, 1)\nwrite(\"JKW\")\n\
        for i = 1, 10 do\n    layer2_clear(0)\n    layer2_flip()\n    vsync()\nend\n";
    let (bin, syms) = build_opts("bordertext", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    m.run_frames(30).unwrap();
    let st = &m.vdp.stream;
    let n = |w: &[u8]| st.windows(3).filter(|x| *x == w).count();
    assert_eq!(n(b"QZX"), 3, "border: written, then into both buffers");
    assert!(n(b"JKW") >= 11, "over the picture: every flip");
    assert!(m.vdp.text().contains("QZX"));
}

/// tools/sendhex: the name typed (key presses), the file written as hex
/// lines with its size and CRC32.
#[test]
fn sendhex_writes_a_file_as_hex() {
    use crate::agon_emu::SYSVARS;
    let src = std::fs::read_to_string(examples().join("../tools/sendhex.lz80n")).unwrap();
    let (bin, syms) = build_opts("sendhex", &src, false).unwrap();
    let data: Vec<u8> = (0..77u32).map(|i| (i * 13 + 5) as u8).collect();
    let mut m = machine(&bin, &syms, &[("DATA.BIN", &data)]);
    m.run_frames(2).unwrap();
    for &b in b"DATA.BIN\r" {
        m.poke(SYSVARS + 0x05, b);
        let c = m.peek(SYSVARS + 0x19);
        m.poke(SYSVARS + 0x19, c.wrapping_add(1));
        for _ in 0..3000 {
            m.step().unwrap();
        }
    }
    m.run(2_000_000_000).unwrap();
    let mut c = !0u32;
    for &b in &data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    let rows: Vec<String> = hex.as_bytes().chunks(64).map(|r| String::from_utf8(r.to_vec()).unwrap()).collect();
    // (the first line is for the user)
    let want = format!("sendhex: DATA.BIN (77)\n#SENDHEX 77\n{}\n#END {:08X}\n", rows.join("\n"), !c);
    assert_eq!(m.printed, want);
}

/// Tracker music: every step of the module reaches the virtual AY (chip 1
/// here), five in six frames; music_once ends silent, music_stop silences.
#[test]
fn run_music_pt3() {
    let src = r#"
asset tune = "../examples/assets/tune.pt3"
music_play(tune, 1)
while not key(KEY_S) do vsync() end
music_stop()
print(music_playing())
music_once(tune)
print(music_playing())
while music_playing() do vsync() end
print("end")
"#;
    let song = crate::pt3::load(&examples().join("assets/tune.pt3")).unwrap();
    let state = |r: &[u8]| -> Vec<u8> { r[..11].iter().enumerate().map(|(i, &v)| if (8..11).contains(&i) && v & 16 != 0 { 13 } else { v }).collect() };
    let mut want: Vec<Vec<u8>> = song.frames.iter().map(|f| state(&f.regs)).collect();
    want.dedup();
    let (bin, syms) = build_opts("r_music", src, false).unwrap();
    let mut m = machine(&bin, &syms, &[]);
    let mut seen: Vec<Vec<u8>> = vec![];
    for _ in 0..360 {
        m.run_frames(1).unwrap();
        let s = state(&ay_regs(&m, &syms)[1]);
        if seen.last() != Some(&s) {
            seen.push(s);
        }
    }
    assert!(seen.len() > 20, "{seen:?}");
    let first = seen.iter().position(|s| *s == want[0]).expect("the first step");
    assert!(first <= 2, "{seen:?}");
    let seen = &seen[first..];
    assert_eq!(seen[..], want[..seen.len()], "the steps in order");
    assert!(ay_regs(&m, &syms)[0][8..11].iter().all(|&v| v == 0), "chip 0 untouched");
    m.press(81);
    m.run(2_000_000_000).unwrap();
    assert_eq!(m.printed, "false\ntrue\nend\n");
    assert!(ay_regs(&m, &syms)[0][8..11].iter().all(|&v| v == 0), "silent after music_once");
    assert_eq!(ay_regs(&m, &syms)[0][7], 0x3F);
}

/// The VDU commands a picture costs (the VDP runs about 110 a frame at 60
/// FPS): a report, `cargo test --release vdu_commands_per_frame -- --ignored --nocapture`.
#[test]
#[ignore = "a report"]
fn vdu_commands_per_frame() {
    for (name, keys) in [("christmas", Vec::<u8>::new())] {
        let src = std::fs::read_to_string(examples().join(format!("{name}.lz80n"))).unwrap();
        let (bin, syms) = build_opts(name, &src, false).unwrap();
        let mut m = machine(&bin, &syms, &[]);
        m.run_frames(60).unwrap();
        for k in keys {
            m.press(k);
            m.run_frames(2).unwrap();
            for i in 0..16 {
                m.poke(crate::agon_emu::KBMAP + i, 0);
            }
            m.run_frames(60).unwrap();
        }
        m.run_frames(60).unwrap();
        let (r0, s0) = (m.vdp.runs, m.vdp.swaps);
        let k0 = m.vdp.run_kinds.clone();
        m.run_frames(120).unwrap();
        let (r, s) = (m.vdp.runs - r0, m.vdp.swaps - s0);
        eprintln!("{name}: {} commands a picture ({} pictures in 120 frames)", r / s.max(1), s);
        let mut by: Vec<_> = m.vdp.run_kinds.iter().map(|(k, v)| (v - k0.get(k).copied().unwrap_or(0), *k)).filter(|x| x.0 > 0).collect();
        by.sort_by(|a, b| b.cmp(a));
        for (n, k) in by.iter().take(12) {
            eprintln!("    {k:?}: {:.1}", *n as f64 / s.max(1) as f64);
        }
    }
}

