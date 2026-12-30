//! lz80nc — LZ80N compiler.
//!
//! Usage: lz80nc <input.lz80n> [-o out.bin] [-S] [--sym]

mod asm;
mod assets;
mod ast;
mod codegen;
mod compress;
mod diag;
mod helpfiles;
mod helptext;
mod include;
mod lexer;
mod parser;
mod peephole;
mod prelude;
mod pt3;
mod runtime;
mod runtime_agon;

use std::path::{Path, PathBuf};
use std::process::ExitCode;


/// Compile a program for the Agon: its assembly (a MOS executable when
/// assembled). `main`: the path of the main source file (so
/// including it again is recognised); errors in included files carry their
/// file name.
pub fn compile_for(src: &str, main: Option<&Path>, optimize: bool, base_dir: &Path) -> Result<String, Vec<diag::Diag>> {
    let sources = include::expand(src, main, base_dir).map_err(|d| vec![d])?;
    let files = sources.files.clone();
    let name_files = |errs: Vec<diag::Diag>| -> Vec<diag::Diag> {
        errs.into_iter()
            .map(|mut d| {
                if d.pos.file > 0 && d.file.is_none() {
                    d.file = files.get(d.pos.file as usize).map(|p| p.display().to_string());
                }
                d
            })
            .collect()
    };
    let references = prelude::references(&sources.tokens);
    let mut prog = parser::parse(sources.tokens).map_err(|d| name_files(vec![d]))?;
    let references = references.without_own(&prog);
    let names = &references.names;
    let reserved = library_name_errors(&prog);
    if !reserved.is_empty() {
        return Err(name_files(reserved));
    }
    let sound_agon = prelude::sound_agon();
    let graphics = parser::parse(lexer::lex(prelude::LAYER2_AGON).expect("prelude lexes")).expect("prelude parses");
    for (used, lib_src, name) in [
        (prelude::uses_module(names, "sound"), sound_agon.as_str(), "sound"),
        (prelude::uses_module(names, "copper"), "", "copper"),
        (prelude::uses_module(names, "file"), prelude::FILE_AGON, "file"),
        (prelude::uses_module(names, "palette"), prelude::PALETTE_AGON, "palette"),
        (prelude::uses_layer2(names), prelude::LAYER2_AGON, "layer2"),
        (prelude::uses_sprites(names), prelude::SPRITES_AGON, "sprites"),
    ] {
        if used && !prelude::AGON_MODULES.contains(&name) {
            return Err(vec![diag::Diag::new(
                diag::Pos::default(),
                format!("the {name} module is not available on the Agon (yet)"),
            )]);
        }
        if used || !references.assembly.is_empty() {
            let toks = lexer::lex(lib_src).expect("prelude lexes");
            let lib = parser::parse(toks).expect("prelude parses");
            if used || prelude::uses_assembly(&lib, &references.assembly) {
                // (the sprite module needs the graphics module's VDP code)
                if name == "sprites" && !used && !prelude::uses_assembly(&graphics, &references.assembly) && !prelude::uses_layer2(names) {
                    prog.items.splice(0..0, graphics.items.clone());
                }
                prog.items.splice(0..0, lib.items);
            }
        }
    }
    let opts = codegen::Options {
        optimize,
        base_dir: base_dir.to_path_buf(),
        file_dirs: sources.dirs,
    };
    let out = codegen::compile(&prog, &opts).map_err(name_files)?;
    Ok(out.asm)
}

