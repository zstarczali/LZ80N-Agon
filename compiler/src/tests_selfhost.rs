//! The self-hosted compiler (selfhost/*.lz80n) built for the Agon and run
//! on the built-in Agon (agon_emu): its stages agree with the Rust compiler.

#![allow(dead_code)]

use crate::agon_emu::{Agon, Mos};
use std::collections::HashMap;
use std::path::PathBuf;

type Built = (Vec<u8>, HashMap<String, u32>);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// A program for the Agon, its includes looked up in `dir`.
fn build_in(dir: &std::path::Path, src: &str) -> Built {
    let asm = crate::compile_for(src, Some(&dir.join("main.lz80n")), true, dir)
        .unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n")));
    let out = crate::asm::assemble(&asm, dir).unwrap_or_else(|e| panic!("assembler: {}", e[0]));
    let syms = out.symbols.iter().map(|(k, v)| (k.clone(), *v as u32)).collect();
    (out.bin.expect("no MOS executable"), syms)
}

/// A selfhost source (its includes in selfhost/).
fn build_sh(src: &str) -> Built {
    build_in(&root().join("selfhost"), src)
}

fn build(_name: &str, src: &str) -> Option<Built> {
    Some(build_in(&root().join("examples"), src))
}

/// Run a stage on these files until it ends: the files after it.
fn run_files(bin: &[u8], files: HashMap<String, Vec<u8>>) -> HashMap<String, Vec<u8>> {
    let mut mos = Mos::default();
    mos.files = files;
    let mut m = Agon::new(bin, mos);
    m.run(40_000_000_000).unwrap_or_else(|e| panic!("{e}\n{}", m.vdp.text()));
    std::mem::take(&mut m.mos.files)
}

fn run_stage(bin: &[u8], _syms: &HashMap<String, u32>, files: HashMap<String, Vec<u8>>) -> HashMap<String, Vec<u8>> {
    run_files(bin, files)
}

/// Run selfhost/lexer.lz80n on `src`: its tokens.bin.
fn selfhost_lex(bin: &[u8], _syms: &HashMap<String, u32>, src: &str) -> Vec<u8> {
    let files = HashMap::from([("in.lz80n".to_string(), src.as_bytes().to_vec())]);
    run_files(bin, files).remove("tokens.bin").expect("no tokens.bin")
}

/// Assemble `asm` with selfhost/asm.lz80n: (the MOS executable or the
/// asm.err text, cycles).
fn selfhost_assemble(bin: &[u8], _syms: &HashMap<String, u32>, asm: &str) -> (Result<Vec<u8>, String>, u64) {
    let mut mos = Mos::default();
    mos.files.insert("in.asm".into(), asm.as_bytes().to_vec());
    for (n, d) in crate::selfhost_support_files_agon() {
        mos.files.insert(n, d);
    }
    let mut m = Agon::new(bin, mos);
    m.run(40_000_000_000).unwrap_or_else(|e| panic!("self-hosted assembler: {e}"));
    let t = m.cycles;
    let files = &mut m.mos.files;
    if let Some(e) = files.remove("asm.err") {
        return (Err(String::from_utf8_lossy(&e).to_string()), t);
    }
    (files.remove("out.bin").ok_or_else(|| "no out.bin written".to_string()), t)
}

fn selfhost_runtime_files() -> Vec<(String, Vec<u8>)> {
    crate::selfhost_support_files_agon()
}

/// The support files in a folder for the test assembler's INCBIN (out.asm
/// of the self-hosted compiler takes lib/... files).
pub(crate) fn sh_support_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("lz80n_sh_support_agon_{}", std::process::id()));
        for (n, d) in crate::selfhost_support_files_agon() {
            let p = dir.join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, d).unwrap();
        }
        dir
    })
    .clone()
}

/// The lexer, code generator and asset stages for the Agon.
struct SelfHost {
    lex: Built,
    cg: Built,
    assets: Built,
}

impl SelfHost {
    fn new() -> SelfHost {
        let r = root();
        let read = |f: &str| std::fs::read_to_string(r.join("selfhost").join(f)).unwrap();
        SelfHost { lex: build_sh(&read("lexer.lz80n")), cg: build_sh(&read("codegen.lz80n")), assets: build_sh(&read("assets.lz80n")) }
    }

    /// Lexer, code generator and (if it lists assets) the asset stage on
    /// an SD card with these files: the assembly and the SD card after them.
    fn compile_sd(&self, sources: &[(&str, &[u8])]) -> Result<(String, HashMap<String, Vec<u8>>), String> {
        let mut files = HashMap::new();
        for (n, d) in sources {
            files.insert(n.to_string(), d.to_vec());
        }
        for (n, d) in selfhost_runtime_files() {
            files.insert(n, d);
        }
        let mut files = run_files(&self.lex.0, files);
        if files.contains_key("assets.on") {
            files = run_files(&self.assets.0, files);
            if let Some(e) = files.get("assets.err") {
                return Err(String::from_utf8_lossy(e).trim_end().to_string());
            }
        }
        let files = run_files(&self.cg.0, files);
        if let Some(e) = files.get("codegen.err") {
            return Err(String::from_utf8_lossy(e).trim_end().to_string());
        }
        let asm = String::from_utf8_lossy(files.get("out.asm").expect("no out.asm")).to_string();
        Ok((asm, files))
    }

    /// The assembly the self-hosted compiler makes for `src`, or its error.
    fn compile(&self, src: &str) -> Result<String, String> {
        let log = include_str!("../../selfhost/buildlog.lz80n");
        self.compile_files(&[("in.lz80n", src.as_bytes()), ("buildlog.lz80n", log.as_bytes())])
    }

    /// Like compile, with more source files on the SD card (includes).
    fn compile_files(&self, sources: &[(&str, &[u8])]) -> Result<String, String> {
        self.compile_sd(sources).map(|r| r.0)
    }
}

/// Run an assembled program: what it prints.
fn run_asm(asm: &str) -> String {
    run_asm_cpu(asm).0
}

/// Run an assembled program: what it prints, and the machine.
fn run_asm_cpu(asm: &str) -> (String, Agon) {
    let out = crate::asm::assemble(asm, &sh_support_dir()).unwrap_or_else(|e| panic!("assembler: {}", e[0]));
    let syms: HashMap<String, u32> = out.symbols.iter().map(|(k, v)| (k.clone(), *v as u32)).collect();
    let mut m = Agon::new(&out.bin.unwrap(), Mos::default());
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    m.run(4_000_000_000).unwrap_or_else(|e| panic!("emulator: {e}\noutput so far:\n{}", m.printed));
    (m.printed.clone(), m)
}

fn run_with(_name: &str, src: &str, setup: impl FnOnce(&mut Agon)) -> Option<(String, Agon)> {
    // the self-hosted compiler does not compress pictures: neither here
    crate::compress::OFF.with(|o| o.set(true));
    let (bin, syms) = build_in(&root().join("examples"), src);
    let mut m = Agon::new(&bin, Mos::default());
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    setup(&mut m);
    m.run(4_000_000_000).unwrap_or_else(|e| panic!("emulator: {e}\noutput so far:\n{}", m.printed));
    Some((m.printed.clone(), m))
}

fn run(name: &str, src: &str) -> Option<String> {
    run_with(name, src, |_| {}).map(|r| r.0)
}

/// Run with these files on the SD card: the output and the files at the end.
fn run_sd(_name: &str, src: &str, files: &[(&str, &[u8])]) -> (String, Mos) {
    let (bin, syms) = build_in(&root().join("examples"), src);
    let mut m = Agon::new(&bin, Mos::with_files(files));
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    m.run(4_000_000_000).unwrap_or_else(|e| panic!("emulator: {e}\noutput so far:\n{}", m.printed));
    (m.printed.clone(), std::mem::take(&mut m.mos))
}

/// Run an assembled program whose INCBINs are in `dir`.
fn run_asm_in(asm: &str, dir: &std::path::Path) -> (String, Agon) {
    let out = crate::asm::assemble(asm, dir).unwrap_or_else(|e| panic!("assembler: {}", e[0]));
    let syms: HashMap<String, u32> = out.symbols.iter().map(|(k, v)| (k.clone(), *v as u32)).collect();
    let mut m = Agon::new(&out.bin.unwrap(), Mos::default());
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    m.run(4_000_000_000).unwrap_or_else(|e| panic!("emulator: {e}\noutput so far:\n{}", m.printed));
    (m.printed.clone(), m)
}

/// Compile and run with the Rust compiler: what it prints, and the machine.
fn run_rust(src: &str) -> (String, Agon) {
    let (bin, syms) = build_in(&root().join("examples"), src);
    let mut m = Agon::new(&bin, Mos::default());
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    m.run(4_000_000_000).unwrap_or_else(|e| panic!("emulator: {e}\noutput so far:\n{}", m.printed));
    (m.printed.clone(), m)
}

fn token_records(src: &str) -> Vec<u8> {
    crate::token_records(src)
}


#[test]
fn selfhost_lexer_matches_rust() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let lexer_src = std::fs::read_to_string(root.join("selfhost/lexer.lz80n")).unwrap();
    let (nex, syms) = build_sh(&lexer_src);
    let mut inputs: Vec<(String, String)> = vec![];
    for entry in std::fs::read_dir(root.join("examples")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "lz80n") {
            inputs.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
        }
    }
    inputs.push(("selfhost/lexer.lz80n".into(), lexer_src.clone()));
    for (name, m) in [
        ("FILE", crate::prelude::FILE_AGON),
        ("LAYER2", crate::prelude::LAYER2_AGON),
        ("SPRITES", crate::prelude::SPRITES_AGON),
        ("PALETTE", crate::prelude::PALETTE_AGON),
    ] {
        inputs.push((format!("prelude {name}"), m.to_string()));
    }
    for (i, s) in [
        "x = 0x1F + $ff - 0b101 + 1_000 + 4294967295 'a' '\\n' '\\0'",
        "a <<= 1 b >>= 2 c != d ~= e -> f .. g . h <= >= << >> == = += -= *= /= %= &= |=",
        "f = 1.5 + 0.1 + 32767.99 + 3.14159265358979 + 0.5",
        "s = \"tab\\t nl\\n q\\\" bs\\\\ z\\0\"",
        "--[[ block\n comment ]] x --[[ unterminated",
        "x = 1 @",
        "y = 4294967296",
        "z = 0x",
        "w = 12ab",
        "s = \"open",
        "s = \"bad \\q\"",
        "c = 'ab'",
        "f = 32768.5",
        "asm x\nend",
        "asm\n  ld a,1  \n  nop ; end\n end ; done\nx",
        "asm\n  nop\n",
        "if a then b elseif c else d end while x do end for i = 1, 2 do break end",
        "! x",
        "",
        "   \n\t  -- only a comment",
    ]
    .iter()
    .enumerate()
    {
        inputs.push((format!("case {i}: {s:?}"), s.to_string()));
    }
    for (name, src) in &inputs {
        let want = token_records(src);
        let got = selfhost_lex(&nex, &syms, src);
        if got != want {
            let i = (0..want.len().min(got.len())).find(|&i| got[i] != want[i]).unwrap_or(want.len().min(got.len()));
            panic!(
                "{name}: token streams differ at byte {i} (lengths {} / {})\n rust: {:?}\n self: {:?}",
                want.len(),
                got.len(),
                &want[i.saturating_sub(8)..(i + 24).min(want.len())],
                &got[i.saturating_sub(8)..(i + 24).min(got.len())]
            );
        }
    }
}



/// The canonical text form of a syntax tree (the output of selfhost/parser.lz80n).
pub(crate) mod ast_text {
    use crate::ast::*;

    fn quoted(out: &mut String, bytes: &[u8]) {
        out.push('"');
        for &c in bytes {
            if !(32..=126).contains(&c) || c == b'"' || c == b'\\' {
                out.push_str(&format!("\\x{c:02X}"));
            } else {
                out.push(c as char);
            }
        }
        out.push('"');
    }

