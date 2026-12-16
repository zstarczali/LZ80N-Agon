//! Programs run on the built-in Agon (agon_emu): the eZ80 in ADL mode, MOS
//! and the VDP's text screen.

use crate::agon_emu::{Agon, Mos};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Compile and assemble for the Agon: the MOS executable.
pub fn build(src: &str) -> Vec<u8> {
    let asm = crate::compile_for(src, None, true, &dir())
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n")));
    let out = crate::asm::assemble(&asm, &dir())
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")));
    out.bin.expect("DEVICE AGON image")
}

/// Run `bin` with these files until it ends.
pub fn run_bin(bin: &[u8], files: &[(&str, &[u8])]) -> Agon {
    let mut m = Agon::new(bin, Mos::with_files(files));
    m.run(4_000_000_000).unwrap_or_else(|e| panic!("{e}\n{}", m.vdp.text()));
    m
}

/// Build and run `src`: the machine at the end.
pub fn run(src: &str) -> Agon {
    run_bin(&build(src), &[])
}

/// The text on the screen (rows without trailing spaces, no empty rows at the end).
pub fn screen(m: &Agon) -> String {
    m.vdp.text().trim_end().to_string()
}

#[test]
fn ez80_hello() {
    let m = run("print(\"Hello\", 1 + 2)");
    assert_eq!(screen(&m), "Hello 3");
}