/// Declarations in the user's program that take a standard library name.
fn library_name_errors(prog: &ast::Program) -> Vec<diag::Diag> {
    use ast::{Item, Stmt, StmtKind};
    fn check(name: &str, pos: diag::Pos, out: &mut Vec<diag::Diag>) {
        if let Some(m) = prelude::library_module(name) {
            out.push(diag::Diag::new(pos, format!("`{name}` is a reserved name (standard library: {m} module)")));
        }
    }
    fn stmts(list: &[Stmt], out: &mut Vec<diag::Diag>) {
        for s in list {
            match &s.kind {
                StmtKind::VarDecl { name, .. } | StmtKind::Asset { name, .. } => check(name, s.pos, out),
                StmtKind::For { var, body, .. } => {
                    check(var, s.pos, out);
                    stmts(body, out);
                }
                StmtKind::While { body, .. } => stmts(body, out),
                StmtKind::Far(inner, _) => stmts(std::slice::from_ref(inner), out),
                StmtKind::If { arms, otherwise } => {
                    for (_, b) in arms {
                        stmts(b, out);
                    }
                    if let Some(b) = otherwise {
                        stmts(b, out);
                    }
                }
                _ => {}
            }
        }
    }
    fn func(f: &ast::Func, is_method: bool, out: &mut Vec<diag::Diag>) {
        if !is_method {
            check(&f.name, f.pos, out);
        }
        for (p, _) in &f.params {
            check(p, f.pos, out);
        }
        stmts(&f.body, out);
    }
    let mut out = Vec::new();
    for item in &prog.items {
        match item {
            Item::Func(f) => func(f, false, &mut out),
            Item::Interrupt(_, body, _) => stmts(body, &mut out),
            Item::Struct(sd) => {
                check(&sd.name, sd.pos, &mut out);
                for m in &sd.methods {
                    func(m, true, &mut out);
                }
            }
            Item::Stmt(s) => stmts(std::slice::from_ref(s), &mut out),
        }
    }
    out
}

/// The sources of the self-hosted compiler (selfhost/), built into lz80nc.
pub const SELFHOST_SOURCES: &[(&str, &str)] = &[
    ("lexer.lz80n", include_str!("../../selfhost/lexer.lz80n")),
    ("parser_core.lz80n", include_str!("../../selfhost/parser_core.lz80n")),
    ("parser.lz80n", include_str!("../../selfhost/parser.lz80n")),
    ("codegen.lz80n", include_str!("../../selfhost/codegen.lz80n")),
    ("asm.lz80n", include_str!("../../selfhost/asm.lz80n")),
    ("asset_info.lz80n", include_str!("../../selfhost/asset_info.lz80n")),
    ("buildlog.lz80n", include_str!("../../selfhost/buildlog.lz80n")),
    ("assets.lz80n", include_str!("../../selfhost/assets.lz80n")),
    ("ide.lz80n", include_str!("../../selfhost/ide.lz80n")),
    ("project.lz80n", include_str!("../../selfhost/project.lz80n")),
    ("complete.lz80n", include_str!("../../selfhost/complete.lz80n")),
];

/// The standard modules, lexed: the self-hosted lexer copies their
/// records instead of lexing them (a word: the number of tokens, then the
/// records of selfhost/lexer.lz80n without the T_EOF; lines of file 0).
fn module_tokens(files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    let mut toks = vec![];
    for (name, data) in files {
        if let Some(stem) = name.strip_suffix(".lz80n") {
            let mut rec = token_records(&String::from_utf8_lossy(data));
            // (without the T_EOF record)
            assert_eq!(rec[rec.len() - 5], 66, "{name} lexes");
            rec.truncate(rec.len() - 5);
            // (counted as the lexer counts them: `asm`, its body and `end` are one)
            let lexed = crate::lexer::lex_partial(&String::from_utf8_lossy(data)).0;
            let bodies = lexed.iter().filter(|t| matches!(t.tok, crate::lexer::Tok::AsmBody(_))).count();
            let n = lexed.len() - 1 - 2 * bodies;
            let mut out = (n as u16).to_le_bytes().to_vec();
            out.extend(rec);
            toks.push((format!("{stem}.tok"), out));
        }
    }
    toks
}