    fn open(out: &mut String, kind: &str, pos: crate::diag::Pos) {
        out.push_str(&format!("({kind} {}:{}", pos.line, pos.col));
    }

    fn ty(t: &TypeRef) -> String {
        match t {
            TypeRef::Prim(p) => p.name().to_string(),
            TypeRef::Named(n) => n.clone(),
        }
    }

    fn bin(op: BinOp) -> &'static str {
        use BinOp::*;
        match op {
            Add => "add", Sub => "sub", Mul => "mul", Div => "div", Mod => "mod", Concat => "concat",
            And => "and", Or => "or", Xor => "xor", Shl => "shl", Shr => "shr", Eq => "eq", Ne => "ne",
            Lt => "lt", Le => "le", Gt => "gt", Ge => "ge", LAnd => "land", LOr => "lor",
        }
    }

    fn opt(out: &mut String, e: &Option<Expr>) {
        match e {
            Some(e) => {
                out.push(' ');
                expr(out, e);
            }
            None => out.push_str(" _"),
        }
    }

    fn exprs(out: &mut String, list: &[Expr]) {
        for e in list {
            out.push(' ');
            expr(out, e);
        }
    }

    pub fn expr(out: &mut String, e: &Expr) {
        match &e.kind {
            ExprKind::Int(v) => {
                open(out, "int", e.pos);
                out.push_str(&format!(" {v}"));
            }
            ExprKind::Fixed(v) => {
                open(out, "fixed", e.pos);
                out.push_str(&format!(" {v}"));
            }
            ExprKind::Bool(b) => {
                open(out, "bool", e.pos);
                out.push_str(if *b { " true" } else { " false" });
            }
            ExprKind::Str(s) => {
                open(out, "str", e.pos);
                out.push(' ');
                quoted(out, &s.chars().map(|c| c as u32 as u8).collect::<Vec<_>>());
            }
            ExprKind::Name(n) => {
                open(out, "name", e.pos);
                out.push_str(&format!(" {n}"));
            }
            ExprKind::Index(b, i) => {
                open(out, "index", e.pos);
                out.push(' ');
                expr(out, b);
                out.push(' ');
                expr(out, i);
            }
            ExprKind::Field(b, n) => {
                open(out, "field", e.pos);
                out.push(' ');
                expr(out, b);
                out.push_str(&format!(" {n}"));
            }
            ExprKind::Call(n, args) => {
                open(out, "call", e.pos);
                out.push_str(&format!(" {n}"));
                exprs(out, args);
            }
            ExprKind::MethodCall(o, n, args) => {
                open(out, "method", e.pos);
                out.push(' ');
                expr(out, o);
                out.push_str(&format!(" {n}"));
                exprs(out, args);
            }
            ExprKind::Unary(op, x) => {
                open(out, "un", e.pos);
                out.push_str(match op {
                    UnOp::Neg => " neg",
                    UnOp::Not => " not",
                    UnOp::BitNot => " bitnot",
                });
                out.push(' ');
                expr(out, x);
            }
            ExprKind::Binary(op, l, r) => {
                open(out, "bin", e.pos);
                out.push_str(&format!(" {}", bin(*op)));
                out.push(' ');
                expr(out, l);
                out.push(' ');
                expr(out, r);
            }
            ExprKind::List(items) => {
                open(out, "list", e.pos);
                exprs(out, items);
            }
        }
        out.push(')');
    }

    fn body(out: &mut String, list: &[Stmt]) {
        out.push_str(" (body");
        for s in list {
            out.push(' ');
            stmt(out, s);
        }
        out.push(')');
    }

    pub fn stmt(out: &mut String, s: &Stmt) {
        match &s.kind {
            StmtKind::Far(inner, noinit) => {
                open(out, "far", s.pos);
                if *noinit {
                    out.push_str(" noinit");
                }
                out.push(' ');
                stmt(out, inner);
            }
            StmtKind::VarDecl { ty: t, name, array, init, is_const } => {
                open(out, "var", s.pos);
                out.push_str(&format!(" {}", t.as_ref().map(ty).unwrap_or("_".into())));
                out.push_str(&format!(" {name}"));
                opt(out, array);
                opt(out, init);
                out.push_str(if *is_const { " const" } else { " -" });
            }
            StmtKind::Assign { target, op, value } => {
                open(out, "assign", s.pos);
                out.push_str(&format!(" {}", op.map(bin).unwrap_or("=")));
                out.push(' ');
                expr(out, target);
                out.push(' ');
                expr(out, value);
            }
            StmtKind::If { arms, otherwise } => {
                open(out, "if", s.pos);
                for (c, b) in arms {
                    out.push_str(" (arm ");
                    expr(out, c);
                    body(out, b);
                    out.push(')');
                }
                if let Some(o) = otherwise {
                    out.push_str(" (else");
                    for s in o {
                        out.push(' ');
                        stmt(out, s);
                    }
                    out.push(')');
                }
            }
            StmtKind::While { cond, body: b } => {
                open(out, "while", s.pos);
                out.push(' ');
                expr(out, cond);
                body(out, b);
            }
            StmtKind::For { var, start, end, step, body: b } => {
                open(out, "for", s.pos);
                out.push_str(&format!(" {var} "));
                expr(out, start);
                out.push(' ');
                expr(out, end);
                opt(out, step);
                body(out, b);
            }
            StmtKind::Return(e) => {
                open(out, "return", s.pos);
                opt(out, e);
            }
            StmtKind::Break => open(out, "break", s.pos),
            StmtKind::Expr(e) => {
                open(out, "expr", s.pos);
                out.push(' ');
                expr(out, e);
            }
            StmtKind::Asm(b) => {
                open(out, "asm", s.pos);
                out.push(' ');
                quoted(out, b.as_bytes());
            }
            StmtKind::Asset { name, path, image } => {
                open(out, "asset", s.pos);
                out.push_str(&format!(" {name} "));
                quoted(out, &path.chars().map(|c| c as u32 as u8).collect::<Vec<_>>());
                out.push_str(if *image { " image" } else { " file" });
            }
        }
        out.push(')');
    }

    fn func(out: &mut String, f: &Func) {
        open(out, "func", f.pos);
        out.push_str(&format!(" {} (params", f.name));
        for (n, t) in &f.params {
            out.push_str(&format!(" (p {n} {})", ty(t)));
        }
        out.push(')');
        let ret = match (&f.ret, f.ret_str, &f.ret_named) {
            (Some(t), _, _) => t.name().to_string(),
            (None, true, _) => "string".into(),
            (None, false, Some(n)) => n.clone(),
            _ => "_".into(),
        };
        out.push_str(&format!(" {ret}"));
        body(out, &f.body);
        out.push(')');
    }

    pub fn program(p: &Program) -> String {
        let mut out = String::new();
        for item in &p.items {
            match item {
                Item::Func(f) => func(&mut out, f),
                Item::Interrupt(line, b, pos) => {
                    open(&mut out, "interrupt", *pos);
                    match line {
                        Some(e) => {
                            out.push(' ');
                            expr(&mut out, e);
                        }
                        None => out.push_str(" frame"),
                    }
                    body(&mut out, b);
                    out.push(')');
                }
                Item::Struct(sd) => {
                    open(&mut out, "struct", sd.pos);
                    out.push_str(&format!(" {} {} (fields", sd.name, sd.parent.as_deref().unwrap_or("_")));
                    for f in &sd.fields {
                        out.push(' ');
                        open(&mut out, "f", f.pos);
                        out.push_str(&format!(" {} {}", f.name, ty(&f.ty)));
                        opt(&mut out, &f.array);
                        opt(&mut out, &f.init);
                        out.push(')');
                    }
                    out.push_str(") (methods");
                    for m in &sd.methods {
                        out.push(' ');
                        func(&mut out, m);
                    }
                    out.push_str("))");
                }
                Item::Stmt(s) => stmt(&mut out, s),
            }
            out.push('\n');
        }
        out
    }

    /// Lex + parse with the Rust front end; the tree or `error L:C message`.
    pub fn of_source(src: &str) -> String {
        let r = crate::lexer::lex(src).and_then(crate::parser::parse);
        match r {
            Ok(p) => program(&p),
            Err(d) => format!("error {}:{} {}\n", d.pos.line, d.pos.col, d.msg),
        }
    }
}


#[test]
fn selfhost_parser_matches_rust() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let lexer_src = std::fs::read_to_string(root.join("selfhost/lexer.lz80n")).unwrap();
    let parser_src = std::fs::read_to_string(root.join("selfhost/parser.lz80n")).unwrap();
    let (lex_nex, lex_syms) = build_sh(&lexer_src);
    let (par_nex, par_syms) = build_in(&root.join("selfhost"), &parser_src);
    let mut inputs: Vec<(String, String)> = vec![];
    for entry in std::fs::read_dir(root.join("examples")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "lz80n") {
            inputs.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
        }
    }
    inputs.push(("selfhost/lexer.lz80n".into(), lexer_src.clone()));
    inputs.push(("selfhost/parser.lz80n".into(), parser_src.clone()));
    inputs.push(("selfhost/parser_core.lz80n".into(), std::fs::read_to_string(root.join("selfhost/parser_core.lz80n")).unwrap()));
    for (name, m) in [
        ("FILE", crate::prelude::FILE_AGON),
        ("LAYER2", crate::prelude::LAYER2_AGON),
        ("SPRITES", crate::prelude::SPRITES_AGON),
        ("PALETTE", crate::prelude::PALETTE_AGON),
    ] {
        inputs.push((format!("prelude {name}"), m.to_string()));
    }
    for (i, s) in [
        "x = -5 y = --5 z = -1.5 w = -(3) v = - - 2.25",
        "a = 1 + 2 * 3 - 4 / 5 % 6 .. \"s\" << 1 >> 2 & 3 ~ 4 | 5 == 6 ~= 7 < 8 <= 9 > 10 >= 11 and not b or c",
        "x += 1 x -= 1 x *= 2 x /= 2 x %= 3 x &= 4 x |= 5 x <<= 1 x >>= 1 a[i].f.g[2] = h(1, 2).m(3)",
        "if a then b() elseif c then d() elseif e then else f() end if x then end",
        "for i = 1, 10, 2 do break end for j = a, b do return end while x do return 5 end",
        "byte a[] = {1, 2, 3} word m[2][3] = {{1,2,3},{4,5,6}} far byte big[1000] const K = 4 var v = K",
        "Vec2 p = {1, 2} string s = \"x\\ty\" bool b",
        "struct P\n byte x = 1\n word t[4]\nend\nclass B extends P\n function m(byte a, P o) -> word return a end\n function n() end\nend",
        "function f(byte a, word b) -> string return \"\" end function g() -> Vec2 end function h() end",
        "interrupt raster(96) nextreg[0x4A] = 1 end interrupt frame ticks += 1 end",
        "asset s = \"a.png\" asset i = image(\"b.png\")",
        "asm\n ld a,1\nend",
        "x = 4294967295 y = 0x80000000",
        "x = ",
        "byte a[] = 5",
        "byte b = {1}",
        "byte c[]",
        "byte d[2][]",
        "1 = x",
        "f",
        "f(1)(2)",
        "far byte q",
        "if x then",
        "function f() function g() end end",
        "interrupt timer end",
        "asset a = 5",
        "asset a = image(5)",
        "struct S 5 end",
        "x = {}",
        "x = (1",
        "x = 1.5.y",
        "return",
        "x = 99999999999",
        "f(1, )",
        "a.b.5",
    ]
    .iter()
    .enumerate()
    {
        inputs.push((format!("case {i}: {s:?}"), s.to_string()));
    }
    let mut skipped = 0;
    for (name, src) in &inputs {
        let want = ast_text::of_source(src);
        let mut files = std::collections::HashMap::new();
        files.insert("in.lz80n".to_string(), src.as_bytes().to_vec());
        let files = run_stage(&lex_nex, &lex_syms, files);
        let files = run_stage(&par_nex, &par_syms, files);
        let got = String::from_utf8_lossy(files.get("ast.txt").expect("no ast.txt")).to_string();
        // (the Agon's limits: the large sources do not fit)
        if got.starts_with("error") && got.contains("program too large") || got.contains("more than 8000 tokens") {
            eprintln!("{name}: too large for the Agon's parser");
            skipped += 1;
            continue;
        }
        if got != want {
            let (mut wl, mut gl) = (want.lines(), got.lines());
            let mut line = 1;
            loop {
                match (wl.next(), gl.next()) {
                    (Some(a), Some(b)) if a == b => line += 1,
                    (a, b) => {
                        let cut = |s: Option<&str>| s.map(|s| s.chars().take(600).collect::<String>()).unwrap_or_default();
                        let (a, b) = (cut(a), cut(b));
                        let i = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
                        panic!("{name}: line {line} differs at column {i}\n rust: {}\n self: {}", &a[i.saturating_sub(60).min(a.len())..], &b[i.saturating_sub(60).min(b.len())..]);
                    }
                }
            }
        }
    }
    assert!(skipped * 4 < inputs.len(), "{skipped} of {} inputs too large", inputs.len());
}



