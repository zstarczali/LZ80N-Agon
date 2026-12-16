//! Building programs: the MOS executable's layout, the modules and the
//! symbols they bring, and clear errors for what the Agon does not have
//! (running programs: tests_lang, tests_ez80 on the built-in emulator).

use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn agon(src: &str) -> Result<String, String> {
    crate::compile_for(src, None, true, &dir())
        .map_err(|e| e.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n"))
}

/// Compile and assemble: the MOS executable and its symbols.
fn build(src: &str) -> (Vec<u8>, std::collections::HashMap<String, i64>) {
    let asm = agon(src).unwrap_or_else(|e| panic!("{e}"));
    let out = crate::asm::assemble(&asm, &dir())
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")));
    (out.bin.expect("DEVICE AGON image"), out.symbols)
}

const CORE: &str = r#"
function fact(byte n) -> word
    if n <= 1 then return 1 end
    return n * fact(n - 1)
end
function rev(string s) -> string
    if len(s) <= 1 then return s end
    return rev(sub(s, 1, len(s) - 1)) .. sub(s, 0, 1)
end
string s = "Hello"
s = s .. ", world"
print(s, len(s), upper(s), rev(s), find(s, "world"))
sword a = -1234
print(a / 7, a % 7, abs(a), fact(8))
fixed f = 3.25
print(f * 2.5, sqrt(144), sin(64))
long big = 100000
print(big * 3, big / 7)
at(2, 3)
ink(RED)
print(frames(), random(10), key(KEY_SPACE), any_key())
pause(1)
vsync()
cls()
"#;

#[test]
fn mos_executable() {
    let (bin, syms) = build(CORE);
    assert_eq!(bin[0], 0xC3, "jp __init");
    assert_eq!(&bin[0x40..0x45], b"MOS\0\x01", "MOS header, ADL");
    assert_eq!(syms["__start"], 0x040000);
    // data and stack in the 64K data segment, the code after them
    assert!(syms["__stack_top"] <= 0x050000);
    assert_eq!(syms["__main"], syms["__stack_top"]);
    assert!(syms["rt_print_u16"] < syms["__stack_top"], "the runtime is in the data segment");
}

/// More than 64K of code: it runs on past the data segment.
#[test]
fn code_beyond_64k() {
    let mut src = String::new();
    for i in 0..400 {
        src.push_str(&format!(
            "function f{i}(word x) -> word\n    word a = x * {}\n    string s = \"f{i}\"\n    if len(s) > 10 then print(s) end\n    for k = 1, 3 do a = a + k * {} end\n    return a % 13\nend\n",
            i % 7 + 1,
            i % 5
        ));
    }
    src.push_str("word t = 0\n");
    for i in 0..400 {
        src.push_str(&format!("t = t + f{i}({})\n", i % 50));
    }
    src.push_str("print(t)\n");
    let (bin, syms) = build(&src);
    assert!(syms["__program_end"] > 0x050000, "{:X}", syms["__program_end"]);
    assert!(syms["f_f399"] > 0x050000);
    assert_eq!(bin.len() as i64, syms["__program_end"] - 0x040000);
}

#[test]
fn file_module() {
    let (_, syms) = build(
        r#"
byte buf[16]
byte h = file_open("t.txt", FILE_WRITE)
file_write(h, addr(buf), 16)
file_close(h)
h = file_open("t.txt", FILE_READ)
print(file_size(h), file_pos(h), file_read(h, addr(buf), 16), file_getc(h))
file_seek(h, 3)
file_close(h)
byte d = file_opendir(".")
while file_readdir(d, addr(buf)) do end
file_close(d)
print(file_exists("t.txt"), file_delete("t.txt"), file_exec("cd /"))
"#,
    );
    assert!(syms.contains_key("f_file_mos"));
}

#[test]
fn next_hardware_errors() {
    for (src, msg) in [
        ("nextreg[7] = 3", "are not available on the Agon"),
        ("byte x = port[254]", "are not available on the Agon"),
        ("copper_start()", "the copper module is not available on the Agon"),
        ("interrupt raster(96)\n    print(1)\nend", "raster interrupts are not available on the Agon"),
        ("music_play(3)", "expected the name of a music asset"),
        ("asm\n    nextreg $07,3\nend", ""),
    ] {
        match agon(src) {
            Err(e) => assert!(e.contains(msg), "{src}: {e}"),
            Ok(asm) => {
                // instructions the eZ80 lacks in inline asm: the assembler reports them
                let e = crate::asm::assemble(&asm, &dir()).err().unwrap_or_else(|| panic!("{src}: no error"));
                assert!(e[0].msg.contains("not an eZ80 instruction"), "{src}: {}", e[0]);
            }
        }
    }
}

/// Drawing through the VDP: every function of the module.
#[test]
fn layer2_module() {
    let (_, syms) = build(
        r#"
layer2_mode(L2_320)
layer2_clear(rgb(0, 0, 1))
print(layer2_width(), layer2_height(), point(1, 2))
plot(1, 2, 3)
hline(1, 2, 30, 4)
vline(1, 2, 30, 5)
line(1, 2, 300, 200, 6)
rect(1, 2, 30, 40, 7)
fill_rect(1, 2, 30, 40, 8)
circle(-10, 20, 30, 9)
fill_circle(100, 100, 30, 10)
ellipse(100, 100, 40, 20, 11)
fill_ellipse(100, 100, 40, 20, 12)
triangle(1, 2, 30, 40, 50, 6, 13)
fill_triangle(1, 2, 30, 40, 50, 6, 14)
layer2_visible(true)
layer2_flip()
"#,
    );
    assert!(syms.contains_key("rt_plot_xy"));
    assert_eq!(syms["RT_L2_DBL"], 1, "layer2_flip: a double-buffered mode");
}

/// Sprites through the VDP: the sheet is converted to RGBA2222.
#[test]
fn sprites_module() {
    let (_, syms) = build(
        r#"
asset sheet = "../examples/assets/sprites.png"
sprite_load(0, sheet)
sprites_visible(true, false)
sprite[3].mirror_x = true
sprite[3].scale = 2
sprite[3].position(100, 100)
sprite[3].show(1)
print(sprite_collision(), sprite[3].overlaps(sprite[0]))
sprite[3].hide()
"#,
    );
    assert!(syms.contains_key("rt_spr_update"));
    assert!(syms.contains_key("rt_l2_setmode"), "sprites need the graphics mode");
}

/// Sound: the AY registers go to VDP audio channels; the driver runs from vsync.
#[test]
fn sound_module() {
    let (_, syms) = build(
        r#"
play_loop(0, "o4 l10 c d e f g")
beep(3, 57, 20)
tone(4, 200)
noise(7, 10)
volume(7, 15)
ay_write(0, 8, 12)
byte buf[10]
dma_fill(addr(buf[0]), 10, 7)
dma_copy(addr(buf[0]), addr(buf[5]), 5)
while playing(0) do vsync() end
sound_off(4)
"#,
    );
    assert!(syms.contains_key("rt_snd_run"), "vsync runs the sound driver");
    assert!(syms.contains_key("rt_ay_voice"));
}

/// Pictures: RGBA2222 data above the data segment, VDP bitmaps on first use.
#[test]
fn pictures() {
    let (bin, syms) = build(
        r#"
asset land = image("../examples/assets/landscape.png")
cpu_speed(3)
border(1)
draw_image(land, -10, 20)
draw_image_part(land, 5, 6, 16, 16, 32, 24)
print(image_width(land), image_height(land))
"#,
    );
    let px = syms["a_land_px"];
    assert!(px > syms["__stack_top"], "the pixels are after the data segment: {px:#x}");
    // the picture is in the program, compressed (the VDP unpacks it)
    assert!(bin.len() > 4096, "the picture is in the program");
    assert!(bin.len() < 256 * 192, "the picture is compressed");
    assert!(syms.contains_key("rt_draw_part"));
}

/// `far` arrays: 24-bit memory after the program (cleared at the start) or,
/// with data, in it.
#[test]
fn far_arrays() {
    let (_, syms) = build(
        r#"
far byte big[60000]
far word w[30000]
far byte init[] = {1, 2, 3}
far noinit byte scratch[1000]
big[59999] = init[2]
w[29999] = word(big[59999]) * 3
print(w[29999], scratch[5])
"#,
    );
    let end = syms["__program_end"];
    assert_eq!(syms["far_big"], end);
    assert_eq!(syms["far_w"], end + 60000);
    assert_eq!(syms["far_scratch"], end + 120000);
    assert!(syms["far_init"] < end, "with data: in the program");
}

/// Inline asm is Z80 code: the assembler gives it `.SIS` like the rest.
#[test]
fn inline_asm() {
    let (_, syms) = build("byte x = 5\nasm\n    ld a,(g_x)\n    add a,a\n    ld (g_x),a\n    mul d,e\nend\nprint(x)");
    assert!(syms.contains_key("g_x"));
}

/// `interrupt frame`: chained in front of MOS's VBLANK handler, taken out
/// again at the end; the palette module sets colours with VDU 19.
#[test]
fn frame_interrupt_and_palette() {
    let (_, syms) = build("word ticks = 0\ninterrupt frame\n    ticks += 1\nend\npalette(PAL_LAYER2, 3, 0xE0)\nprint(ticks, rgb9(7, 0, 0))");
    for l in ["rt_irq_install", "rt_irq_restore", "rt_isr", "i_frame", "f_pal_vdu"] {
        assert!(syms.contains_key(l), "{l}");
    }
}