#[test]
fn ez80_core_language() {
    let m = run(r#"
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
"#);
    let want = "Hello, world 12 HELLO, WORLD dlrow ,olleH 7\n-176 -2 1234 40320\n8.13 12 1\n300000 14285";
    assert_eq!(screen(&m), want);
}

/// Every example that builds for the Agon runs (300 frames, or to its end)
/// without an instruction, MOS call or VDU command the machine does not know.
#[test]
fn ez80_examples_run() {
    let ex = dir().join("../examples");
    let mut names: Vec<String> = std::fs::read_dir(&ex)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".lz80n"))
        .collect();
    names.sort();
    let mut bad = vec![];
    for n in &names {
        let path = ex.join(n);
        let src = std::fs::read_to_string(&path).unwrap();
        let asm = match crate::compile_for(&src, Some(&path), true, &ex) {
            Ok(a) => a,
            Err(_) => continue, // (a library the Agon does not have)
        };
        let bin = match crate::asm::assemble(&asm, &ex) {
            Ok(o) => o.bin.unwrap(),
            Err(_) => continue, // (instructions the eZ80 lacks in inline assembly)
        };
        let mut files: Vec<(String, Vec<u8>)> = vec![];
        for e in std::fs::read_dir(ex.join("assets")).unwrap().flatten() {
            files.push((format!("assets/{}", e.file_name().to_string_lossy()), std::fs::read(e.path()).unwrap()));
        }
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(a, b)| (a.as_str(), b.as_slice())).collect();
        let mut m = Agon::new(&bin, Mos::with_files(&refs));
        if let Err(e) = m.run_frames(300) {
            bad.push(format!("{n}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The SD card of the self-hosted compiler for the Agon (what
/// --export-selfhost writes) as files, without chain.on (each stage run
/// on its own).
fn selfhost_files() -> Vec<(String, Vec<u8>)> {
    let mut f = selfhost_sd();
    f.retain(|(n, _)| n != "chain.on");
    f
}

/// The whole SD card --export-selfhost writes (chain.on too).
pub(crate) fn selfhost_sd() -> Vec<(String, Vec<u8>)> {
    use std::sync::OnceLock;
    static FILES: OnceLock<Vec<(String, Vec<u8>)>> = OnceLock::new();
    FILES
        .get_or_init(|| {
            let sd = std::env::temp_dir().join(format!("lz80n-ez80-sd-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&sd);
            crate::export_selfhost_agon(&sd).unwrap();
            let mut out = vec![];
            fn walk(base: &std::path::Path, d: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
                for e in std::fs::read_dir(d).unwrap().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(base, &p, out);
                    } else {
                        let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                        out.push((rel, std::fs::read(&p).unwrap()));
                    }
                }
            }
            walk(&sd, &sd, &mut out);
            let _ = std::fs::remove_dir_all(&sd);
            out
        })
        .clone()
}

/// Run the stages (lexer.bin, ...) one after the other on these files; the
/// files at the end.
fn run_stages(files: Vec<(String, Vec<u8>)>, stages: &[&str]) -> Mos {
    let mut mos = Mos::default();
    mos.files = files.into_iter().collect();
    for st in stages {
        let bin = mos.files[&format!("{st}.bin")].clone();
        let mut m = Agon::new(&bin, mos);
        m.run(20_000_000_000).unwrap_or_else(|e| panic!("{st}: {e}\n{}", m.vdp.text()));
        mos = std::mem::take(&mut m.mos);
    }
    mos
}

/// The self-hosted compiler on the Agon compiles examples: the same binary
/// as the Rust assembler makes from its assembly.
#[test]
fn ez80_selfhost_pipeline() {
    let ex = dir().join("../examples");
    for name in ["text", "strings", "recursion", "classes", "tables", "bignum", "life", "shapes", "banks", "inherit"] {
        let mut files = selfhost_files();
        files.push(("in.lz80n".into(), std::fs::read(ex.join(format!("{name}.lz80n"))).unwrap()));
        let t = std::time::Instant::now();
        let mos = run_stages(files, &["lexer", "codegen", "asm"]);
        for e in ["codegen.err", "asm.err", "lexer.err"] {
            if let Some(d) = mos.files.get(e) {
                panic!("{name}: {e}: {}", String::from_utf8_lossy(d));
            }
        }
        let asm = String::from_utf8_lossy(&mos.files["out.asm"]).to_string();
        let want = crate::asm::assemble(&asm, &ex).unwrap_or_else(|e| panic!("{name}: {}", e[0])).bin.unwrap();
        let got = &mos.files["out.bin"];
        assert!(*got == want, "{name}: out.bin differs ({} / {} bytes)", got.len(), want.len());
        eprintln!("{name}: {:.1} s", t.elapsed().as_secs_f64());
    }
}

/// Cycle counts of typical work (run with `--ignored --nocapture`): the
/// yardstick of the speed work.
#[test]
#[ignore]
fn ez80_bench() {
    let progs: &[(&str, &str)] = &[
        ("loops", "word s = 0\nfor i = 1, 20000 do s += i & 7 end\nprint(s)"),
        ("arrays", "byte a[256]\nword w[300]\nword s = 0\nfor k = 1, 20 do\n for i = 0, 255 do a[i] = i end\n for i = 0, 299 do w[i] = i * 3 end\n for i = 0, 255 do s += a[i] end\n for i = 0, 299 do s += w[i] end\nend\nprint(s)"),
        ("calls", "function f(word x) -> word\n return x + 1\nend\nword s = 0\nfor i = 1, 10000 do s = f(s) end\nprint(s)"),
        ("recursion", "function fib(byte n) -> word\n if n < 2 then return n end\n return fib(n - 1) + fib(n - 2)\nend\nprint(fib(18))"),
        ("strings", "string s = \"\"\nword n = 0\nfor i = 1, 300 do\n s = str(i) .. \"x\"\n n += len(s) + find(s, \"x\")\nend\nprint(n)"),
        ("long", "long s = 0\nfor i = 1, 3000 do s += long(i) * 1234 / 7 end\nprint(s)"),
        ("fixed", "fixed f = 0\nfixed x = 0\nfor i = 1, 2000 do\n x += 0.125\n f += x * 0.5 - x / 3 + sin(byte(i))\nend\nprint(f)"),
        ("far", "far word a[20000]\nfor i = 0, 19999 do a[i] = i end\nlong s = 0\nfor i = 0, 19999 do s += a[i] end\nprint(s)"),
        ("structs", "struct P\n word x\n word y\nend\nP p[100]\nword s = 0\nfor k = 1, 20 do\n for i = 0, 99 do\n  p[i].x = i\n  p[i].y = p[i].x * 2\n  s += p[i].y\n end\nend\nprint(s)"),
    ];
    let mut total = 0;
    for (name, src) in progs {
        let m = run(src);
        eprintln!("{name:10} {:>10} cycles  {}", m.cycles, screen(&m));
        total += m.cycles;
    }
    eprintln!("{:10} {total:>10} cycles", "total");
}

/// Cycles of the self-hosted compiler's stages on two examples (run with
/// `--ignored --nocapture`).
#[test]
#[ignore]
fn ez80_bench_selfhost() {
    let ex = dir().join("../examples");
    let mut total = 0;
    for name in ["strings", "classes"] {
        let mut mos = Mos::default();
        mos.files = selfhost_files().into_iter().collect();
        mos.files.insert("in.lz80n".into(), std::fs::read(ex.join(format!("{name}.lz80n"))).unwrap());
        for st in ["lexer", "codegen", "asm"] {
            let bin = mos.files[&format!("{st}.bin")].clone();
            let mut m = Agon::new(&bin, mos);
            m.run(20_000_000_000).unwrap_or_else(|e| panic!("{st}: {e}"));
            eprintln!("{name:8} {st:8} {:>11} cycles ({:.2} s at 18.432 MHz)", m.cycles, m.cycles as f64 / 18.432e6);
            total += m.cycles;
            mos = std::mem::take(&mut m.mos);
        }
        assert!(mos.files.contains_key("out.bin"), "{name}: no out.bin");
    }
    eprintln!("total {total} cycles");
}

/// `benchmarks/benchmark.lz80n` on the built-in Agon (run with `--ignored
/// --nocapture`): its screen, the times of the seven tasks.
#[test]
#[ignore]
fn ez80_benchmark_program() {
    let src = std::fs::read_to_string(dir().join("../benchmarks/benchmark.lz80n")).unwrap();
    let m = run(&src);
    eprintln!("{}", screen(&m));
    assert!(screen(&m).contains("arith 500  primes 303  sqrt 20615"), "{}", screen(&m));
}

/// Pictures and samples whose data starts above $050000 (outside the bank
/// MB selects) reach the VDP whole.
#[test]
fn ez80_assets_above_64k() {
    let ex = dir().join("../examples");
    let src = r#"
asset big = image("assets/winter.png")
asset small = image("assets/sleigh.png")
asset snd = "assets/boom.wav"
draw_image(big, 0, 0)
draw_image(small, 0, 0)
sample_play(snd)
"#;
    let asm = crate::compile_for(src, Some(&ex.join("x.lz80n")), true, &ex).unwrap();
    let out = crate::asm::assemble(&asm, &ex).unwrap();
    let bin = out.bin.unwrap();
    let mut m = Agon::new(&bin, Mos::with_files(&[]));
    m.run(2_000_000_000).unwrap();
    for (id, data) in &m.vdp.buffers {
        // every buffer is a run of the program's bytes, as it was loaded,
        // or unpacked from one (a compressed picture)
        let packed = crate::compress::compress(data);
        let has = |d: &[u8]| bin.windows(d.len()).any(|w| w == d);
        assert!(has(data) || has(&packed), "buffer {id:#x}: not the program's data");
    }
    assert!(m.vdp.buffers.values().any(|v| v.len() == 96 * 128), "the small picture");
    assert!(m.vdp.buffers.contains_key(&0x6000), "the sample");
}

/// Functions called `f` and `f_end`: their frame labels do not clash on the
/// Agon either.
#[test]
fn ez80_selfhost_frame_labels() {
    let src = "function f(byte a) -> byte\n    return a + 1\nend\nfunction f_end(byte a) -> byte\n    return f(a) * 2\nend\nprint(f_end(3))\n";
    let mut files = selfhost_files();
    files.push(("in.lz80n".into(), src.as_bytes().to_vec()));
    let mos = run_stages(files, &["lexer", "codegen", "asm"]);
    for e in ["lexer.err", "codegen.err", "asm.err"] {
        if let Some(d) = mos.files.get(e) {
            panic!("{e}: {}", String::from_utf8_lossy(d));
        }
    }
    let mut m = Agon::new(&mos.files["out.bin"], Mos::default());
    m.run(100_000_000).unwrap();
    assert!(m.vdp.text().contains('8'), "{}", m.vdp.text());
}