fn selfhost_asm_check(names: &[&str]) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let asm_src = std::fs::read_to_string(root.join("selfhost/asm.lz80n")).unwrap();
    let (nex, syms) = build_sh(&asm_src);
    let dir = root.join("examples");
    for name in names {
        let path = dir.join(format!("{name}.lz80n"));
        let src = std::fs::read_to_string(&path).unwrap();
        let asm = crate::compile_for(&src, Some(&path), true, &dir).unwrap();
        let want = crate::asm::assemble(&asm, &dir).unwrap().bin.unwrap();
        let (got, t) = selfhost_assemble(&nex, &syms, &asm);
        let got = got.unwrap_or_else(|e| panic!("{name}: self-hosted assembler: {e}"));
        eprintln!("{name}: {} lines, {:.1} s at 18.432 MHz", asm.lines().count(), t as f64 / 18.432e6);
        assert_eq!(got.len(), want.len(), "{name}: size differs");
        if let Some(i) = (0..want.len()).find(|&i| got[i] != want[i]) {
            let a = i.saturating_sub(6);
            let r = crate::asm::assemble(&asm, &dir).unwrap();
            let mut near: Vec<(&String, &i64)> = r.symbols.iter().filter(|(_, v)| **v >= 0x040000 && **v <= 0x040000 + (i as i64)).collect();
            near.sort_by_key(|x| *x.1);
            panic!(
                "{name}: out.bin differs at offset {i} (${i:X}): self-hosted {:02X}, Rust {:02X}\n self {:02X?}\n rust {:02X?}\n after {:?}",
                got[i], want[i], &got[a..i + 10], &want[a..i + 10], near.last()
            );
        }
    }
}


/// The self-hosted assembler makes the same MOS executables as the Rust
/// assembler from the examples' assembly.
#[test]
fn selfhost_asm_matches_rust() {
    selfhost_asm_check(&["text", "strings", "shapes", "sound", "sprites", "images", "tables"]);
}

/// Every instruction form of the Rust encoder's test table, plus data
/// directives and expressions, through both assemblers.
#[test]
fn selfhost_asm_all_instruction_forms() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let enc = std::fs::read_to_string(root.join("compiler/src/asm/encode.rs")).unwrap();
    let head = "    DEVICE AGON\n    ORG $040000\nlab equ $040010\nlen equ 7\nstart:\n";
    let mut body = String::from(head);
    let mut n = 0;
    for line in enc.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("(\"") {
            if let Some((insn, _)) = rest.split_once("\", &[") {
                // jr/djnz targets are relative: tested below with a near label
                if insn.starts_with("jr") || insn.starts_with("djnz") {
                    continue;
                }
                let l = format!("    {}\n", insn.replace("\\\"", "\""));
                // (the forms the eZ80 has)
                if crate::asm::assemble(&format!("{head}{l}"), &root).is_ok() {
                    body.push_str(&l);
                    n += 1;
                }
            }
        }
    }
    assert!(n >= 75, "only {n} instruction forms");
    body.push_str(
        r#"    db "text",0,'a','bc',"q\"\n"
    db -1, 255, %1010, 0b11, 0x1F, 1Fh, 101b, 99d, 'A'+1, high $1234, low($1234), (lab >> 8) & $FF
    dw $1234, -2, $FFFF, lab - start, 2 * 3 + 4, 17 / 5, 17 % 5, 1 << 4 | 1, ~0 & $FF, !0, 3 > 2, 2 <= 1
    dl lab, start
    dd 70000, -1
    ds 5
    ds 3, $AA
    align 16
.local: dl .local, start.local
    ld.sis a,(lab)
    mlt de
    ex (sp),iy
    ld iyh,5
    ld (ix-128),b
    out (c),b
    jr .local
    jr nc,.local
    djnz .local
    jr $
"#,
    );
    let want = crate::asm::assemble(&body, &root).unwrap_or_else(|e| panic!("rust: {}\n{body}", e[0])).bin.unwrap();
    let src = std::fs::read_to_string(root.join("selfhost/asm.lz80n")).unwrap();
    let (nex, syms) = build_sh(&src);
    let got = selfhost_assemble(&nex, &syms, &body).0.unwrap_or_else(|e| panic!("self-hosted: {e}"));
    assert_eq!(got.len(), want.len());
    if let Some(i) = (0..want.len()).find(|&i| got[i] != want[i]) {
        panic!("differs at offset {i}: self {:02X?} rust {:02X?}", &got[i.saturating_sub(4)..i + 8], &want[i.saturating_sub(4)..i + 8]);
    }
}

#[test]
fn selfhost_asm_errors() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join("selfhost/asm.lz80n")).unwrap();
    let (nex, syms) = build_sh(&src);
    for (asm, want) in [
        ("    DEVICE AGON\n    ORG $040000\n    ld a,nosuch\n", "3: undefined symbol `nosuch`"),
        ("    DEVICE AGON\n    ORG $040000\n    jr far\n    ds 200\nfar: nop\n", "3: jr/djnz target out of range"),
        ("    DEVICE AGON\n    ORG $040000\n    frobnicate a\n", "3: unknown instruction `frobnicate`"),
        ("    DEVICE AGON\n    ORG $040000\n    ld (hl),(hl)\n", "3: invalid instruction `(hl),(hl)`"),
        ("    DEVICE AGON\n    ORG $040000\nx: nop\nx: nop\n", "4: label `x` defined twice"),
        ("    DEVICE AGON\n    ORG $040000\n    ld a,300\n", "3: value does not fit in a byte: `300`"),
        ("    DEVICE AGON\n    ORG $040000\n    jp $1000000\n", "3: value does not fit in 24 bits: `$1000000`"),
        ("    ASSERT 1 > 2, \"too big\"\n", "1: too big"),
    ] {
        let (r, _) = selfhost_assemble(&nex, &syms, asm);
        assert_eq!(r.err().as_deref().map(str::trim_end), Some(want), "{asm}");
        assert!(crate::asm::assemble(asm, &root).is_err(), "the Rust assembler accepts {asm}");
    }
}








/// Programs compiled by selfhost/codegen.lz80n print what the same programs
/// compiled by the Rust compiler print.
#[test]
fn selfhost_codegen_runs_like_rust() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        r#"print("Hi", 42, true, false, 300, 70000 - 4465)"#,
        r#"
byte a = 200
byte b = 100
word w = a + b
byte c = a + b
print(w, c, a * 2, a / 3, a % 7, a - b, b - a)
sbyte s = -5
sword t = -1000
print(s, t, s * 3, t / 7, t % 7, s - 120, -s, 0 - t)
print(a & 0x0F, a | 1, a ~ 0xFF, ~a, a << 2, a >> 3, s >> 1, t >> 2, w << 7)
word big = 65535
print(big + 1, big * big, word(s), sword(big), byte(t), sbyte(200), sword(s))
"#,
        r#"
const K = 3 * 4
const NEG = -7
byte x = K
print(K, NEG, x + NEG, K << 2)
var v = 1000
var u = 7
print(v, u)
"#,
        r#"
byte a = 5
word w = 300
sbyte s = -3
print(a < 6, a <= 5, a > 5, a >= 6, a == 5, a ~= 5, w > a, s < a, s < 0, w == 300)
print(a > 3 and w < 1000, a > 9 or s < 0, not (a == 5), not true)
bool b = a > 4
print(b, not b)
"#,
        r#"
byte n = 7
if n > 5 then
    print("big")
elseif n > 2 then
    print("mid")
else
    print("small")
end
for i = 1, 5 do write(i, " ") end
print("")
for i = 10, 0, -3 do write(i, " ") end
print("")
for i = 250, 255 do write(i, " ") end
print("")
for i = 0, 20, 7 do write(i, " ") end
print("")
for i = -3, 3 do write(i, " ") end
print("")
word k = 0
while true do
    k += 1
    if k == 4 then break end
end
print(k)
byte total = 0
for i = 1, 10 do
    if i == 8 then break end
    total += i
end
print(total)
"#,
        r#"
function add(byte x, word y) -> word
    return x + y
end
function sq(byte x) -> word
    return x * x
end
function neg(sword v) -> sword
    return -v
end
function even(byte v) -> bool
    return v % 2 == 0
end
function hello()
    print("hello")
end
hello()
print(add(5, 1000), sq(200), neg(-300), neg(7), even(4), even(7), add(byte(sq(3)), sq(byte(sq(2)))))
"#,
        r#"
byte t[5]
word ws[] = {100, 200, 300}
byte pr[] = {2, 3, 5, 7, 11}
for i = 0, 4 do t[i] = i * i end
t[2] += 10
print(t[0], t[1], t[2], t[3], t[4], ws[0] + ws[2], pr[4], ws[1])
word sum = 0
for i = 0, 4 do sum += pr[i] * t[i] end
print(sum)
memory[0xC000] = 77
print(memory[0xC000])
function fill(byte v)
    byte loc[3]
    for i = 0, 2 do loc[i] = v + i end
    print(loc[0], loc[1], loc[2])
end
fill(9)
"#,
        r#"
word f0 = 0
word f1 = 1
for i = 1, 20 do
    word f2 = f0 + f1
    f0 = f1
    f1 = f2
end
print(f1)
function gcd(word a, word b) -> word
    while b ~= 0 do
        word t = a % b
        a = b
        b = t
    end
    return a
end
print(gcd(1071, 462), gcd(17, 5))
word primes = 0
for n = 2, 200 do
    bool p = true
    for d = 2, 14 do
        if d < n and n % d == 0 then
            p = false
            break
        end
    end
    if p then primes += 1 end
end
print(primes)
"#,
        r#"
byte r
asm
    ld a,42
    ld (g_r),a
end
print(r)
"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let want = run(&format!("sh_cg_{i}"), src).unwrap();
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        let got = run_asm(&asm);
        assert_eq!(got, want, "program {i}:\n{src}");
    }
}

/// Strings, long, far arrays, addr(), the file module, includes and code
/// banking through the self-hosted compiler.
#[test]
fn selfhost_codegen_strings_long_far_files() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        r#"
string a = "Hello"
string b = a .. ", " .. "Agon" .. "!"
print(b, len(b), asc(b, 1), asc(b, 99))
string c = chr(65) .. chr(66) .. 7 .. true .. -3
print(c, str(1234) .. "x", c == "AB7true-3", c ~= b, "abc" < "abd", "b" > "abc", "ab" <= "ab", "" < "a")
string arr[] = {"zero", "one", "two"}
arr[1] = arr[1] .. "!"
print(arr[0], arr[1], arr[2], len(arr[2]))
function shout(string s, byte n) -> byte
    s = s .. "?"
    return len(s) + n