/// The core of the Agon runtime assembled once (it is the same at $040000
/// in every program): its bytes, and `lib/rt_core.asm` that takes them in
/// with the addresses of its names.
pub fn runtime_core() -> (Vec<u8>, String) {
    use runtime_agon as rt;
    // the program's names the link table uses: any value will do here
    let dummies = ["__main", "__stack_top", "rt_irq_restore", "rt_spr_hook", "rt_snd_hook"];
    let mut src = format!("    DEVICE AGON\n    ORG $040000\n{}{}", rt::core(), rt::LINK);
    for d in dummies {
        src.push_str(&format!("{d}:\n"));
    }
    src.push_str("RT_L2_DBL equ 0\nrt_tsh_chars equ 0\n");
    let out = asm::assemble(&src, Path::new(".")).unwrap_or_else(|e| panic!("the runtime core: {}", e[0]));
    let link = out.symbols["rt_link"];
    let bin = out.bin.expect("no MOS executable")[..(link - 0x040000) as usize].to_vec();
    let mut names: Vec<(&String, &i64)> = out
        .symbols
        .iter()
        .filter(|(n, _)| {
            !n.contains('.')
                && !n.starts_with("rt_lk_")
                && *n != "rt_link"
                && *n != "RT_L2_DBL"
                && *n != "rt_tsh_chars"
                && !dummies.contains(&n.as_str())
        })
        .collect();
    names.sort();
    let mut text = String::from("; the runtime's core, assembled by lz80nc (runtime_agon.rs core())\n    INCBIN \"lib/rt_core.bin\"\n");
    for (n, v) in names {
        text.push_str(&format!("{n} equ {v}\n"));
    }
    text.push_str(&format!("    ASSERT $ == {link}, \"lib/rt_core.bin does not match lib/rt_core.asm\"\n"));
    (bin, text)
}

/// A standard module's text for the Agon's compiler: its `asm` blocks
/// without comments, empty lines and indentation (one space before an
/// instruction). Their text goes into the parser's 16000 bytes of names
/// and texts, with the program's; the code is the same.
pub fn lib_text_agon(src: &str) -> Vec<u8> {
    let mut out = String::new();
    let mut in_asm = false;
    for line in src.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let t = body.trim();
        if !in_asm {
            out.push_str(line);
            if t == "asm" {
                in_asm = true;
            }
            continue;
        }
        if t == "end" {
            in_asm = false;
            out.push_str(line);
            continue;
        }
        // the comment: a `;` outside quotes
        let mut code = String::new();
        let mut quote: Option<char> = None;
        for ch in body.chars() {
            match quote {
                Some(q) => {
                    if ch == q {
                        quote = None;
                    }
                }
                None if ch == ';' => break,
                None if ch == '"' || ch == '\'' => quote = Some(ch),
                None => {}
            }
            code.push(ch);
        }
        let c = code.trim();
        if c.is_empty() {
            continue;
        }
        if body.starts_with([' ', '\t']) {
            out.push(' ');
        }
        out.push_str(c);
        out.push('\n');
    }
    out.into_bytes()
}

/// The SD card files of the self-hosted compiler on the Agon: the runtime
/// texts (runtime_agon.rs, assembled with every program), the Agon versions
/// of the modules.
pub fn selfhost_support_files_agon() -> Vec<(String, Vec<u8>)> {
    use runtime_agon as rt;
    let text = |s: &str| s.as_bytes().to_vec();
    let (core_bin, core_asm) = runtime_core();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("lib/rt_core.bin".into(), core_bin),
        ("lib/rt_core.asm".into(), core_asm.into_bytes()),
        ("lib/rt_link.asm".into(), text(rt::LINK)),
        ("lib/rt_spr.asm".into(), text(rt::SPR)),
        ("lib/rt_img.asm".into(), text(rt::IMG)),
        ("lib/rt_snd.asm".into(), text(rt::SND)),
        ("lib/rt_smp.asm".into(), text(rt::SMP)),
        ("lib/rt_smpd.asm".into(), text(rt::SMP_DATA)),
        ("lib/rt_irq.asm".into(), text(rt::IRQ)),
        ("lib/rt_rec.asm".into(), text(rt::RECURSION)),
        ("lib/rt_long.asm".into(), runtime::long().into_bytes()),
        ("lib/rt_notes.asm".into(), codegen::notes_asm().into_bytes()),
        ("lib/rt_trig.asm".into(), codegen::trig_asm().into_bytes()),
        ("lib/rt_tsh.asm".into(), text(rt::TSH_DATA)),
        ("lib/rt_tshn.asm".into(), text(rt::TSH_NONE)),
        ("lib/rt_sprd.asm".into(), text(rt::SPR_DATA)),
        ("lib/rt_sndd.asm".into(), text(rt::SND_DATA)),
        ("lib/rt_imgd.asm".into(), text(rt::IMG_DATA)),
        (
            "lib/rt_stack.asm".into(),
            format!(
                "__stack_bottom:\n    ds {}\n__stack_top:\n    ASSERT __stack_top <= $050000, \"the data (variables, arrays, strings) and the stack do not fit in the 64K data segment\"\n",
                rt::STACK_SIZE
            )
            .into_bytes(),
        ),
        ("lib/lib_file.lz80n".into(), lib_text_agon(prelude::FILE_AGON)),
        ("lib/lib_layer2.lz80n".into(), lib_text_agon(prelude::LAYER2_AGON)),
        ("lib/lib_palette.lz80n".into(), lib_text_agon(prelude::PALETTE_AGON)),
        ("lib/lib_sprites.lz80n".into(), lib_text_agon(prelude::SPRITES_AGON)),
        ("lib/lib_sound.lz80n".into(), lib_text_agon(&prelude::sound_agon())),
        ("lib/lib_consts.lz80n".into(), {
            let mut c = String::from("-- the built-in constants (compiler/src/codegen.rs)\n");
            for (n, v) in codegen::builtin_consts() {
                c.push_str(&format!("const {n} = {v}\n"));
            }
            c.into_bytes()
        }),
        ("expand.on".into(), b"1".to_vec()),
    ];
    files.extend(module_tokens(&files));
    files
}