end
string m = "hm"
print(shout(m, 1), m)
string w = ""
for i = 0, 9 do w = w .. i end
print(w)
"#,
        // (string results as arguments; also in tests_lang.rs)
        crate::tests_lang::STRING_RESULT_ARGS,
        r#"
long x = 100000
long y = -70000
print(x + y, x - y, x * 3, y / 7, y % 7, -x, x / 3 * 3, x > y, y < 0, x == 100000)
long big = 0x7FFFFFFF
print(big, big + 1, x << 4, y >> 3, x & 0xFFFF, x | 1, x ~ 255)
word w = 65535
long z = w + 1
print(z, long(w) * long(w), word(z + 5), byte(x), sword(y))
function sq(long v) -> long
    return v * v
end
print(sq(46340), sq(-3))
long acc = 0
for i = 1, 1000 do acc += i * i end
print(acc)
"#,
        r#"
far byte big[20000]
far word ws[5000]
for i = 0, 19999, 997 do big[i] = byte(i % 251) end
ws[4999] = 12345
ws[0] = ws[4999] + 1
word s = 0
for i = 0, 19999, 997 do s += big[i] end
print(s, ws[0], ws[4999], big[1])
far long fl[3000]
far fixed16 f16[] = {1.5, -2.25, 30000.5}
far long li[] = {-1, 100000, 0x7FFFFFFF}
for i = 0, 2999 do fl[i] = long(i) * 1000 end
long ls = 0
for i = 0, 2999, 7 do ls += fl[i] end
f16[1] = f16[0] + f16[2]
print(ls, fl[2998], li[0], li[2], f16[1])
long n = 0
for k = 65530, 65545 do n += 1 end
for k = 2147483640, 2147483647 do n += 1 end
print(n)
for k = 100000, -100000, -40000 do write(k, " ") end
for k = -2147483648, -2147483646 do write(k, " ") end
long lo = 70000
long hi = 69999
for k = lo, hi do print("never") end
print()
byte buf[4]
buf[2] = 9
print(addr(buf) + 2 == addr(buf[2]), memory[addr(buf) + 2])
"#,
        r#"
byte b[8]
byte h = file_open("t.txt", FILE_WRITE)
for i = 0, 7 do b[i] = 'a' + i end
print(file_write(h, addr(b), 8))
file_close(h)
h = file_open("t.txt", FILE_READ)
print(file_size(h))
word c = file_getc(h)
string got = ""
while c ~= FILE_EOF do
    got = got .. chr(byte(c))
    c = file_getc(h)
end
file_close(h)
print(got, file_delete("t.txt"), file_open("t.txt", FILE_READ) == FILE_ERROR)
"#,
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
struct Cell
    byte a
    word b
end
far Cell c[3][4] = {{{1, 2}, {3, 4}}, {{5, 600}}}
far noinit Cell z[10]
byte k = 2
c[k][3].b = 999
z[k].b = 7
print(c[0][1].a, c[0][1].b, c[1][0].b, c[2][3].b, c[1][1].a, z[2].b)
"#,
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
    ];
    for (i, src) in programs.iter().enumerate() {
        let (want, _) = run_sd(&format!("sh_cg2_{i}"), src, &[]);
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        let got = run_asm(&asm);
        assert_eq!(got, want, "program {i}:\n{src}");
    }

    // include (each file once)
    let main = "include \"lib.lz80n\"\ninclude \"lib.lz80n\"\nprint(twice(21), K)\n";
    let lib = "const K = 5\nfunction twice(byte x) -> word\n    return x * 2\nend\n";
    let asm = sh.compile_files(&[("in.lz80n", main.as_bytes()), ("lib.lz80n", lib.as_bytes())]).unwrap();
    assert_eq!(run_asm(&asm), "42 5\n");

    // many functions (the Agon: no banking, one flat program)
    let mut big = String::new();
    for f in 0..20 {
        big.push_str(&format!("function f{f}(word x) -> word\n    word r = x\n"));
        for k in 0..4 {
            big.push_str(&format!("    r = r * 3 + {k} - (r >> 2) + (r & {f})\n"));
        }
        big.push_str("    return r\nend\n");
    }
    big.push_str("word t = 0\n");
    for f in 0..20 {
        big.push_str(&format!("t = t + f{f}({f})\n"));
    }
    big.push_str("print(t)\n");
    let want = run("sh_cg2_big", &big).unwrap();
    let asm = sh.compile(&big).unwrap_or_else(|e| panic!("big: {e}"));
    assert_eq!(run_asm(&asm), want);
}

/// Run a MOS executable made from `asm` with SD card `files`; the files afterwards.
fn run_asm_files(asm: &str, files: std::collections::HashMap<String, Vec<u8>>) -> std::collections::HashMap<String, Vec<u8>> {
    let out = crate::asm::assemble(asm, &sh_support_dir()).unwrap_or_else(|e| panic!("assembler: {}", e[0]));
    run_files(&out.bin.unwrap(), files)
}

/// The self-hosted compiler compiles the self-hosted lexer; that lexer
/// makes the same tokens as the lexer compiled by lz80nc.
#[test]
#[ignore = "the Agon's self-hosted compiler takes at most 8000 tokens (444K of memory): too few for its own sources"]
fn selfhost_compiles_lexer() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let sh = SelfHost::new();
    let lexer_src = std::fs::read_to_string(root.join("selfhost/lexer.lz80n")).unwrap();
    let asm = sh.compile(&lexer_src).unwrap_or_else(|e| panic!("self-hosted compiler: {e}"));
    for input in ["examples/hello.lz80n", "examples/shooter.lz80n", "selfhost/lexer.lz80n"] {
        let src = std::fs::read(root.join(input)).unwrap();
        let mut files = std::collections::HashMap::new();
        files.insert("in.lz80n".to_string(), src.clone());
        let want = run_stage(&sh.lex.0, &sh.lex.1, files.clone()).remove("tokens.bin").unwrap();
        let got = run_asm_files(&asm, files).remove("tokens.bin").expect("no tokens.bin");
        assert_eq!(got.len(), want.len(), "{input}: token stream length");
        assert!(got == want, "{input}: token streams differ");
    }
}

/// The self-hosted compiler compiles the self-hosted parser and assembler;
/// they give the same results as their lz80nc-compiled versions.
#[test]
#[ignore = "the Agon's self-hosted compiler takes at most 8000 tokens (444K of memory): too few for its own sources"]
fn selfhost_compiles_parser_and_assembler() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let sh = SelfHost::new();
    let rd = |p: &str| std::fs::read(root.join(p)).unwrap();
    // parser
    let asm = sh
        .compile_files(&[("in.lz80n", &rd("selfhost/parser.lz80n")), ("parser_core.lz80n", &rd("selfhost/parser_core.lz80n"))])
        .unwrap_or_else(|e| panic!("self-hosted compiler (parser): {e}"));
    let (par_nex, par_syms) = build_in(&root.join("selfhost"), &String::from_utf8(rd("selfhost/parser.lz80n")).unwrap());
    for input in ["examples/hello.lz80n", "examples/shooter.lz80n"] {
        let mut files = std::collections::HashMap::new();
        files.insert("in.lz80n".to_string(), rd(input));
        let toks = run_stage(&sh.lex.0, &sh.lex.1, files);
        let want = run_stage(&par_nex, &par_syms, toks.clone()).remove("ast.txt").unwrap();
        let got = run_asm_files(&asm, toks).remove("ast.txt").expect("no ast.txt");
        assert!(got == want, "{input}: syntax trees differ");
    }
    // assembler
    let asm_src = String::from_utf8(rd("selfhost/asm.lz80n")).unwrap();
    let asm = sh.compile(&asm_src).unwrap_or_else(|e| panic!("self-hosted compiler (asm): {e}"));
    let dir = root.join("examples");
    let path = dir.join("strings.lz80n");
    let prog = crate::compile_for(&std::fs::read_to_string(&path).unwrap(), Some(&path), true, &dir).unwrap();
    let want = crate::asm::assemble(&prog, &dir).unwrap().bin.unwrap();
    let mut files = std::collections::HashMap::new();
    files.insert("in.asm".to_string(), prog.into_bytes());
    let got = run_asm_files(&asm, files);
    assert!(got.get("asm.err").is_none(), "{}", String::from_utf8_lossy(&got["asm.err"]));
    assert!(got["out.bin"] == want, "strings: out.bin differs");
}

/// Bootstrap: the code generator compiled by lz80nc (stage 1) compiles its
/// own source (stage 2). Stage 2 must make the same assembly as stage 1,
/// for test programs and for its own source (a fixed point).
#[test]
#[ignore = "the Agon's self-hosted compiler takes at most 8000 tokens (444K of memory): too few for its own sources"]
fn selfhost_bootstrap() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let rd = |p: &str| std::fs::read(root.join(p)).unwrap();
    let mut sh = SelfHost::new();
    let sources: Vec<(&str, Vec<u8>)> = vec![("in.lz80n", rd("selfhost/codegen.lz80n")), ("parser_core.lz80n", rd("selfhost/parser_core.lz80n")), ("asset_info.lz80n", rd("selfhost/asset_info.lz80n")), ("buildlog.lz80n", rd("selfhost/buildlog.lz80n"))];
    let as_refs = |v: &Vec<(&'static str, Vec<u8>)>| v.iter().map(|(n, d)| (*n, d.clone())).collect::<Vec<_>>();
    let srcs = as_refs(&sources);
    let refs: Vec<(&str, &[u8])> = srcs.iter().map(|(n, d)| (*n, d.as_slice())).collect();
    let t = std::time::Instant::now();
    let asm2 = sh.compile_files(&refs).unwrap_or_else(|e| panic!("stage 1 compiling codegen.lz80n: {e}"));
    eprintln!("stage 1 -> stage 2: {} lines of assembly, {:.1} s", asm2.lines().count(), t.elapsed().as_secs_f64());
    let out = crate::asm::assemble(&asm2, &sh_support_dir()).unwrap_or_else(|e| panic!("assembling stage 2: {}", e[0]));
    let syms = out.symbols.iter().map(|(k, v)| (k.clone(), *v as u32)).collect();
    let stage1 = std::mem::replace(&mut sh.cg, (out.bin.clone().unwrap(), syms));
    // test programs: same assembly from both stages
    let progs = [
        "print(\"Hi\", 42)",
        "function f(byte n) -> word\n    if n < 2 then return 1 end\n    return n * f(n - 1)\nend\nstring s = \"x\" .. f(5)\nlong l = 100000 * 3\nprint(s, l)\n",
    ];
    for p in progs {
        let a2 = sh.compile(p).unwrap();
        let sh1 = SelfHost { lex: sh.lex.clone(), cg: stage1.clone(), assets: sh.assets.clone() };
        let a1 = sh1.compile(p).unwrap();
        assert!(a1 == a2, "stage 1 and stage 2 differ for:\n{p}");
    }
    // the fixed point
    let t = std::time::Instant::now();
    let asm3 = sh.compile_files(&refs).unwrap_or_else(|e| panic!("stage 2 compiling codegen.lz80n: {e}"));
    eprintln!("stage 2 -> stage 3: {:.1} s", t.elapsed().as_secs_f64());
    assert!(asm3 == asm2, "stage 2 compiles itself differently from stage 1");
}



/// Graphics and palettes through the
/// self-hosted compiler: the same pictures as with lz80nc.
#[test]
fn selfhost_codegen_layer2() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        r#"
layer2_visible(true)
layer2_clear(rgb(0, 0, 1))
for i = 0, 255 do plot(i, i % 192, byte(i)) end
hline(10, 100, 200, rgb(7, 7, 0))
vline(5, 0, 192, 0x1C)
line(0, 0, 255, 191, 0xE0)
line(255, 0, 0, 191, 0x03)
rect(20, 20, 60, 40, 0xFF)
fill_rect(100, 120, 50, 30, 0x92)
circle(128, 96, 50, 0x1F)
fill_circle(60, 150, 20, 0xE3)
ellipse(180, 60, 40, 20, 0x6D)
fill_ellipse(200, 150, 30, 15, 0x49)
triangle(10, 180, 60, 130, 110, 185, 0xFC)
fill_triangle(150, 10, 240, 40, 170, 90, 0x1C)
print(point(10, 100), point(0, 0), point(128, 46), rgb(7, 7, 3), TRANSPARENT)
print(layer2_width(), layer2_height())
"#,
        r#"
layer2_mode(L2_320)
layer2_clear(0)
for y = 0, 255, 17 do hline(0, byte(y), 320, byte(y)) end
for x = 0, 319, 13 do plot(x, 128, 0xFF) end
circle(160, 128, 100, 0xE0)
print(layer2_width(), layer2_height(), point(300, 128))
"#,
        r#"
layer2_clear(5)
layer2_flip()
plot(3, 4, 0xE0)
layer2_flip()
print(abs(-5), abs(7), min(3, 9), max(3, 9), min(-2, 5), max(word(70000 - 4465), 7))
print(frames() < 1000, kempston() & 0, key(KEY_A), random(1))
"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let (want, rcpu) = run_with(&format!("sh_l2_{i}"), src, |_| {}).unwrap();
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        let (got, scpu) = run_asm_cpu(&asm);
        assert_eq!(got, want, "program {i}: output\n{src}");
        assert!(rcpu.vdp.stream == scpu.vdp.stream, "program {i}: VDU streams differ");
        assert!(rcpu.vdp.fb == scpu.vdp.fb, "program {i}: pictures differ");
    }
}

/// Structs and classes (fields, defaults, methods, `self`, inheritance,
/// `super`, struct arrays and values) and sprites compiled by the
/// self-hosted compiler: the same output and sprite attributes as with lz80nc.
#[test]
fn selfhost_codegen_structs() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        r#"
struct Point
    sword x
    sword y
end
struct Rect
    Point a
    Point b
    byte tag = 7
    string name
    word w[3]
end
Point p = {3, -4}
Point q
q = p
q.x += 10
print(p.x, p.y, q.x, q.y)
Rect r
print(r.tag, len(r.name))
r = {{1, 2}, {30, 40}, 9, "box", {5, 6, 7}}
print(r.a.x, r.b.y, r.tag, r.name, r.w[0] + r.w[1] + r.w[2])
r.b = p
r.name = r.name .. "!"
print(r.b.x, r.b.y, r.name)
Point pts[4]
for i = 0, 3 do
    pts[i].x = sword(i) * 10
    pts[i].y = -sword(i)
end
sword sum = 0
for i = 0, 3 do sum += pts[i].x + pts[i].y end
print(sum, pts[2].x)
p = {p.y, p.x}
print(p.x, p.y)
function swap(Point a) -> Point
    return {a.y, a.x}
end
function area(Rect x) -> word
    return word(x.b.x - x.a.x) * word(x.b.y - x.a.y)
end
Point s = swap(q)
print(s.x, s.y, area(r), area({{0, 0}, {4, 5}}))
function name_of(Rect x) -> string
    return "R:" .. x.name
end
print(name_of(r), len(name_of(r)))
"#,
        r#"
class Counter
    word n = 100
    byte step = 1
    function bump()
        self.n += self.step
    end
    function get() -> word
        return self.n
    end
    function add(Counter other) -> word
        return self.n + other.n
    end
end
Counter c
c.bump()
c.bump()
print(c.get(), c.n)
Counter d = Counter(5, 2)
d.bump()
print(d.n, c.add(d), d.add(Counter(1, 1)))
Counter many[3]
many[1].bump()
for i = 0, 2 do write(many[i].get(), " ") end
print("")
class Ball
    word x
    word y
    sbyte dx = 1
    function init(word px, word py)
        self.x = px
        self.y = py
        self.dx = -1
    end
    function move()
        self.x = word(sword(self.x) + self.dx)
    end
    function describe() -> string
        return "ball " .. self.x .. "," .. self.y
    end
end
Ball b = Ball(10, 20)
b.move()
print(b.describe(), b.dx)
class Bouncy extends Ball
    byte bounces
    function move()
        super.move()
        self.bounces += 1
    end
    function fact(byte n) -> word
        if n <= 1 then return 1 end
        return word(n) * self.fact(n - 1)
    end
end
Bouncy y = Bouncy(50, 60)
y.move()
y.move()
Ball.move(y)
print(y.x, y.y, y.bounces, y.describe(), y.fact(6))
Ball copy = y
print(copy.x, copy.dx)
"#,
        r#"
for i = 0, 3 do
    sprite[i].position(word(i) * 20 + 32, 100)
    sprite[i].show(i)
end
sprite[1].mirror_x = true
sprite[1].update()
sprite[2].hide()
sprite[3].scale = 1
sprite[3].update()
print(sprite[0].id, sprite[3].id, sprite[0].x, sprite[1].x, sprite[0].overlaps(sprite[1]), sprite[3].visible)
"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let (want, rcpu) = run_with(&format!("sh_st_{i}"), src, |_| {}).unwrap();
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        let (got, scpu) = run_asm_cpu(&asm);
        assert_eq!(got, want, "program {i}: output\n{src}");
        assert!(rcpu.vdp.stream == scpu.vdp.stream, "program {i}: VDU streams differ");
    }
}




/// Which examples the self-hosted compiler compiles (and assembles); a
/// report, not a check: `cargo test --release selfhost_codegen_examples -- --ignored --nocapture`.
#[test]
#[ignore]
fn selfhost_codegen_examples() {
    let sh = SelfHost::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let mut names: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "lz80n"))
        .collect();
    names.sort();
    // the assets and included files of the examples on the SD card
    let mut extra: Vec<(String, Vec<u8>)> = vec![];
    for sub in ["assets", "lib"] {
        for e in std::fs::read_dir(root.join(sub)).unwrap() {
            let p = e.unwrap().path();
            if p.metadata().unwrap().len() < 200_000 {
                extra.push((format!("{sub}/{}", p.file_name().unwrap().to_string_lossy()), std::fs::read(&p).unwrap()));
            }
        }
    }
    let dir = std::env::temp_dir().join("lz80n_sh_examples");
    for p in names {
        let src = std::fs::read_to_string(&p).unwrap();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let mut srcs: Vec<(&str, &[u8])> = vec![("in.lz80n", src.as_bytes())];
        for (n, d) in &extra {
            srcs.push((n, d));
        }
        match sh.compile_sd(&srcs) {
            Ok((asm, files)) => {
                let _ = std::fs::remove_dir_all(&dir);
                for (n, d) in &files {
                    let p = dir.join(n);
                    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                    std::fs::write(p, d).unwrap();
                }
                match crate::asm::assemble(&asm, &dir) {
                    Ok(_) => eprintln!("EXAMPLE ok {name}"),
                    Err(e) => eprintln!("EXAMPLE asm-error {name}: {}", e[0]),
                }
            }
            Err(e) => eprintln!("EXAMPLE skip {name}: {e}"),
        }
    }
}