/// The Rust lexer's tokens in the record format of selfhost/lexer.lz80n.
pub fn token_records(src: &str) -> Vec<u8> {
    use crate::lexer::Tok::*;
    let mut out = vec![];
    let head = |out: &mut Vec<u8>, kind: u8, line: u32, col: u32| {
        out.push(kind);
        out.extend((line as u16).to_le_bytes());
        out.extend((col as u16).to_le_bytes());
    };
    let text = |out: &mut Vec<u8>, s: &[u8]| {
        out.extend((s.len() as u16).to_le_bytes());
        out.extend(s);
    };
    let (toks, err) = crate::lexer::lex_partial(src);
    for t in &toks {
        let kind: u8 = match &t.tok {
            Ident(_) => 0, Int(_) => 1, DotDot => 2, Fixed(_) => 3, Str(_) => 4, AsmBody(_) => 5,
            And => 6, Or => 7, Not => 8, If => 9, Then => 10, Elseif => 11, Else => 12, End => 13,
            While => 14, Do => 15, For => 16, Function => 17, Return => 18, Break => 19, Const => 20,
            Var => 21, True => 22, False => 23, Asm => 24, Struct => 25, Class => 26, Asset => 27,
            Interrupt => 28, Far => 29, Include => 30,
            Plus => 31, Minus => 32, Star => 33, Slash => 34, Percent => 35, Amp => 36, Pipe => 37,
            Tilde => 38, Shl => 39, Shr => 40, EqEq => 41, NotEq => 42, Lt => 43, Le => 44, Gt => 45,
            Ge => 46, Assign => 47, PlusEq => 48, MinusEq => 49, StarEq => 50, AmpEq => 51,
            PipeEq => 52, SlashEq => 53, PercentEq => 54, ShlEq => 55, ShrEq => 56,
            LParen => 57, RParen => 58, LBracket => 59, RBracket => 60, LBrace => 61, RBrace => 62,
            Comma => 63, Dot => 64, Arrow => 65, Eof => 66,
        };
        head(&mut out, kind, t.pos.line, t.pos.col);
        match &t.tok {
            Ident(s) | AsmBody(s) => text(&mut out, s.as_bytes()),
            Str(s) => text(&mut out, &s.chars().map(|c| c as u32 as u8).collect::<Vec<_>>()),
            Int(v) | Fixed(v) => out.extend((*v as u32).to_le_bytes()),
            _ => {}
        }
    }
    if let Some(e) = err {
        head(&mut out, 255, e.pos.line, e.pos.col);
        let m = e.msg.as_bytes();
        text(&mut out, &m[..m.len().min(64)]);
    }
    out
}

/// A program built for the SD card: (file name, MOS executable, symbols).
pub type Built = (String, Vec<u8>, std::collections::HashMap<String, i64>);