/// A PNG with uncompressed (stored) deflate blocks, made by hand.
fn stored_png(w: u32, h: u32, ctype: u8, depth: u8, raw: &[u8]) -> Vec<u8> {
    fn crc32(d: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, t: &[u8], body: &[u8]) {
        out.extend((body.len() as u32).to_be_bytes());
        let mut c = t.to_vec();
        c.extend(body);
        out.extend(&c);
        out.extend(crc32(&c).to_be_bytes());
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(100).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push((i + 1 == blocks.len()) as u8);
        z.extend((b.len() as u16).to_le_bytes());
        z.extend((!(b.len() as u16)).to_le_bytes());
        z.extend(*b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([depth, ctype, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    // the image data in two IDAT chunks
    let half = z.len() / 2;
    chunk(&mut out, b"IDAT", &z[..half]);
    chunk(&mut out, b"IDAT", &z[half..]);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// PNG files of many kinds, made with the png crate.
fn test_pngs() -> Vec<(String, Vec<u8>)> {
    let mut v = vec![];
    let mk = |w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, data: &[u8], pal: Option<(&[u8], &[u8])>, trns: Option<&[u8]>, comp: png::Compression, filt: png::FilterType| {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(color);
            enc.set_depth(depth);
            enc.set_compression(comp);
            enc.set_filter(filt);
            if let Some((p, t)) = pal {
                enc.set_palette(p.to_vec());
                if !t.is_empty() {
                    enc.set_trns(t.to_vec());
                }
            }
            if let Some(t) = trns {
                enc.set_trns(t.to_vec());
            }
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(data).unwrap();
        }
        out
    };
    let mut seed = 12345u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        (seed >> 16) as u8
    };
    use png::{BitDepth as D, ColorType as C, Compression as Z, FilterType as F};
    let (w, h) = (32u32, 16u32);
    let rgba: Vec<u8> = (0..w * h * 4).map(|i| if i % 4 == 3 { if i % 7 == 0 { 0 } else { 255 } } else { rnd() }).collect();
    let rgb: Vec<u8> = (0..w * h * 3).map(|_| rnd()).collect();
    let rgb16: Vec<u8> = (0..w * h * 6).map(|_| rnd()).collect();
    let rgba16: Vec<u8> = (0..w * h * 8).map(|_| rnd()).collect();
    let ga: Vec<u8> = (0..w * h * 2).map(|_| rnd()).collect();
    let gray: Vec<u8> = (0..w * h).map(|i| (i * 3) as u8).collect();
    let smooth: Vec<u8> = (0..w * h * 3).map(|i| (i / 40) as u8).collect();
    for (k, (filt, comp)) in [(F::NoFilter, Z::Fast), (F::Sub, Z::Best), (F::Up, Z::Default), (F::Avg, Z::Best), (F::Paeth, Z::Fast)].into_iter().enumerate() {
        v.push((format!("rgba{k}.png"), mk(w, h, C::Rgba, D::Eight, &rgba, None, None, comp, filt)));
        v.push((format!("smooth{k}.png"), mk(w, h, C::Rgb, D::Eight, &smooth, None, None, comp, filt)));
    }
    v.push(("rgb.png".into(), mk(w, h, C::Rgb, D::Eight, &rgb, None, Some(&[0, rgb[0], 0, rgb[1], 0, rgb[2]]), Z::Default, F::Paeth)));
    v.push(("rgb16.png".into(), mk(w, h, C::Rgb, D::Sixteen, &rgb16, None, None, Z::Default, F::Avg)));
    v.push(("rgba16.png".into(), mk(w, h, C::Rgba, D::Sixteen, &rgba16, None, None, Z::Best, F::Up)));
    v.push(("ga.png".into(), mk(w, h, C::GrayscaleAlpha, D::Eight, &ga, None, None, Z::Default, F::Sub)));
    v.push(("gray.png".into(), mk(w, h, C::Grayscale, D::Eight, &gray, None, Some(&[0, 9]), Z::Default, F::Paeth)));
    for (d, bits) in [(D::One, 1u32), (D::Two, 2), (D::Four, 4)] {
        let n = (w * bits).div_ceil(8) * h;
        let data: Vec<u8> = (0..n).map(|_| rnd()).collect();
        v.push((format!("gray{bits}.png"), mk(w, h, C::Grayscale, d, &data, None, None, Z::Default, F::Up)));
        let pal: Vec<u8> = (0..(3 << bits)).map(|_| rnd()).collect();
        let trns: Vec<u8> = (0..(1u32 << bits).min(3)).map(|i| (i * 100) as u8).collect();
        v.push((format!("pal{bits}.png"), mk(w, h, C::Indexed, d, &data, Some((&pal, &trns)), None, Z::Fast, F::NoFilter)));
    }
    let idx: Vec<u8> = (0..w * h).map(|_| rnd()).collect();
    let pal: Vec<u8> = (0..768).map(|_| rnd()).collect();
    v.push(("pal8.png".into(), mk(w, h, C::Indexed, D::Eight, &idx, Some((&pal, &[])), None, Z::Best, F::NoFilter)));
    // a stored (uncompressed) deflate stream
    let mut raw = vec![];
    for y in 0..h {
        raw.push((y % 5) as u8);
        raw.extend(&rgb[(y * w * 3) as usize..((y + 1) * w * 3) as usize]);
    }
    v.push(("stored.png".into(), stored_png(w, h, 2, 8, &raw)));
    v
}

/// The asset stage (selfhost/assets.lz80n) converts PNG and WAV files like
/// compiler/src/assets.rs: sprite patterns and pictures.
#[test]
fn selfhost_assets_match_rust() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join("selfhost/assets.lz80n")).unwrap();
    let stage = build_in(&root.join("selfhost"), &src);
    let mut files = std::collections::HashMap::new();
    let mut list = String::new();
    let mut want: Vec<(String, Vec<u8>)> = vec![];
    let mut n = 0;
    let dir = std::env::temp_dir().join("lz80n_assets_test");
    std::fs::create_dir_all(&dir).unwrap();
    let mut pngs = test_pngs();
    for f in ["sprites.png", "ships.png", "badge.png", "landscape.png"] {
        pngs.push((format!("assets/{f}"), std::fs::read(root.join("examples/assets").join(f)).unwrap()));
    }
    for (name, data) in &pngs {
        let p = dir.join(name.replace('/', "_"));
        std::fs::write(&p, data).unwrap();
        // patterns, when it is a sheet of 16x16 cells
        if let Ok(a) = crate::assets::load(&p) {
            n += 1;
            list.push_str(&format!("p t{n} {name}\n"));
            // (the VDP's RGBA2222 pixels)
            want.push((format!("a_t{n}.bin"), a.bytes.iter().map(|&b| crate::runtime_agon::rgba2222(b)).collect()));
        }
        let img = crate::assets::load_image(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
        n += 1;
        list.push_str(&format!("i t{n} {name}\n"));
        want.push((format!("a_t{n}.bin"), img.pixels.iter().map(|&b| crate::runtime_agon::rgba2222(b)).collect()));
        files.insert(name.clone(), data.clone());
    }
    // .wav samples: 8/16 bit, 1..3 channels, other chunks, `data` first
    let chunk = |id: &[u8], body: &[u8]| {
        let mut c = id.to_vec();
        c.extend((body.len() as u32).to_le_bytes());
        c.extend(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    };
    let fmt = |ch: u16, rate: u32, bits: u16| {
        let mut f = vec![];
        f.extend(1u16.to_le_bytes());
        f.extend(ch.to_le_bytes());
        f.extend(rate.to_le_bytes());
        f.extend((rate * (ch * bits / 8) as u32).to_le_bytes());
        f.extend((ch * bits / 8).to_le_bytes());
        f.extend(bits.to_le_bytes());
        f
    };
    let riff = |chunks: Vec<Vec<u8>>| {
        let body: Vec<u8> = chunks.concat();
        let mut w = b"RIFF".to_vec();
        w.extend((4 + body.len() as u32).to_le_bytes());
        w.extend(b"WAVE");
        w.extend(body);
        w
    };
    let pcm = |n: usize, seed: u32| -> Vec<u8> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1103515245).wrapping_add(12345);
                (x >> 16) as u8
            })
            .collect()
    };
    let wavs = vec![
        ("m8.wav", crate::assets::encode_wav(11025, 1, 8, &pcm(301, 1))),
        ("s16.wav", crate::assets::encode_wav(22050, 2, 16, &pcm(4000, 2))),
        ("odd.wav", riff(vec![chunk(b"LIST", b"abc"), chunk(b"fmt ", &fmt(3, 8000, 16)), chunk(b"data", &pcm(3 * 2 * 77 + 1, 3))])),
        ("first.wav", riff(vec![chunk(b"data", &pcm(999, 4)), chunk(b"fmt ", &fmt(2, 44100, 8))])),
    ];
    for (name, data) in &wavs {
        n += 1;
        list.push_str(&format!("w t{n} {name}\n"));
        want.push((format!("a_t{n}.bin"), crate::assets::wav_to_sample(data).unwrap().bytes));
        files.insert(name.to_string(), data.clone());
    }
    // the declarations in a program: lexed, then the asset stage
    let mut prog = String::new();
    for line in list.lines() {
        let mut it = line.splitn(3, ' ');
        let (k, n, p) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        if k == "i" {
            prog.push_str(&format!("asset {n} = image(\"{p}\")\n"));
        } else {
            prog.push_str(&format!("asset {n} = \"{p}\"\n"));
        }
    }
    files.insert("in.lz80n".into(), prog.into_bytes());
    let lexer_src = std::fs::read_to_string(root.join("selfhost/lexer.lz80n")).unwrap();
    let lex = build_sh(&lexer_src);
    let files = run_stage(&lex.0, &lex.1, files);
    assert!(files.contains_key("assets.on"), "the lexer should mark the assets");
    let out = run_stage(&stage.0, &stage.1, files);
    if let Some(e) = out.get("assets.err") {
        panic!("asset stage: {}\n{list}", String::from_utf8_lossy(e));
    }
    for (f, bytes) in want {
        let got = out.get(&f).unwrap_or_else(|| panic!("no {f}\n{list}"));
        if let Some(k) = (0..bytes.len().max(got.len())).find(|&k| bytes.get(k) != got.get(k)) {
            panic!("{f}: differs at {k} (lz80nc {:?}, self-hosted {:?}), lengths {} / {}\n{list}", bytes.get(k), got.get(k), bytes.len(), got.len());
        }
    }
}

/// Assets compiled by the self-hosted compiler (PNG patterns, .spr files,
/// pictures): the same output, patterns, sprites and
/// pictures as with lz80nc.
#[test]
fn selfhost_codegen_assets() {
    let sh = SelfHost::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let ex = root.join("examples");
    let spr: Vec<u8> = (0..512).map(|i| (i * 7) as u8).collect();
    std::fs::write(ex.join("assets/test_tmp.spr"), &spr).unwrap();
    let programs: &[&str] = &[
        r#"
asset sheet = "assets/sprites.png"
asset ships = "assets/ships.png"
asset more = "assets/test_tmp.spr"
sprite_load(0, sheet)
sprite_load(2, ships)
sprite_load(60, more)
sprites_visible(true, false)
for i = 0, 3 do
    sprite[i].position(word(i) * 40 + 32, 80)
    sprite[i].show(i)
end
print(sprite[1].pattern, sprite[3].x)
"#,
        r#"
asset landscape = image("assets/landscape.png")
asset badge = image("assets/badge.png")
const W = image_width(badge)
layer2_visible(true)
layer2_clear(0)
draw_image(landscape, 0, 40)
draw_image(badge, 100, 20)
draw_image(badge, -10, 180)
draw_image_part(badge, 200, 100, 8, 8, 16, 16)
draw_image_part(landscape, -4, 150, 32, 40, 64, 48)
print(W, image_height(badge), image_width(landscape), image_height(landscape))
far byte big[20000]
big[19999] = 5
print(big[19999] + 1)
"#,
        r#"
asset boom = "assets/boom.wav"
asset hum = "assets/hum.wav"
write(sample_playing(), " ")
sample_play(boom)
pause(30)
write(sample_playing(), " ")
pause(60)
print(sample_playing())
sample_loop(hum)
pause(100)
write(sample_playing(), " ")
sample_stop()
print(sample_playing())
sample_play(boom, 1)
byte vv = 2
sample_loop(hum, vv)
write(sample_playing(0), sample_playing(1), sample_playing(vv), " ")
sample_stop(2)
pause(120)
print(sample_playing(1), sample_playing(2), sample_playing())
layer2_mode(L2_200)
plot(5, 190, 0xE0)
layer2_scroll(4, -10)
print(point(9, 180), layer2_height())
"#,
    ];
    let mut sd: Vec<(String, Vec<u8>)> = vec![];
    for f in ["sprites.png", "ships.png", "test_tmp.spr", "landscape.png", "badge.png", "boom.wav", "hum.wav"] {
        sd.push((format!("assets/{f}"), std::fs::read(ex.join("assets").join(f)).unwrap()));
    }
    let dir = std::env::temp_dir().join("lz80n_sh_assets");
    for (i, src) in programs.iter().enumerate() {
        let (want, rcpu) = run_with(&format!("sh_as_{i}"), src, |_| {}).unwrap();
        let mut srcs: Vec<(&str, &[u8])> = vec![("in.lz80n", src.as_bytes())];
        for (n, d) in &sd {
            srcs.push((n, d));
        }
        let (asm, files) = sh.compile_sd(&srcs).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        let _ = std::fs::remove_dir_all(&dir);
        for (n, d) in &files {
            let p = dir.join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, d).unwrap();
        }
        let (got, cpu) = run_asm_in(&asm, &dir);
        assert_eq!(got, want, "program {i}: output\n{src}");
        assert!(rcpu.vdp.stream == cpu.vdp.stream, "program {i}: VDU streams differ");
    }
    let _ = std::fs::remove_file(ex.join("assets/test_tmp.spr"));
}


/// Arrays of more dimensions (globals, locals, far, struct fields,
/// initializer rows), string constants and the string / number built-ins
/// compiled by the self-hosted compiler: the same output as with lz80nc.
#[test]
fn selfhost_codegen_arrays_strings() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        r#"
byte m[3][4] = {{1, 2, 3}, {4, 5, 6, 7}, {8}}
word w[2][2][3]
sword flat[][3] = {1, 2, 3, 4, 5, 6, 7}
for y = 0, 2 do
    for x = 0, 3 do write(m[y][x], " ") end
end
print("")
for a = 0, 1 do
    for b = 0, 1 do
        for c = 0, 2 do w[a][b][c] = word(a) * 100 + word(b) * 10 + word(c) end
    end
end
print(w[1][0][2], w[0][1][1], w[1][1][2], flat[2][0], flat[1][2])
m[2][3] += 40
print(m[2][3], addr(m[1][0]) - addr(m))
far word big[100][50]
big[99][49] = 1234
big[3][7] = 37
print(big[99][49], big[3][7], big[3][8])
function local_grid() -> word
    byte g[2][3] = {{9, 8, 7}, {6, 5}}
    g[1][2] = 4
    return word(g[0][0]) * 100 + word(g[1][1]) * 10 + g[1][2]
end
print(local_grid())
struct Board
    byte cells[3][3]
    byte turn
end
Board bd
bd.cells[1][2] = 5
bd.cells[2][2] = 9
bd.turn = 1
print(bd.cells[1][2] + bd.cells[2][2], bd.turn)
Board boards[2]
boards[1].cells[0][1] = 3
print(boards[1].cells[0][1], boards[0].cells[0][1])
string names[2][2] = {{"a", "b"}, {"c"}}
print(names[0][1], names[1][0], len(names[1][1]))
"#,
        r#"
const TITLE = "LZ80N"
const N = 3
string parts[] = {TITLE, "next"}
print(TITLE, len(TITLE), parts[0] .. "/" .. parts[1])
string s = "Hello, World"
print(upper(s), lower(s), sub(s, 7, 5), sub(s, 10, 9), len(sub(s, 20, 3)))
print(find(s, "World"), find(s, "xyz"), find(upper(s), lower("LD")), find(s, sub("o, W", 0, 2)))
print(val("-45"), val("7up"), val(""), val(sub("x123", 1, 3)) + 1)
print(clamp(5, 1, 3), clamp(-5, -2, 9), clamp(200, 10, 100), clamp(word(70), 1, 50))
print(sqrt(0), sqrt(16), sqrt(1000), sqrt(65535))
string t = upper("abc") .. sub(TITLE, 2, N)
print(t)
"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let want = run(&format!("sh_ar_{i}"), src).unwrap();
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        assert_eq!(run_asm(&asm), want, "program {i}\n{src}");
    }
}

/// `fixed` / `fixed16` arithmetic, conversions, constants, arrays, fields
/// and the math built-ins compiled by the self-hosted compiler: the same
/// output as with lz80nc.
#[test]
fn selfhost_codegen_fixed() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        r#"
const G = 0.25
const BIG = 300.5
fixed v = 1.5
fixed g = G
word n = 3
v += g * 2
print(v, v * n, v / 2, -v, v * 1.5, v / 0.75, v % 1, v >> 1, v << 2)
print(fixed(n) + 0.5, sword(-1.25), byte(v), round(2.5), round(-2.5), round(v))
print(v > 1, v < g, v == 2, abs(-v), min(v, g), max(v, 3), clamp(v, 0, 1.75))
fixed arr[] = {0.5, 1, -2.25}
print(arr[0] + arr[1] + arr[2])
struct Body
    fixed x
    fixed vy
    byte tag = 3
end
Body b
b.x = 1.5
b.vy = -0.5
for i = 1, 4 do
    b.vy += G
    b.x += b.vy
end
print(b.x, b.vy)
function half(fixed f) -> fixed
    return f / 2
end
print(half(5), half(v) * half(v))
string s = "v=" .. v .. " g=" .. g
print(s)
print(sin(0), sin(64), cos(0), sin(32), cos(128), atan2(1, 1), atan2(-1.0, -1.0), atan2(0, 5))
print(sqrt(2.0), sqrt(16.0), sqrt(-1.0), sqrt(100))
"#,
        r#"
fixed16 sum = 0
for k = 1, 1000 do sum += 0.001 end
print(sum)
fixed16 a = 1000.25
fixed16 b = -3.5
print(a + b, a - b, a * b, a / b, a * 3, a / 4, -a, a > b, a == 1000.25)
fixed f = 2.75
print(fixed16(f) + a, fixed(b), long(a), sword(b), fixed16(7), fixed16(20000) / 2)
long l = 5
print(fixed16(l) * 1.5, BIG16, a >> 2, b << 1)
const BIG16 = 12345.5
fixed16 t[] = {1.5, -2, 30000.125}
print(t[0] + t[1] + t[2], min(a, b), max(a, b), abs(b))
"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let want = run(&format!("sh_fx_{i}"), src).unwrap();
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        assert_eq!(run_asm(&asm), want, "program {i}\n{src}");
    }
}

/// Interrupt handlers (frame, raster lines, the frame line itself, 32-bit
/// code in a handler) compiled by the self-hosted compiler: the same output
/// and raster state as with lz80nc.
#[test]
fn selfhost_codegen_interrupts() {
    let sh = SelfHost::new();
    let programs: &[&str] = &[
        "byte n = 0\ninterrupt frame\n    n += 1\nend\npause(5)\nprint(n >= 5, frames() >= 5)",
        r#"
long total = 0
word calls = 0
far byte seen[100]
function bump(word k)
    calls += k
end
interrupt frame
    total += 100000
    bump(2)
    seen[calls % 100] = 1
end
long x = 7
pause(4)
x = x * 1000 + 5
print(x, total >= 300000, calls >= 6, seen[4])
"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let (want, _) = run_with(&format!("sh_irq_{i}"), src, |_| {}).unwrap();
        let asm = sh.compile(src).unwrap_or_else(|e| panic!("program {i}: self-hosted compiler: {e}\n{src}"));
        let (got, _) = run_asm_cpu(&asm);
        assert_eq!(got, want, "program {i}\n{src}");
    }
}

/// A main program too large for the resident area: the self-hosted
/// compiler moves its statements into code pages (chunks called in order).
#[test]
#[ignore = "the Agon's self-hosted compiler takes at most 8000 tokens"]
fn selfhost_codegen_large_main() {
    let sh = SelfHost::new();
    let mut src = String::from("word x = 1\nword y = 0\n");
    for b in 0..80 {
        src.push_str("if x ~= 12345 then\n");
        for k in 0..20 {
            src.push_str(&format!("    x = x * 3 + {}\n    y = y ~ x\n", b * 20 + k));
        }
        src.push_str("end\n");
        if b % 10 == 0 {
            src.push_str("print(x, y)\n");
        }
    }
    src.push_str("print(x, y)\n");
    let want = run("sh_big", &src).unwrap();
    let asm = sh.compile(&src).unwrap_or_else(|e| panic!("self-hosted compiler: {e}"));
    assert!(asm.contains("__mc_0_bank:"), "the main program should be in code pages");
    assert_eq!(run_asm(&asm), want);
}



/// The assembler's one pass: lines with forward references are assembled
/// again at the end; a forward reference that may change a size (or an
/// error) runs the classic passes. Same .bin as the Rust assembler.
#[test]
fn selfhost_asm_forward_refs() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let src = std::fs::read_to_string(root.join("selfhost/asm.lz80n")).unwrap();
    let (nex, syms) = build_sh(&src);
    let dev = "    DEVICE AGON\n    ORG $040000\n";
    for (body, one_pass) in [
        // forward calls, jumps, local labels, data; an EQU defined after its use
        (
            "start:\n    call later\n    ld hl,later.x\n    jr .fwd\n    nop\n.fwd: ld a,(ix+off)\n    dl later, .fwd, start.fwd\n    db high later, low later\n    jp later\nlater:\n    nop\n.x: ret\n    dl fin, fin\n    db 7\nfin: nop\n    ld bc,fin.y\n.y: nop\noff equ 5\n",
            true,
        ),
        // db lines of plain bytes (one block), and the forms that take the slow way
        ("start:\n    db $1, 255 , 0,$Ab,7\t, $ff\n    db 0\n    dz 1,2\n    defb $10,20\n    db 1fh, 'a', \"b\", -1, 2+3, $123 & $FF\n", true),
        // DS with a size defined later: the classic passes
        ("start:\n    call later\n    ds count, $AA\nlater: ret\ncount equ 3\n", false),
        // EQU and ORG with forward references
        ("start:\n    jp later\nsize equ later - start\n    dw size\n    ORG $040100\nlater: ret\n", false),
    ] {
        let body = format!("{dev}{body}");
        let want = crate::asm::assemble(&body, &root).unwrap_or_else(|e| panic!("rust: {}\n{body}", e[0])).bin.unwrap();
        let files = run_files(&nex, HashMap::from([("in.asm".to_string(), body.as_bytes().to_vec())]));
        if let Some(e) = files.get("asm.err") {
            panic!("self-hosted: {}\n{body}", String::from_utf8_lossy(e));
        }
        let log = String::from_utf8_lossy(&files["build.log"]).to_string();
        assert_eq!(log.contains("asm: 1 pass, "), one_pass, "{log}\n{body}");
        let got = &files["out.bin"];
        assert_eq!(got.len(), want.len(), "{body}");
        if let Some(i) = (0..want.len()).find(|&i| got[i] != want[i]) {
            panic!("differs at offset {i}: self {:02X?} rust {:02X?}\n{body}", &got[i.saturating_sub(4)..i + 8], &want[i.saturating_sub(4)..i + 8]);
        }
    }
    // a source with CRLF line ends (in.asm written on a PC)
    let crlf = format!("{dev}start:\n    call later ; a comment\n    db \"a;b\", 1\nlater: ret\n");
    let want = crate::asm::assemble(&crlf, &root).unwrap().bin.unwrap();
    let got = selfhost_assemble(&nex, &syms, &crlf.replace('\n', "\r\n")).0.unwrap();
    assert!(got == want, "CRLF source");
    // errors after a kept line: as the classic passes report them
    let (r, _) = selfhost_assemble(&nex, &syms, &format!("{dev}    call later\n    ld a,300\nlater: ret\n"));
    assert_eq!(r.err().as_deref().map(str::trim_end), Some("4: value does not fit in a byte: `300`"));
    let (r, _) = selfhost_assemble(&nex, &syms, &format!("{dev}    call later\n    jp nosuch\nlater: ret\n"));
    assert_eq!(r.err().as_deref().map(str::trim_end), Some("4: undefined symbol `nosuch`"));
}

/// Where a stage of the self-hosted compiler spends its time: cycles per
/// function (flat), the stage given by LZ80N_PROFILE (lexer, codegen, asm;
/// default asm) on an example without assets (LZ80N_EXAMPLE; default strings). Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn selfhost_profile() {
    let stage = std::env::var("LZ80N_PROFILE").unwrap_or_else(|_| "asm".into());
    let src = std::fs::read_to_string(root().join(format!("selfhost/{stage}.lz80n"))).unwrap();
    let (bin, syms) = build_sh(&src);
    // the input: the files the stage before leaves
    let mut files: HashMap<String, Vec<u8>> = crate::tests_ez80::selfhost_sd().into_iter().collect();
    files.remove("chain.on");
    files.insert("in.lz80n".into(), std::fs::read(root().join(format!("examples/{}.lz80n", std::env::var("LZ80N_EXAMPLE").unwrap_or("strings".into())))).unwrap());
    for st in ["lexer", "codegen", "asm"] {
        if st == stage {
            break;
        }
        let b = files[&format!("{st}.bin")].clone();
        files = run_files(&b, files);
    }
    let mut labels: Vec<(u32, String)> = syms
        .iter()
        .filter(|(k, _)| !k.contains('.') && (k.starts_with("f_") || k.starts_with("rt_") || k.starts_with("__main")))
        .map(|(k, v)| (*v, k.clone()))
        .collect();
    labels.sort();
    let mut mos = Mos::default();
    mos.files = files;
    let mut m = Agon::new(&bin, mos);
    let mut prof: HashMap<String, u64> = HashMap::new();
    while !m.exited {
        let pc = m.pc;
        let c0 = m.cycles;
        m.step().unwrap();
        let i = labels.partition_point(|(a, _)| *a <= pc);
        let name = if i == 0 { "?".to_string() } else { labels[i - 1].1.clone() };
        *prof.entry(name).or_default() += m.cycles - c0;
    }
    let total: u64 = prof.values().sum();
    let mut v: Vec<_> = prof.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!("{stage}: {total} cycles");
    for (n, c) in v.iter().take(40) {
        eprintln!("{:>6.2}% {c:>11} {n}", *c as f64 * 100.0 / total as f64);
    }
}

/// Where an example spends a frame: cycles per function (flat) in 100 frames
/// after the first 200, the example given by LZ80N_EXAMPLE. The rest of the
/// 307200 cycles is waiting in rt_vsync. Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn game_profile() {
    let ex = root().join("examples");
    let name = std::env::var("LZ80N_EXAMPLE").unwrap_or("christmas".into());
    let path = ex.join(format!("{name}.lz80n"));
    let src = std::fs::read_to_string(&path).unwrap();
    let asm = crate::compile_for(&src, Some(&path), true, &ex).unwrap();
    let out = crate::asm::assemble(&asm, &ex).unwrap();
    let mut labels: Vec<(u32, String)> = out.symbols.iter()
        .filter(|(k, _)| !k.contains('.') && (k.starts_with("f_") || k.starts_with("rt_") || k.starts_with("__main")))
        .map(|(k, v)| (*v as u32, k.clone())).collect();
    labels.sort();
    let mut mos = Mos::default();
    for e in std::fs::read_dir(ex.join("assets")).unwrap().flatten() {
        mos.files.insert(format!("assets/{}", e.file_name().to_string_lossy()), std::fs::read(e.path()).unwrap());
    }
    let bin = out.bin.unwrap();
    let mut m = Agon::new(&bin, mos);
    m.run_frames(200).unwrap();
    let mut prof: HashMap<String, u64> = HashMap::new();
    let c1 = m.cycles;
    while !m.exited && m.cycles < c1 + 100 * 307200 {
        let pc = m.pc;
        let c0 = m.cycles;
        m.step().unwrap();
        let i = labels.partition_point(|(a, _)| *a <= pc);
        let n = if i == 0 { "?".to_string() } else { labels[i - 1].1.clone() };
        *prof.entry(n).or_default() += m.cycles - c0;
    }
    let total: u64 = prof.values().sum();
    let mut v: Vec<_> = prof.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!("{name}: {total} cycles, exited {}", m.exited);
    for (n, c) in v.iter().take(14) {
        eprintln!("{:>6.2}% {:>9}/frame {n}", *c as f64 * 100.0 / total as f64, c / 100);
    }
}