/// The files of the IDE's language help (`lib/help/`).
fn ide_help() -> Vec<(String, String)> {
    helpfiles::help_files(&helptext::for_the_agon(include_str!("../../docs/manual-en.md")))
}

/// The self-hosted compiler (`--export-selfhost DIR`): the stages as MOS
/// executables, the runtime texts, the modules, the sources, `chain.on`
/// (each stage starts the next).
pub fn export_selfhost_agon(dir: &Path) -> Result<Vec<Built>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let write = |name: &str, data: &[u8]| {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))
    };
    for (name, data) in selfhost_support_files_agon() {
        write(&name, &data)?;
    }
    for (name, src) in SELFHOST_SOURCES {
        write(&format!("src/{name}"), src.as_bytes())?;
    }
    write("chain.on", b"1")?;
    for (name, text) in ide_help() {
        write(&format!("lib/help/{name}"), text.as_bytes())?;
    }
    write("lib/version.txt", format!("{}\n", env!("CARGO_PKG_VERSION")).as_bytes())?;
    let mut built = vec![];
    for stage in ["lexer", "codegen", "assets", "asm", "ide"] {
        let file = format!("{stage}.lz80n");
        let src = SELFHOST_SOURCES.iter().find(|(n, _)| *n == file).unwrap().1;
        let bin_name = format!("{stage}.bin");
        let src_dir = dir.join("src");
        let asm = compile_for(src, Some(&src_dir.join(&file)), true, &src_dir)
            .map_err(|errs| errs.iter().map(|d| format!("{file}:{d}")).collect::<Vec<_>>().join("\n"))?;
        let out = asm::assemble(&asm, dir).map_err(|e| format!("{file}: {}", e[0]))?;
        let bin = out.bin.ok_or("no DEVICE AGON image")?;
        write(&bin_name, &bin)?;
        built.push((bin_name, bin, out.symbols));
    }
    write("README.txt", SELFHOST_README.as_bytes())?;
    Ok(built)
}

const SELFHOST_README: &str = "LZ80N: the self-hosted compiler for the Agon\r\n\
\r\n\
Copy this folder to the SD card, go into it (cd) and start the IDE:\r\n\
\r\n\
  load ide.bin\r\n\
  run\r\n\
\r\n\
Build -> Compile runs the stages one after the other: lexer.bin ->\r\n\
tokens.bin, then (when the program has assets) assets.bin -> a_*.bin, then\r\n\
codegen.bin -> out.asm, then asm.bin -> the program (christmas.lz80n ->\r\nchristmas.bin, next to it; out.bin without the IDE), and back to the IDE.\r\n\
Errors: codegen.err, assets.err, asm.err; build.log: the times.\r\n\
Without the IDE: write the program to in.lz80n, then load lexer.bin and run.\r\n";

/// Assemble with the built-in assembler and write the MOS executable (and `.sym`).
fn assemble_builtin(asm: &str, asm_path: &Path, nex: &Path, base_dir: &Path, sym: bool) -> ExitCode {
    let out = match asm::assemble(asm, base_dir) {
        Ok(o) => o,
        Err(errs) => {
            for e in &errs {
                eprintln!("{}:{e}", asm_path.display());
            }
            eprintln!("{} assembler error(s)", errs.len());
            return ExitCode::FAILURE;
        }
    };
    let Some(bytes) = &out.bin else {
        eprintln!("{}: no DEVICE AGON in the assembly", asm_path.display());
        return ExitCode::FAILURE;
    };
    if let Err(e) = std::fs::write(nex, bytes) {
        eprintln!("{}: {e}", nex.display());
        return ExitCode::FAILURE;
    }
    if sym {
        let p = nex.with_extension("sym");
        if let Err(e) = std::fs::write(&p, out.sym_file()) {
            eprintln!("{}: {e}", p.display());
            return ExitCode::FAILURE;
        }
        println!("wrote {}", p.display());
    }
    println!("wrote {}", nex.display());
    ExitCode::SUCCESS
}

const USAGE: &str = "usage: lz80nc <input.lz80n> [-o out.bin] [-S] [-O0] [--sym]
       lz80nc --export-selfhost DIR
       lz80nc --help | --version";

const HELP: &str = "lz80nc — the LZ80N compiler: a Lua-like language for the Agon Light /
Console8 (eZ80 ADL code, a MOS executable)