fn selection_build(src: &str) -> Built {
    build_sh(src)
}

/// Comments, strings, longer names, members and the program's own assembly
/// names do not add a library module; its real uses do (LZ80N 2.1.0, #46).
#[test]
fn library_selection() {
    let plain = selection_build("print(1)").0;
    for src in [
        "-- rectangle palette sprite copper file_open play( draw_image\nprint(1)",
        "--[[ circle\n palette Sprite copper ]]\nprint(1)",
    ] {
        assert!(selection_build(src).0 == plain, "{src}");
    }
    let has = |src: &str, label: &str| selection_build(src).1.contains_key(label);
    let song = "class Song\n    byte volume\n    word line = 5\n    function play()\n        self.volume += 1\n    end\nend\nSong s\ns.play()\nprint(s.volume, s.line)\n";
    assert!(!has(song, "f_line") && !has(song, "f_volume"));
    assert!(!has("print(\"circle copper\")\nword rnge_circle_count = 1\nprint(rnge_circle_count)", "f_circle"));
    for (src, label) in [
        ("circle(10, 10, 2, 7)", "f_circle"),
        ("palette(PAL_LAYER2, 0, 7)", "f_palette"),
        ("sprite[0].show(1)", "g_sprite"),
        ("print(file_exists(\"x\"))", "f_file_exists"),
        ("sound_off(0)", "f_sound_off"),
        ("asm\n call f_circle\nend", "f_circle"),
        ("asm\n ld hl,g_sprite\nend", "g_sprite"),
    ] {
        assert!(has(src, label), "{src}");
    }
    assert!(crate::compile_for("copper_begin()", None, true, &root()).is_err());
}

/// The compiler on the Agon chooses the same modules.
#[test]
fn selfhost_library_selection() {
    let sh = SelfHost::new();
    let runtime = selfhost_runtime_files();
    // (from the tokens: the code generator leaves out unused functions)
    let modules = |src: &str| -> Vec<&str> {
        let mut files: HashMap<String, Vec<u8>> = runtime.iter().cloned().collect();
        files.insert("in.lz80n".into(), src.as_bytes().to_vec());
        let files = run_files(&sh.lex.0, files);
        let tokens = &files["tokens.bin"];
        [("sprite", "sprites_visible"), ("layer2", "layer2_visible"), ("palette", "palette_select"), ("file", "file_opendir"), ("sound", "sound_mix")]
            .into_iter()
            .filter(|(_, name)| tokens.windows(name.len()).any(|w| w == name.as_bytes()))
            .map(|m| m.0)
            .collect()
    };
    for src in [
        "-- circle palette sprite copper file_open play(\nprint(1)",
        "--[[ circle\n palette ] \" ' sprite ]]print(1)",
        "print(\"circle \\\" palette sprite play(\")",
        "print('\"') -- circle \"\nprint('\\'') -- sprite",
        "word rnge_circle_count = 1\nword my_file_x = 2\nprint(rnge_circle_count, my_file_x)",
        "asm\n ex af,af' ; circle\n ex af,af'\n nop ; f_palette\nend\nprint(1)",
    ] {
        assert!(modules(src).is_empty(), "{:?}\n{src}", modules(src));
    }
    for (src, want) in [
        ("fill_rect(1, 1, 5, 5, 7)", vec!["layer2"]),
        ("fill_ellipse(9, 9, 5, 7, 7)", vec!["layer2"]),
        ("fill_triangle(1, 1, 5, 5, 1, 7, 7)", vec!["layer2"]),
        ("vdu_batch(true)", vec!["layer2"]),
        ("--[[ x ]]circle(9, 9, 5, 7)", vec!["layer2"]),
        ("sprite[0].show(1)", vec!["sprite", "layer2"]),
        ("string s = \"a\"..file_exists(\"x\")\nprint(s)", vec!["file"]),
        ("asm\n ex af,af'\n ex af,af'\n ld hl,p_palette_colour\nend", vec!["palette"]),
        ("play(0, \"c\")", vec!["sound"]),
    ] {
        assert_eq!(modules(src), want, "{src}");
    }
    for n in (488..=516).step_by(4) {
        let pad = " ".repeat(n);
        assert_eq!(modules(&format!("{pad}circle(9, 9, 5, 7)")), ["layer2"], "{n}");
        assert!(modules(&format!("print(1){pad}-- circle")).is_empty(), "{n}");
        assert!(modules(&format!("{pad}word rnge_circle = 1")).is_empty(), "{n}");
    }
}

#[test]
fn two_joysticks() {
    let src = "byte n = 1\nprint(kempston(), kempston(0), kempston(1), kempston(n), kempston(n - 1))\nif kempston(1) & JOY_FIRE2 ~= 0 then print(\"fire 2\") end\n";
    let sh = SelfHost::new();
    let asm = sh.compile(src).unwrap();
    // port 1: right PC7, up PC1, button 1 PD5; port 2: left PC4, down PC2,
    // button 2 PD6 (low when pressed)
    let want = "25 25 54 54 25\nfire 2\n";
    let press = |m: &mut Agon| {
        m.port_c = !(0x80 | 0x02 | 0x10 | 0x04);
        m.port_d = !(0x20 | 0x40);
    };
    assert_eq!(run_with("joy2", src, press).unwrap().0, want);
    let out = crate::asm::assemble(&asm, &sh_support_dir()).unwrap_or_else(|e| panic!("assembler: {}", e[0]));
    let syms: HashMap<String, u32> = out.symbols.iter().map(|(k, v)| (k.clone(), *v as u32)).collect();
    let mut m = Agon::new(&out.bin.unwrap(), Mos::default());
    m.print_hooks = Some((syms["rt_putc"], syms.get("rt_pp_chr").copied().unwrap_or(0xFF_FFFF), syms["rt_newline"]));
    press(&mut m);
    m.run(4_000_000_000).unwrap();
    assert_eq!(m.printed, want);
    // the second button is a fire button of old programs too
    let one = run_with("joy1", "print(kempston())", |m| m.port_d = 0x7F).unwrap().0;
    assert_eq!(one, "48\n");
    for bad in ["print(kempston(2))", "print(kempston(0, 1))"] {
        assert!(crate::compile_for(bad, None, true, &root()).is_err(), "{bad}");
    }
}

/// A composed sprite is one picture in every direction and size, its top left
/// corner at x, y. The parts as they are sent to the VDP, drawn here with the
/// rule of rt_spr_make; through both compilers.
#[test]
fn composite_sprites() {
    let sh = SelfHost::new();
    for case in 0..10usize {
        let (mx, my, rot, scale) = (case & 1 != 0, case & 2 != 0, case & 4 != 0, if case > 7 { case - 7 } else { 0 });
        let src = format!(
            "layer2_mode(L2_320)\nsprite[2].compose(3, 2)\nsprite[2].mirror_x = {mx}\nsprite[2].mirror_y = {my}\nsprite[2].rotate = {rot}\nsprite[2].scale = {scale}\nsprite[2].position(60, 230)\nsprite[2].show(4)\nfor i = 2, 7 do\n    spg_send(2, byte(i))\n    print(spg_part.x, spg_part.y, spg_part.pattern, spg_part.mirror_x, spg_part.mirror_y, spg_part.rotate, spg_part.scale, spg_part.visible)\nend\nprint(sprite[2].x, sprite[7].cols)\n"
        );
        let (out, m) = run_with("compose", &src, |_| {}).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[6], "60 0", "{out}");
        let (w, h) = if rot { (32, 48) } else { (48, 32) };
        let mut got = HashMap::new();
        for (n, l) in lines[..6].iter().enumerate() {
            let f: Vec<&str> = l.split(' ').collect();
            let num = |k: usize| f[k].parse::<usize>().unwrap();
            assert_eq!((num(6), f[7]), (scale, "true"));
            // the VDP has exactly these places (VDU 23,27,13,x;y;)
            let pos = [23, 27, 13, num(0) as u8, (num(0) >> 8) as u8, num(1) as u8, (num(1) >> 8) as u8];
            assert!(m.vdp.stream.windows(7).any(|w| w == pos), "case {case}: part {n} at {l}");
            let p = num(2) - 4;
            for sy in 0..16 << scale {
                for sx in 0..16 << scale {
                    let (mut u, mut v) = (sx >> scale, sy >> scale);
                    if f[3] == "true" {
                        u = 15 - u;
                    }
                    if f[4] == "true" {
                        v = 15 - v;
                    }
                    if f[5] == "true" {
                        (u, v) = (v, 15 - u);
                    }
                    let old = got.insert((num(0) + sx, num(1) + sy), (p % 3 * 16 + u, p / 3 * 16 + v));
                    assert!(old.is_none(), "case {case}: two parts at one place");
                }
            }
        }
        for sy in 0..h << scale {
            for sx in 0..w << scale {
                let (mut u, mut v) = (sx >> scale, sy >> scale);
                if mx {
                    u = w - 1 - u;
                }
                if my {
                    v = h - 1 - v;
                }
                if rot {
                    (u, v) = (v, 31 - u);
                }
                assert_eq!(got.get(&(60 + sx, 230 + sy)), Some(&(u, v)), "case {case}: {sx}, {sy}");
            }
        }
        if case % 3 == 0 {
            assert_eq!(run_asm(&sh.compile(&src).unwrap()), out, "case {case}: self-hosted");
        }
    }
}

#[test]
fn composite_sprite_parts() {
    let src = r#"
layer2_mode(L2_320)
sprite[1].position(500, 100)        -- 12 pixels off the left edge
sprite[1].show(4)
sprite[2].attach(-16, 8, 1)
sprite[3].attach(16, 8, 1)
sprite[4].position(200, 40)
sprite[4].show(5)
sprite[10].compose(2, 3)
sprite[10].position(50, 50)
sprite[10].show(0)
sprite[20].position(81, 97)
sprite[20].show(0)
print(sprite[10].overlaps(sprite[20]), sprite[20].overlaps(sprite[10]), sprite[11].overlaps(sprite[20]))
sprite[10].rotate = true
sprite[10].update()
print(sprite[10].overlaps(sprite[20]))
sprite[10].hide()
spg_send(10, 11)
print(spg_part.visible)
spg_send(1, 2)
print(sword(spg_part.x), spg_part.y, spg_part.pattern)
spg_send(1, 3)
print(sword(spg_part.x), spg_part.y, spg_part.pattern)
print(sprite_collision())
sprite[11].compose(1, 1)
sprite[11].position(7, 9)
print(sprite[11].cols, sprite[126].cols)
sprite[126].compose(3, 3)
print(sprite[127].cols)
"#;
    let want = "true true false\nfalse\nfalse\n-28 108 5\n4 108 5\nfalse\n1 1\n0\n";
    assert_eq!(run_with("attach", src, |_| {}).unwrap().0, want);
    assert_eq!(run_asm(&SelfHost::new().compile(src).unwrap()), want);
}