usage:
  lz80nc <input.lz80n> [options]
  lz80nc --help | -h
  lz80nc --version | -V

options:
  -o FILE           the MOS executable to write (default: the input with a .bin
                    extension); the assembly (.asm) goes next to it
  -S                stop after writing the assembly (.asm)
  -O0               no peephole optimisation of the generated assembly
  --sym             also write a symbol file (.sym)
  --export-selfhost DIR
                    write the self-hosted compiler and IDE (lexer.bin,
                    codegen.bin, asm.bin, ide.bin, runtime files, sources) into DIR

An input file ending in .asm is assembled as it is (DEVICE AGON).

`include` and `asset` paths (.png .bmp ...) are relative to the source file that
names them.

exit status: 0 = built, 1 = compile error (FILE:LINE:COL: error: message on stderr)
             or the assembler failed, 2 = bad usage";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if args.len() == 0 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let mut input = None;
    let mut output = None;
    let mut asm_only = false;
    let mut optimize = true;
    let mut sym = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "-o" => {
                let Some(v) = args.next() else {
                    eprintln!("`-o` needs a file name\n{USAGE}");
                    return ExitCode::from(2);
                };
                output = Some(PathBuf::from(v));
            }
            "--export-selfhost" => {
                let Some(dir) = args.next() else {
                    eprintln!("`--export-selfhost` needs a directory\n{USAGE}");
                    return ExitCode::from(2);
                };
                return match export_selfhost_agon(Path::new(&dir)) {
                    Ok(built) => {
                        for (name, bin, _) in &built {
                            println!("wrote {}/{name} ({} bytes)", dir, bin.len());
                        }
                        println!("the self-hosted compiler is in {dir}: see README.txt there");
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                };
            }
            "-S" => asm_only = true,
            // (the only target: accepted for old build scripts)
            "--target" => match args.next().as_deref() {
                Some("agon") => {}
                v => {
                    eprintln!("lz80nc builds for the Agon only (`--target agon`), not {v:?}\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "-O0" => optimize = false,
            "--sym" => sym = true,
            "-V" | "--version" => {
                println!("lz80nc {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with('-') && a.len() > 1 => {
                eprintln!("unknown option `{a}`\n{USAGE}");
                return ExitCode::from(2);
            }
            _ if input.is_none() => input = Some(PathBuf::from(a)),
            _ => {
                eprintln!("unexpected argument `{a}` (one input file)\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(input) = input else {
        eprintln!("no input file\n{USAGE}");
        return ExitCode::from(2);
    };
    let src = match std::fs::read_to_string(&input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}: {e}", input.display());
            return ExitCode::FAILURE;
        }
    };
    let bin = output.unwrap_or_else(|| input.with_extension("bin"));
    let base_dir = input.parent().map(Path::to_path_buf).unwrap_or_default();
    // an assembly source: assemble it as it is
    if input.extension().is_some_and(|e| e.eq_ignore_ascii_case("asm")) {
        return assemble_builtin(&src, &input, &bin, &base_dir, sym);
    }
    let asm_path = bin.with_extension("asm");
    let asm = match compile_for(&src, Some(&input), optimize, &base_dir) {
        Ok(a) => a,
        Err(errs) => {
            for d in &errs {
                match &d.file {
                    Some(f) => eprintln!("{f}:{d}"),
                    None => eprintln!("{}:{d}", input.display()),
                }
            }
            eprintln!("{} error(s)", errs.len());
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::write(&asm_path, &asm) {
        eprintln!("{}: {e}", asm_path.display());
        return ExitCode::FAILURE;
    }
    println!("wrote {}", asm_path.display());
    if asm_only {
        return ExitCode::SUCCESS;
    }
    assemble_builtin(&asm, &asm_path, &bin, &base_dir, sym)
}

#[cfg(test)]
mod tests_build;

#[cfg(test)]
mod agon_emu;

#[cfg(test)]
mod tests_ez80;

#[cfg(test)]
mod tests_lang;
#[cfg(test)]
mod tests_selfhost;
#[cfg(test)]
mod tests_ide;
#[cfg(test)]
mod tests_ac;
