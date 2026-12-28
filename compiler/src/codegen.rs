//! Type checking + eZ80 ADL code generation for the Agon (the assembly of
//! the built-in assembler, `asm`).
//!
//! Code model (see docs/spec.md):
//! * 8-bit values are computed in `A`, 16-bit values in `HL`.
//! * Binary operators: right operand in `B` (8-bit) or `DE` (16-bit).
//! * Functions use static frames: parameters and locals live at fixed
//!   addresses, arguments are stored there by the caller. Recursion works
//!   by saving the caller's frame on the stack around each call that can
//!   come back to the caller (same cycle of the call graph); other calls
//!   cost nothing extra (see `expand_recursion`).
//! * No value is kept in a register across statements, so inline `asm`
//!   blocks may clobber every register except `SP` (and `I`/interrupt mode).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use crate::ast::*;
use crate::diag::{Diag, Pos};
use crate::peephole;
use crate::runtime;

type R<T> = Result<T, Diag>;

/// Storage layout of a value: primitive or struct (index into `structs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lay {
    Prim(Ty),
    Struct(usize),
    /// `string`: length byte + up to STR_CAP characters, copied by value
    Str,
}

/// Maximum string length (characters).
const STR_CAP: usize = 64;
const STR_SIZE: u32 = STR_CAP as u32 + 1;

/// A storage object: a value of layout `lay`, or an array of `len` of them.
/// `sub` holds the inner dimensions of a multi-dimensional array (0 = none):
/// `byte m[4][5][6]` is `len 4, sub [5, 6, 0]`, and `m[i]` is `len 5, sub [6, 0, 0]`.
#[derive(Debug, Clone, Copy)]
struct Obj {
    lay: Lay,
    len: Option<u32>,
    sub: [u32; 3],
}

impl Obj {
    fn new(lay: Lay, len: Option<u32>) -> Obj {
        Obj { lay, len, sub: [0; 3] }
    }

    /// Number of elements of `lay` in one step of the outermost index.
    fn inner(&self) -> u32 {
        self.sub.iter().filter(|&&d| d > 0).product()
    }

    /// Total number of `lay` elements (all dimensions), None for a scalar.
    fn total(&self) -> Option<u32> {
        self.len.map(|n| n * self.inner())
    }
}

#[derive(Debug, Clone)]
enum Sym {
    /// `by_ref`: the label holds the *address* of the object (struct params, `self`).
    Var { obj: Obj, label: String, by_ref: bool },
    Const(i64),
    /// fixed point constant (raw 16.16; `fixed` uses it rounded to 8.8)
    FConst(i64),
    /// string constant
    SConst(String),
    /// Embedded data; `patterns` is set for sprite pattern assets.
    Asset { label: String, patterns: Option<u32>, image: Option<(u32, u32)> },
    /// `far` array of `lay` (a number or a struct); `page` indexes `agon_far_arrays`.
    Far { lay: Lay, len: u32, sub: [u32; 3], page: u32 },
}

#[derive(Debug, Clone)]
struct FieldDef {
    name: String,
    obj: Obj,
    offset: u32,
    init: Option<i64>,
}

#[derive(Debug, Clone)]
struct StructDef {
    name: String,
    fields: Vec<FieldDef>,
    size: u32,
    /// method name -> function key ("Type.method"); inherited ones included
    methods: HashMap<String, String>,
    /// `extends`
    parent: Option<usize>,
}

/// Where an object lives after `place()`.
enum Place {
    /// A link-time constant address expression.
    Static(String),
    /// Address computed into HL.
    Dyn,
}

#[derive(Debug, Clone)]
struct FnSig {
    label: String,
    /// (name, layout, slot); struct parameters hold an address.
    params: Vec<(String, Lay, String)>,
    ret: Option<Ty>,
    /// `-> string`: label of the static return buffer
    ret_str: Option<String>,
    /// `-> Struct`: (struct id, label of the static return buffer)
    ret_struct: Option<(usize, String)>,
}

/// Right-hand operand of a binary operation after `gen_operands`.
#[derive(Clone, Copy)]
enum Rhs {
    /// In `B` (8-bit) or `DE` (16-bit).
    Reg,
    /// Immediate, already masked to the operand width.
    Imm(i64),
}

#[derive(Default)]
pub struct Options {
    pub optimize: bool,
    /// Directory that relative asset paths are resolved against.
    pub base_dir: std::path::PathBuf,
    /// Directory of every source file (by `Pos::file`) for relative paths.
    pub file_dirs: Vec<std::path::PathBuf>,
}

pub struct Output {
    pub asm: String,
}

pub fn compile(prog: &Program, opts: &Options) -> Result<Output, Vec<Diag>> {
    // no banking: ADL code can be anywhere in the 512K RAM
    let mut g = Gen::default();
    g.run(prog, opts);
    if !g.errors.is_empty() {
        return Err(g.errors);
    }
    g.expand_recursion();
    g.drop_dead_functions(prog);
    Ok(Output { asm: g.finish_agon(opts) })
}

#[derive(Default)]
struct Gen {
    /// move big statements of the main program into hidden functions
    outline: bool,
    outlined: u32,
    /// note period table needed
    uses_notes: bool,
    /// length-prefixed string literals: text -> label
    pstrings: HashMap<String, String>,
    /// string temporaries: next index in the current statement, allocated labels
    str_tmp: u32,
    str_tmps: HashSet<String>,
    /// return buffer of the function being compiled (`-> string`)
    cur_ret_str: Option<String>,
    cur_ret_struct: Option<usize>,
    /// structs whose default image (`sd_Name`) is in the data
    struct_images: HashSet<usize>,
    /// sin/cos/atan2 tables needed
    uses_trig: bool,
    /// Interrupt handlers: (raster line or None = frame, label, key)
    irqs: Vec<(Option<u16>, String, String)>,
    code: String,
    data: String,
    n: u32,
    globals: HashMap<String, Sym>,
    funcs: HashMap<String, FnSig>,
    scopes: Vec<HashMap<String, Sym>>,
    cur_fn: String,
    cur_ret: Option<Option<Ty>>, // None = main program
    loop_exits: Vec<String>,
    calls: HashMap<String, (Pos, HashSet<String>)>,
    errors: Vec<Diag>,
    strings: HashMap<String, String>,
    structs: Vec<StructDef>,
    struct_ids: HashMap<String, usize>,
    assets: Vec<(String, Vec<u8>)>,
    /// Pictures: (label, image, first 8K block).
    /// Agon: data kept above the 64K data segment (label, bytes), such as
    /// pictures (RGBA2222, uploaded to the VDP on first use)
    agon_far: Vec<(String, Vec<u8>)>,
    /// Agon: `far` arrays without data (label, bytes, noinit), after the program
    agon_bss: Vec<(String, usize, bool)>,
    /// Agon: the label of every `far` array (Sym::Far's `page` is the index)
    agon_far_arrays: Vec<String>,
    /// The labels of the sample assets (`.wav`).
    samples: Vec<String>,
    /// The labels of the music assets (`.pt3`).
    music: Vec<String>,
    /// Contents of the 8K blocks after the code (pictures, far arrays): (block, bytes, note).
    far_pages: Vec<(u32, Vec<u8>, String)>,
    /// pages of `far noinit` arrays: not cleared at startup
    noinit_pages: std::collections::HashSet<u32>,
    /// Compiled functions, kept apart: (key, label, code).
    fn_chunks: Vec<(String, String, String)>,
    base_dir: std::path::PathBuf,
    file_dirs: Vec<std::path::PathBuf>,
    /// Static frame of the function being compiled: (label, bytes).
    frame_slots: Option<Vec<(String, u32)>>,
    /// Static frame of every function (parameters, locals, temporaries).
    frames: HashMap<String, Vec<(String, u32)>>,
    /// Some call is recursive: the stack overflow handler is needed.
    uses_recursion: bool,
    /// `long` / `fixed16` arithmetic: the 32-bit runtime is needed.
    uses_long: bool,
}


const INTRINSICS: &[&str] = &[
    "print", "write", "vsync", "border", "sprite_load", "sprite_picture", "memory", "nextreg", "port",
    "plot", "point", "hline", "layer2_clear", "layer2_flip", "layer2_mode", "layer2_width", "layer2_height", "dma_copy", "dma_fill", "addr", "key", "kempston", "frames", "cls", "at", "ink",
    "cpu_speed", "random", "seed", "pause", "any_key", "wait_key",
    "abs", "min", "max", "clamp", "sqrt", "sin", "cos", "atan2", "round",
    "len", "sub", "find", "val", "asc", "chr", "str", "upper", "lower",
    "ay_write", "note_period", "draw_image", "draw_image_part", "image_width", "image_height",
    "sample_play", "sample_loop", "sample_stop", "sample_playing",
    "music_play", "music_once", "music_stop", "music_playing",
];

/// The trigonometry routines and their tables (sine, arctangent).
pub(crate) fn trig_asm() -> String {
    let mut out = String::from(runtime::TRIG);
    out.push_str("rt_sin_tab:\n");
    for chunk in (0..256).collect::<Vec<_>>().chunks(8) {
        let row: Vec<String> = chunk
            .iter()
            .map(|&i| {
                let v = ((i as f64) * std::f64::consts::PI * 2.0 / 256.0).sin() * 256.0;
                format!("{}", (v.round() as i64) & 0xFFFF)
            })
            .collect();
        out.push_str(&format!("    dw {}\n", row.join(",")));
    }
    out.push_str("rt_atan_tab:\n");
    let row: Vec<String> = (0..=64)
        .map(|i| format!("{}", ((i as f64 / 64.0).atan() * 128.0 / std::f64::consts::PI).round() as i64))
        .collect();
    out.push_str(&format!("    db {}\n", row.join(",")));
    out
}

/// Break long `db` / `dw` / `dd` lines of plain values (strings, array
/// initialisers) into several: the self-hosted assembler reads lines of at
/// most 512 characters.
fn split_data_lines(asm: &str) -> String {
    const VALUES: usize = 32;
    let mut out = String::with_capacity(asm.len() + 256);
    for line in asm.split_inclusive('\n') {
        let text = line.trim_end();
        let directive = ["db ", "dw ", "dd "]
            .iter()
            .filter_map(|d| {
                let i = text.find(d)?;
                // only a label (`name:`) may stand before it
                let before = text[..i].trim();
                (before.is_empty() || before.ends_with(':') && !before.contains([' ', ';'])).then_some(i)
            })
            .min();
        if let Some(i) = directive {
            let values = &text[i + 3..];
            let plain = values.bytes().all(|c| c.is_ascii_alphanumeric() || b",$-+_. ".contains(&c));
            let list: Vec<&str> = values.split(',').collect();
            if plain && list.len() > VALUES {
                for (k, part) in list.chunks(VALUES).enumerate() {
                    out.push_str(if k == 0 { &text[..i] } else { "    " });
                    out.push_str(&text[i..i + 3]);
                    out.push_str(&part.join(","));
                    out.push('\n');
                }
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

/// The note routine and its table of AY tone periods.
pub(crate) fn notes_asm() -> String {
    let mut out = String::from(runtime::NOTES);
    out.push_str("; AY tone periods (1.75 MHz clock), notes 0..107 = C0..B8\nrt_note_tab:\n");
    let per: Vec<String> = (0..108)
        .map(|n| {
            let f = 440.0 * 2f64.powf((n as f64 - 57.0) / 12.0);
            ((1_750_000.0 / (16.0 * f)).round() as i64).min(4095).to_string()
        })
        .collect();
    for c in per.chunks(12) {
        out.push_str(&format!("    dw {}\n", c.join(",")));
    }
    out
}

/// Built-in constants. Key codes are `row * 8 + bit` of a 8 x 5 table of
/// the keys (the runtime maps them to bits of MOS's keyboard map).
pub(crate) fn builtin_consts() -> Vec<(String, i64)> {
    let rows = [
        ["CAPS", "Z", "X", "C", "V"],
        ["A", "S", "D", "F", "G"],
        ["Q", "W", "E", "R", "T"],
        ["1", "2", "3", "4", "5"],
        ["0", "9", "8", "7", "6"],
        ["P", "O", "I", "U", "Y"],
        ["ENTER", "L", "K", "J", "H"],
        ["SPACE", "SYM", "M", "N", "B"],
    ];
    let mut v = Vec::new();
    for (r, keys) in rows.iter().enumerate() {
        for (b, k) in keys.iter().enumerate() {
            v.push((format!("KEY_{k}"), (r * 8 + b) as i64));
        }
    }
    for (n, val) in [("JOY_RIGHT", 1), ("JOY_LEFT", 2), ("JOY_DOWN", 4), ("JOY_UP", 8), ("JOY_FIRE", 16), ("JOY_FIRE2", 32)] {
        v.push((n.to_string(), val));
    }
    let colours = ["BLACK", "BLUE", "RED", "MAGENTA", "GREEN", "CYAN", "YELLOW", "WHITE"];
    for (i, c) in colours.iter().enumerate() {
        v.push((c.to_string(), i as i64));
        v.push((format!("BRIGHT_{c}"), i as i64 + 8));
    }
    for (n, val) in [("MHZ_3", 0), ("MHZ_7", 1), ("MHZ_14", 2), ("MHZ_28", 3), ("NOT_FOUND", 255), ("TARGET_NEXT", 0), ("TARGET_AGON", 1)] {
        v.push((n.to_string(), val));
    }
    v
}

/// Code that saves (`save`) or restores a static frame on the stack.
/// Saving checks for a stack overflow first. Restoring keeps the return
/// value (A, HL) in the shadow registers.
fn frame_code(frame: &[(String, u32)], save: bool) -> String {
    let mut s = String::new();
    let total: u32 = frame.iter().map(|f| if f.1 <= 2 { 2 } else { f.1 }).sum();
    // eZ80 ADL: SPL moves by 3 bytes an entry; SP arithmetic is 24-bit
    // (ld.lil), the copies are 16-bit within the data segment
    if save {
        let _ = writeln!(s, "    ; save the frame for a recursive call");
        let _ = writeln!(s, "    ld.lil hl,-({total}*2+64)\n    add hl,sp\n    ld de,__stack_bottom\n    or a\n    sbc hl,de\n    jp c,rt_stack_overflow");
        for (l, n) in frame {
            match n {
                1 => { let _ = writeln!(s, "    ld a,({l})\n    push af"); }
                2 => { let _ = writeln!(s, "    ld hl,({l})\n    push hl"); }
                _ => {
                    let _ = writeln!(s, "    ld.lil hl,-{n}\n    add hl,sp\n    ld sp,hl\n    ex de,hl\n    ld hl,{l}\n    ld bc,{n}\n    ldir");
                }
            }
        }
    } else {
        let _ = writeln!(s, "    ; restore the frame after a recursive call\n    ex af,af'\n    exx");
        for (l, n) in frame.iter().rev() {
            match n {
                1 => { let _ = writeln!(s, "    pop af\n    ld ({l}),a"); }
                2 => { let _ = writeln!(s, "    pop hl\n    ld ({l}),hl"); }
                _ => {
                    let _ = writeln!(s, "    ld.lil hl,0\n    add hl,sp\n    ld de,{l}\n    ld bc,{n}\n    ldir\n    ld.lil hl,{n}\n    add hl,sp\n    ld sp,hl");
                }
            }
        }
        let _ = writeln!(s, "    exx\n    ex af,af'");
    }
    s
}

fn mask(v: i64, ty: Ty) -> i64 {
    match ty.size() {
        1 => v & 0xFF,
        2 => v & 0xFFFF,
        _ => v & 0xFFFF_FFFF,
    }
}

/// Raw 16.16 -> raw 8.8, rounded to the nearest 1/256.
fn round8(v: i64) -> i64 {
    if v >= 0 { (v + 128) >> 8 } else { -((-v + 128) >> 8) }
}

/// Natural type of a fixed point constant (raw 16.16): `fixed` when it
/// fits in 8.8, else `fixed16`.
fn fixed_kind(raw16: i64) -> Ty {
    if (-32768..=32767).contains(&round8(raw16)) { Ty::Fixed } else { Ty::Fixed16 }
}

fn literal_ty(v: i64) -> Ty {
    if (0..=255).contains(&v) {
        Ty::Byte
    } else if (-128..0).contains(&v) {
        Ty::SByte
    } else if (0..=65535).contains(&v) {
        Ty::Word
    } else if (-32768..0).contains(&v) {
        Ty::SWord
    } else {
        Ty::Long
    }
}

fn join(a: Option<Ty>, b: Option<Ty>) -> Option<Ty> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(Ty::Bool), Some(Ty::Bool)) => Some(Ty::Bool),
        (Some(Ty::Fixed16), _) | (_, Some(Ty::Fixed16)) => Some(Ty::Fixed16),
        (Some(Ty::Fixed), Some(Ty::Long)) | (Some(Ty::Long), Some(Ty::Fixed)) => Some(Ty::Fixed16),
        (Some(Ty::Fixed), _) | (_, Some(Ty::Fixed)) => Some(Ty::Fixed),
        (Some(a), Some(b)) => Some(Ty::int(a.size().max(b.size()), a.signed() || b.signed())),
    }
}

impl Gen {
    // ---------------------------------------------------------------- emit
    fn e(&mut self, s: &str) {
        self.code.push_str("    ");
        self.code.push_str(s);
        self.code.push('\n');
    }
    fn label(&mut self, l: &str) {
        self.code.push_str(l);
        self.code.push_str(":\n");
    }
    fn new_label(&mut self) -> String {
        self.n += 1;
        format!("__L{}", self.n)
    }
    fn comment(&mut self, pos: Pos, what: &str) {
        let _ = writeln!(self.code, "    ; line {}: {}", pos.line, what);
    }

    // ------------------------------------------------------------- symbols
    fn lookup(&self, name: &str) -> Option<Sym> {
        for s in self.scopes.iter().rev() {
            if let Some(v) = s.get(name) {
                return Some(v.clone());
            }
        }
        self.globals.get(name).cloned()
    }

    fn check_new_name(&self, name: &str, pos: Pos) -> R<()> {
        if Ty::from_name(name).is_some()
            || INTRINSICS.contains(&name)
            || self.funcs.contains_key(name)
            || self.struct_ids.contains_key(name)
            || name == "self"
        {
            return Err(Diag::new(pos, format!("`{name}` is a reserved name")));
        }
        if let Some(s) = self.scopes.last() {
            if s.contains_key(name) {
                return Err(Diag::new(pos, format!("`{name}` is already declared in this scope")));
            }
        } else if self.globals.contains_key(name) {
            return Err(Diag::new(pos, format!("global `{name}` is already declared")));
        }
        Ok(())
    }

    /// Evaluate an array size (a positive compile-time constant).
    fn array_len(&self, e: &Option<Expr>) -> R<Option<u32>> {
        let Some(e) = e else { return Ok(None) };
        match self.const_eval(e) {
            Some(n) if (1..=0xFFFF).contains(&n) => Ok(Some(n as u32)),
            Some(n) => Err(Diag::new(e.pos, format!("array size {n} must be 1..65535"))),
            None => Err(Diag::new(e.pos, "array size must be a compile-time constant")),
        }
    }

    /// Dimensions of a declaration: (outer length, inner sizes). `[]` as the
    /// first size takes it from the initializer list.
    fn decl_dims(&self, array: &Option<Expr>, init: &Option<Expr>) -> R<Option<(u32, [u32; 3])>> {
        let Some(a) = array else { return Ok(None) };
        let sizes: Vec<&Expr> = match &a.kind {
            ExprKind::List(v) if v.len() >= 2 => v.iter().collect(),
            _ => vec![a],
        };
        if sizes.len() > 4 {
            return Err(Diag::new(a.pos, "arrays have at most 4 dimensions"));
        }
        let mut sub = [0u32; 3];
        for (k, d) in sizes[1..].iter().enumerate() {
            if matches!(&d.kind, ExprKind::List(v) if v.is_empty()) {
                return Err(Diag::new(d.pos, "only the first size can be `[]`"));
            }
            sub[k] = self.array_len(&Some((*d).clone()))?.unwrap();
        }
        let inner: u32 = sub.iter().filter(|&&d| d > 0).product();
        let first = sizes[0];
        let n = if matches!(&first.kind, ExprKind::List(v) if v.is_empty()) {
            match init {
                Some(Expr { kind: ExprKind::List(items), .. }) => {
                    if sizes.len() > 1 && items.iter().any(|e| matches!(e.kind, ExprKind::List(_))) {
                        items.len() as u32
                    } else {
                        (items.len() as u32).div_ceil(inner)
                    }
                }
                _ => return Err(Diag::new(first.pos, "`[]` needs an initializer list to take its size from")),
            }
        } else {
            self.array_len(&Some(first.clone()))?.unwrap()
        };
        if n as u64 * inner as u64 > 0xFFFF {
            return Err(Diag::new(a.pos, "array too large"));
        }
        Ok(Some((n, sub)))
    }

    /// An initializer list flattened to the element order of `dims`
    /// (nested lists are rows; short rows are padded).
    fn flat_init(&self, items: &[Expr], dims: &[u32], lay: Lay) -> R<Vec<Expr>> {
        let leaf_lists = matches!(lay, Lay::Struct(_)) && dims.len() == 1;
        let nested = !leaf_lists && items.iter().any(|e| matches!(e.kind, ExprKind::List(_)));
        if !nested {
            return Ok(items.to_vec());
        }
        if dims.len() < 2 {
            return Err(Diag::new(items[0].pos, "too many levels of `{...}` for this array"));
        }
        let row: u32 = dims[1..].iter().product();
        let mut out = Vec::new();
        for it in items {
            let ExprKind::List(v) = &it.kind else {
                return Err(Diag::new(it.pos, "write every row as a `{...}` list"));
            };
            let mut r = self.flat_init(v, &dims[1..], lay)?;
            if r.len() as u32 > row {
                return Err(Diag::new(it.pos, format!("{} values for a row of {row}", r.len())));
            }
            let zero = match lay {
                Lay::Prim(Ty::Bool) => ExprKind::Bool(false),
                Lay::Str => ExprKind::Str(String::new()),
                Lay::Struct(_) => ExprKind::List(vec![]),
                _ => ExprKind::Int(0),
            };
            while (r.len() as u32) < row {
                r.push(Expr { kind: zero.clone(), pos: it.pos });
            }
            out.extend(r);
        }
        Ok(out)
    }

    fn mk_obj(lay: Lay, dims: Option<(u32, [u32; 3])>) -> Obj {
        match dims {
            None => Obj::new(lay, None),
            Some((n, sub)) => Obj { lay, len: Some(n), sub },
        }
    }

    /// The initializer of a declaration as data lines.
    fn decl_data(&self, lay: Lay, dims: Option<(u32, [u32; 3])>, items: &[Expr], pos: Pos) -> R<String> {
        let Some(dims) = dims else {
            // a single struct: `Point p = {1, 2}`
            let Lay::Struct(_) = lay else {
                return Err(Diag::new(pos, "a `{...}` list needs an array or a struct (add `[]`)"));
            };
            let one = Expr { kind: ExprKind::List(items.to_vec()), pos };
            return self.array_data(lay, 1, &[one], pos);
        };
        let mut all = vec![dims.0];
        all.extend(dims.1.iter().filter(|&&d| d > 0));
        let flat = self.flat_init(items, &all, lay)?;
        let total = all.iter().product();
        self.array_data(lay, total, &flat, pos)
    }

    /// `db` / `dw` lines for an array initializer (missing values are 0 / "").
    /// Initializer values of a numeric/bool array, masked to the type, padded with 0.
    fn prim_values(&self, t: Ty, len: u32, items: &[Expr], pos: Pos) -> R<Vec<i64>> {
        if items.len() as u32 > len {
            return Err(Diag::new(pos, format!("{} values for an array of {len}", items.len())));
        }
        let mut vals = Vec::new();
        for e in items {
            let v = match t {
                Ty::Fixed => self.fixed_const(e).filter(|v| (-32768..=32767).contains(v)),
                Ty::Fixed16 => self.fixed16_const(e).filter(|v| (-0x8000_0000..=0x7FFF_FFFF).contains(v)),
                Ty::Bool => match &e.kind {
                    ExprKind::Bool(b) => Some(*b as i64),
                    _ => None,
                },
                _ => self.const_eval(e).filter(|&v| t.literal_fits(v)),
            }
            .ok_or_else(|| Diag::new(e.pos, format!("initializer values must be `{}` constants that fit", t.name())))?;
            vals.push(mask(v, t));
        }
        vals.resize(len as usize, 0);
        Ok(vals)
    }

    fn array_data(&self, lay: Lay, len: u32, items: &[Expr], pos: Pos) -> R<String> {
        if items.len() as u32 > len {
            return Err(Diag::new(pos, format!("{} values for an array of {len}", items.len())));
        }
        let mut out = String::new();
        let mut emit = |kw: &str, vals: &[i64]| {
            for c in vals.chunks(16) {
                let v: Vec<String> = c.iter().map(|x| x.to_string()).collect();
                let _ = writeln!(out, "    {kw} {}", v.join(","));
            }
        };
        match lay {
            Lay::Prim(t) => {
                let mut vals = Vec::new();
                for e in items {
                    let v = match t {
                        Ty::Fixed => self.fixed_const(e).filter(|v| (-32768..=32767).contains(v)),
                        Ty::Fixed16 => self.fixed16_const(e).filter(|v| (-0x8000_0000..=0x7FFF_FFFF).contains(v)),
                        Ty::Bool => match &e.kind {
                            ExprKind::Bool(b) => Some(*b as i64),
                            _ => None,
                        },
                        _ => self.const_eval(e).filter(|&v| t.literal_fits(v)),
                    }
                    .ok_or_else(|| {
                        Diag::new(e.pos, format!("initializer values must be `{}` constants that fit", t.name()))
                    })?;
                    vals.push(mask(v, t));
                }
                vals.resize(len as usize, 0);
                emit(match t.size() { 1 => "db", 2 => "dw", _ => "dd" }, &vals);
            }
            Lay::Str => {
                for i in 0..len as usize {
                    let text = match items.get(i).map(|e| (&e.kind, e.pos)) {
                        None => String::new(),
                        Some((ExprKind::Str(t), _)) => t.clone(),
                        Some((ExprKind::Name(n), p)) => match self.lookup(n) {
                            Some(Sym::SConst(t)) => t,
                            _ => return Err(Diag::new(p, "string array values must be string constants")),
                        },
                        Some((_, p)) => return Err(Diag::new(p, "string array values must be string constants")),
                    };
                    // a string variable holds the first STR_CAP characters
                    let b: Vec<u8> = text.bytes().take(STR_CAP as usize).collect();
                    let mut vals = vec![b.len() as i64];
                    vals.extend(b.iter().map(|&c| c as i64));
                    vals.resize(STR_SIZE as usize, 0);
                    emit("db", &vals);
                }
            }
            Lay::Struct(id) => {
                for i in 0..len as usize {
                    let fields: &[Expr] = match items.get(i) {
                        None => &[],
                        Some(Expr { kind: ExprKind::List(v), .. }) => v,
                        Some(e) => return Err(Diag::new(e.pos, "write each struct value as a `{...}` list")),
                    };
                    let bytes = self.struct_bytes(id, fields, pos)?;
                    for chunk in bytes.chunks(16) {
                        emit("db", &chunk.iter().map(|&b| b as i64).collect::<Vec<_>>());
                    }
                }
            }
        }
        Ok(out)
    }

    fn lay_size(&self, lay: Lay) -> u32 {
        match lay {
            Lay::Prim(t) => t.size(),
            Lay::Struct(id) => self.structs[id].size,
            Lay::Str => STR_SIZE,
        }
    }

    fn lay_name(&self, lay: Lay) -> String {
        match lay {
            Lay::Prim(t) => t.name().to_string(),
            Lay::Struct(id) => self.structs[id].name.clone(),
            Lay::Str => "string".to_string(),
        }
    }

    fn resolve_type(&self, t: &TypeRef, pos: Pos) -> R<Lay> {
        match t {
            TypeRef::Prim(t) => Ok(Lay::Prim(*t)),
            TypeRef::Named(n) if n == "string" => Ok(Lay::Str),
            TypeRef::Named(n) => self
                .struct_ids
                .get(n)
                .map(|&id| Lay::Struct(id))
                .ok_or_else(|| Diag::new(pos, format!("unknown type `{n}`"))),
        }
    }

    fn alloc_bytes(&mut self, label: &str, bytes: u32) {
        let _ = writeln!(self.data, "{label}: ds {}", bytes.max(1));
        if let Some(f) = &mut self.frame_slots {
            f.push((label.to_string(), bytes.max(1)));
        }
    }

    fn safe(name: &str) -> String {
        name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
    }

    fn declare_local_obj(&mut self, name: &str, obj: Obj) -> String {
        self.n += 1;
        let label = format!("l_{}_{}_{}", Self::safe(&self.cur_fn), Self::safe(name), self.n);
        let bytes = self.lay_size(obj.lay) * obj.total().unwrap_or(1);
        self.alloc_bytes(&label, bytes);
        self.scopes
            .last_mut()
            .expect("scope")
            .insert(name.to_string(), Sym::Var { obj, label: label.clone(), by_ref: false });
        label
    }

    fn declare_local(&mut self, name: &str, ty: Ty, len: Option<u32>) -> String {
        self.declare_local_obj(name, Obj::new(Lay::Prim(ty), len))
    }

    // ----------------------------------------------------------- top level
    fn run(&mut self, prog: &Program, opts: &Options) {
        self.base_dir = opts.base_dir.clone();
        self.file_dirs = opts.file_dirs.clone();
        for (n, v) in builtin_consts() {
            self.globals.insert(n, Sym::Const(v));
        }
        // pass 0a: top-level constants (usable in struct array sizes) and
        // assets (so `image_width(img)` can be part of a constant), in order
        for item in &prog.items {
            let Item::Stmt(s) = item else { continue };
            let r = match &s.kind {
                StmtKind::VarDecl { is_const: true, .. } => self.declare_global(s),
                StmtKind::Asset { name, path, image } => self.declare_asset(name, path, *image, s.pos),
                _ => Ok(()),
            };
            if let Err(d) = r {
                self.errors.push(d);
            }
        }
        // pass 0b: struct / class layouts (in declaration order)
        for item in &prog.items {
            if let Item::Struct(sd) = item {
                if let Err(d) = self.declare_struct(sd) {
                    self.errors.push(d);
                }
            }
        }
        // pass 1: function and method signatures
        for item in &prog.items {
            let r = match item {
                Item::Func(f) => self.declare_func(f, None),
                Item::Struct(sd) => sd.methods.iter().try_for_each(|m| {
                    let id = self.struct_ids[&sd.name];
                    self.declare_func(m, Some(id))
                }),
                Item::Interrupt(line, _, pos) => self.declare_interrupt(line.as_ref(), *pos),
                _ => Ok(()),
            };
            if let Err(d) = r {
                self.errors.push(d);
            }
        }
        // inherited methods (parents come first, so grandparents are already in)
        for id in 0..self.structs.len() {
            if let Some(p) = self.structs[id].parent {
                let inherited: Vec<(String, String)> =
                    self.structs[p].methods.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
                for (m, k) in inherited {
                    self.structs[id].methods.entry(m).or_insert(k);
                }
            }
        }
        // pass 2: globals (direct top-level declarations), in order
        for item in &prog.items {
            if let Item::Stmt(s) = item {
                let r = match &s.kind {
                    StmtKind::VarDecl { is_const: false, .. } => self.declare_global(s),
                    StmtKind::Far(inner, noinit) => self.declare_far(inner, *noinit),
                    _ => Ok(()),
                };
                if let Err(d) = r {
                    self.errors.push(d);
                }
            }
        }
        // main program
        self.cur_fn = "main".into();
        self.cur_ret = None;
        self.cur_ret_str = None;
        if !self.zero_pages().is_empty() {
            self.e("call rt_far_zero");
        }
        for item in &prog.items {
            if let Item::Stmt(s) = item {
                let r = match &s.kind {
                    StmtKind::VarDecl { name, init, is_const: false, .. } => self.init_global(name, init, s.pos),
                    StmtKind::VarDecl { .. } | StmtKind::Asset { .. } | StmtKind::Far(..) => Ok(()),
                    _ => self.stmt(s),
                };
                if let Err(d) = r {
                    self.errors.push(d);
                }
            }
        }
        self.e("jp __main_end");
        // functions and methods
        for item in &prog.items {
            let r = match item {
                // skip functions whose declaration failed (already reported) and duplicates
                Item::Func(f) if !self.funcs.contains_key(&f.name) || self.calls.contains_key(&f.name) => Ok(()),
                Item::Func(f) => self.func(f, f.name.clone()),
                Item::Struct(sd) => sd.methods.iter().try_for_each(|m| self.func(m, format!("{}.{}", sd.name, m.name))),
                Item::Interrupt(line, body, pos) => match self.irq_key(line.as_ref()) {
                    Some(key) if self.funcs.contains_key(&key) && !self.calls.contains_key(&key) => {
                        let f = Func { name: key.clone(), params: vec![], ret: None, ret_str: false, ret_named: None, body: body.clone(), pos: *pos };
                        self.func(&f, key)
                    }
                    _ => Ok(()),
                },
                _ => Ok(()),
            };
            if let Err(d) = r {
                self.errors.push(d);
            }
        }
        self.check_interrupt_sharing();
    }

    fn declare_asset(&mut self, name: &str, path: &str, image: bool, pos: Pos) -> R<()> {
        self.check_new_name(name, pos)?;
        // relative to the file that declares the asset
        let full = self.file_dirs.get(pos.file as usize).unwrap_or(&self.base_dir).join(path);
        let label = format!("a_{name}");
        let ext = |x: &str| full.extension().is_some_and(|e| e.eq_ignore_ascii_case(x));
        if image {
            // a VDP bitmap: RGBA2222 pixels above the data segment and a
            // descriptor in it (flags, buffer id, width, height, 24-bit
            // address, length). The pixels are compressed when that makes
            // them smaller (the VDP's own compression: the VDP unpacks
            // them when the picture is uploaded); flags: 1 loaded, 2
            // compressed, 4 no transparent pixel (known here: the runtime
            // cannot look at compressed pixels)
            let img = crate::assets::load_image(&full).map_err(|e| Diag::new(pos, e))?;
            let mut px: Vec<u8> = img.pixels.iter().map(|&b| crate::runtime_agon::rgba2222(b)).collect();
            let opaque = px.iter().all(|&b| b >= 0xC0);
            let mut flags = 0;
            let packed = crate::compress::compress(&px);
            if packed.len() < px.len() && !crate::compress::OFF.with(|o| o.get()) {
                px = packed;
                flags = 2 | if opaque { 4 } else { 0 };
            }
            let buf = 0x5000 + self.agon_far.len();
            let _ = writeln!(
                self.data,
                "{label}: db {flags}\n    dw {buf},{},{}\n    dl {label}_px\n    dl {}",
                img.width,
                img.height,
                px.len()
            );
            self.agon_far.push((format!("{label}_px"), px));
            let size = Some((img.width, img.height));
            self.globals.insert(name.to_string(), Sym::Asset { label, patterns: None, image: size });
            return Ok(());
        }
        if ext("wav") {
            // a sample: 8-bit unsigned PCM above the data segment and a
            // descriptor in it (loaded flag, buffer id, rate, 24-bit
            // address, length, length in frames of 1/60 s)
            let smp = crate::assets::load_wav(&full).map_err(|e| Diag::new(pos, e))?;
            let buf = 0x6000 + self.samples.len();
            let frames = (smp.bytes.len() as u64 * 60).div_ceil(smp.rate as u64).min(32767);
            let _ = writeln!(
                self.data,
                "{label}: db 0\n    dw {buf},{}\n    dl {label}_pcm\n    dl {}\n    dw {frames}",
                smp.rate,
                smp.bytes.len()
            );
            self.agon_far.push((format!("{label}_pcm"), smp.bytes));
            self.samples.push(label.clone());
            self.globals.insert(name.to_string(), Sym::Asset { label, patterns: None, image: None });
            return Ok(());
        }
        if ext("pt3") {
            // music: the AY registers of every step, rendered now, above the
            // data segment; a descriptor (the stream, its loop step) in it
            let song = crate::pt3::load(&full).map_err(|e| Diag::new(pos, e))?;
            let (bytes, loop_off) = crate::pt3::encode_agon(&song);
            let _ = writeln!(self.data, "{label}: dl {label}_mus\n    dl {label}_mus + {loop_off}");
            self.agon_far.push((format!("{label}_mus"), bytes));
            self.music.push(label.clone());
            self.globals.insert(name.to_string(), Sym::Asset { label, patterns: None, image: None });
            return Ok(());
        }
        let mut a = crate::assets::load(&full).map_err(|e| Diag::new(pos, e))?;
        if a.patterns.is_some() {
            // sprite patterns: RRRGGGBB -> the VDP's RGBA2222 (ABBGGRR), TRANSPARENT -> alpha 0
            for b in a.bytes.iter_mut() {
                *b = crate::runtime_agon::rgba2222(*b);
            }
        }
        self.assets.push((label.clone(), a.bytes));
        self.globals.insert(name.to_string(), Sym::Asset { label, patterns: a.patterns, image: None });
        Ok(())
    }

    fn declare_far(&mut self, s: &Stmt, noinit: bool) -> R<()> {
        let StmtKind::VarDecl { ty: Some(tr), name, array, init, .. } = &s.kind else { unreachable!() };
        self.check_new_name(name, s.pos)?;
        let lay = self.resolve_type(tr, s.pos)?;
        let (len, sub) = self.decl_dims(array, init)?.unwrap();
        let total = Self::mk_obj(lay, Some((len, sub))).total().unwrap();
        let esz = self.lay_size(lay) as usize;
        let bytes_len = total as usize * esz;
        if bytes_len > 65536 {
            return Err(Diag::new(s.pos, format!("`far` arrays can be at most 64 KB ({bytes_len} bytes)")));
        }
        let mut bytes = vec![0u8; bytes_len];
        let items: &[Expr] = match init {
            Some(Expr { kind: ExprKind::List(items), .. }) => items,
            Some(_) => return Err(Diag::new(s.pos, "a `far` array is initialised with a list: `= {1, 2, 3}`")),
            None => &[],
        };
        let mut all = vec![len];
        all.extend(sub.iter().filter(|&&d| d > 0));
        let flat = self.flat_init(items, &all, lay)?;
        match lay {
            Lay::Prim(ty) => {
                let vals = self.prim_values(ty, total, &flat, s.pos)?;
                let n = ty.size() as usize;
                for (k, v) in vals.iter().enumerate() {
                    for b in 0..n {
                        bytes[n * k + b] = (*v >> (8 * b)) as u8;
                    }
                }
            }
            Lay::Str => {
                if flat.len() as u32 > total {
                    return Err(Diag::new(s.pos, format!("{} values for an array of {total}", flat.len())));
                }
                for (k, e) in flat.iter().enumerate() {
                    let text = self.str_const(e)?;
                    let b: Vec<u8> = text.bytes().take(STR_CAP).collect();
                    bytes[k * esz] = b.len() as u8;
                    bytes[k * esz + 1..k * esz + 1 + b.len()].copy_from_slice(&b);
                }
            }
            Lay::Struct(id) => {
                if flat.len() as u32 > total {
                    return Err(Diag::new(s.pos, format!("{} values for an array of {total}", flat.len())));
                }
                // field defaults too, so an array of structs with defaults has data
                for k in 0..total as usize {
                    let one = match flat.get(k) {
                        None => self.struct_bytes(id, &[], s.pos)?,
                        Some(Expr { kind: ExprKind::List(v), pos }) => self.struct_bytes(id, v, *pos)?,
                        Some(e) => return Err(Diag::new(e.pos, "write each struct as a `{...}` list")),
                    };
                    bytes[k * esz..(k + 1) * esz].copy_from_slice(&one);
                }
            }
        }
        // 24-bit memory: an array with data is in the program, the others
        // follow it (cleared at the start unless `noinit`)
        let label = format!("far_{name}");
        let index = self.agon_far_arrays.len() as u32;
        if init.is_some() || (!noinit && bytes.iter().any(|&b| b != 0)) {
            self.agon_far.push((label.clone(), bytes));
        } else {
            self.agon_bss.push((label.clone(), bytes_len, noinit));
        }
        self.agon_far_arrays.push(label);
        self.globals.insert(name.clone(), Sym::Far { lay, len, sub, page: index });
        Ok(())
    }

    /// The `far` array an element, field or part expression belongs to (its `page`).
    fn far_root(&self, e: &Expr) -> Option<u32> {
        let mut b = e;
        loop {
            match &b.kind {
                ExprKind::Index(inner, _) | ExprKind::Field(inner, _) => b = inner,
                _ => break,
            }
        }
        let ExprKind::Name(n) = &b.kind else { return None };
        match self.lookup(n) {
            Some(Sym::Far { page, .. }) => Some(page),
            _ => None,
        }
    }

    /// The offset of a `far` part from the array's start: a constant, plus
    /// HL when `true` (16 bits: a `far` array is at most 64 KB).
    fn far_offset(&mut self, e: &Expr) -> R<(bool, i64)> {
        match &e.kind {
            ExprKind::Name(_) => Ok((false, 0)),
            ExprKind::Field(b, f) => {
                let (d, c) = self.far_offset(b)?;
                let (_, fd) = self.field(b, f, e.pos)?;
                Ok((d, c + fd.offset as i64))
            }
            ExprKind::Index(b, i) => {
                let o = self.obj_of(b)?;
                let esz = (self.lay_size(o.lay) * o.inner()) as i64;
                let (d, c) = self.far_offset(b)?;
                if let Some(k) = self.const_eval(i) {
                    Self::check_index(o.len, k, i.pos)?;
                    return Ok((d, c + k * esz));
                }
                if d {
                    self.e("push hl");
                }
                self.gen_expr(i, Ty::Word)?;
                self.mul_const(esz);
                if d {
                    self.e("pop de");
                    self.e("add hl,de");
                }
                Ok((true, c))
            }
            _ => unreachable!(),
        }
    }

    /// HL = the 24-bit address of a `far` number (an element, or a field of one).
    fn far_element(&mut self, e: &Expr) -> R<Ty> {
        let ty = match self.obj_of(e)? {
            Obj { lay: Lay::Prim(t), len: None, .. } => t,
            Obj { len: Some(_), .. } => {
                return Err(Diag::new(e.pos, "use every index of a `far` array: one element at a time"))
            }
            _ => return Err(Diag::new(e.pos, "a `far` struct is copied whole or used a field at a time: `a[i].x`")),
        };
        self.far_addr(e)?;
        Ok(ty)
    }

    /// HL = the 24-bit address of a `far` part (an element, a field, a struct).
    fn far_addr(&mut self, e: &Expr) -> R<()> {
        let page = self.far_root(e).unwrap();
        let base = self.agon_far_arrays[page as usize].clone();
        let (d, c) = self.far_offset(e)?;
        if !d {
            self.e(&format!("ld.lil hl,{base}+{c}"));
            return Ok(());
        }
        // HL = the 24-bit address: base + the offset (zero-extended in DE)
        self.e("ld.lil de,0");
        self.e("ld e,l");
        self.e("ld d,h");
        self.e(&format!("ld.lil hl,{base}+{c}"));
        self.e("add.lil hl,de");
        Ok(())
    }

    /// Copy `size` bytes from the 24-bit address in HL to `dest` (a `far`
    /// struct or a 16-bit place in the data segment).
    fn copy_hl24_to(&mut self, dest: &Expr, size: u32) -> R<()> {
        self.e("push hl");
        if self.far_root(dest).is_some() {
            self.far_addr(dest)?;
        } else {
            self.place_hl(dest)?;
            self.e("ld.lil de,$040000");
            self.e("call rt_far_addr");
        }
        self.e("push hl");
        self.e("pop de");
        self.e("pop hl");
        self.e(&format!("ld.lil bc,{size}"));
        self.e("ldir.lil");
        Ok(())
    }

    /// The sample asset named by an argument: its label.
    fn sample_arg(&self, e: &Expr) -> R<String> {
        if let ExprKind::Name(n) = &e.kind {
            if let Some(Sym::Asset { label, .. }) = self.lookup(n) {
                if self.samples.contains(&label) {
                    return Ok(label);
                }
            }
        }
        Err(Diag::new(e.pos, "expected a sample asset: `asset name = \"file.wav\"`"))
    }

    /// The voice of a sample call (none: 0): `call rt_smp_voice`.
    fn smp_voice(&mut self, v: Option<&Expr>) -> R<()> {
        match v {
            None => self.e("xor a"),
            Some(e) => match self.const_eval(e) {
                Some(k) if (0..=2).contains(&k) => self.e(&format!("ld a,{k}")),
                Some(_) => return Err(Diag::new(e.pos, "a sample voice is 0, 1 or 2")),
                None => {
                    self.gen_expr(e, Ty::Byte)?;
                }
            },
        }
        self.e("call rt_smp_voice");
        Ok(())
    }

    /// The image asset named by an argument: (label, width, height).
    fn image_arg(&self, e: &Expr) -> R<(String, u32, u32)> {
        if let ExprKind::Name(n) = &e.kind {
            if let Some(Sym::Asset { label, image: Some((w, h)), .. }) = self.lookup(n) {
                return Ok((label, w, h));
            }
        }
        Err(Diag::new(e.pos, "expected an image asset: `asset name = image(\"file.png\")`"))
    }

    fn init_global(&mut self, name: &str, init: &Option<Expr>, pos: Pos) -> R<()> {
        let Some(Sym::Var { obj, label, .. }) = self.lookup(name) else { return Ok(()) };
        let dims = obj.len.map(|n| (n, obj.sub));
        if matches!(init, Some(Expr { kind: ExprKind::List(_), .. })) && !self.runtime_struct_list(obj.lay, &dims, init) {
            return Ok(()); // already in the data
        }
        match (obj.lay, init) {
            (Lay::Prim(ty), Some(init)) => {
                self.comment(pos, &format!("init {name}"));
                self.gen_expr(init, ty)?;
                self.store(&label, ty);
            }
            (Lay::Struct(id), None) => self.init_struct(&label, id, obj.total(), pos)?,
            (Lay::Struct(id), Some(init)) if obj.len.is_none() => {
                self.comment(pos, &format!("init {name}"));
                let dest = Expr { kind: ExprKind::Name(name.to_string()), pos };
                self.struct_into(&dest, id, init, true)?;
            }
            (Lay::Struct(_), Some(_)) => return Err(Diag::new(pos, "an array of structs takes a `{...}` list")),
            (Lay::Str, Some(init)) if obj.len.is_none() => {
                self.comment(pos, &format!("init {name}"));
                self.gen_str(init)?;
                self.e(&format!("ld de,{label}"));
                self.e("call rt_scopy");
            }
            (Lay::Str, Some(_)) => return Err(Diag::new(pos, "string arrays cannot have an initializer")),
            _ => {}
        }
        Ok(())
    }

    fn declare_struct(&mut self, sd: &StructDecl) -> R<()> {
        self.check_new_name(&sd.name, sd.pos)?;
        if !sd.name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(Diag::new(sd.pos, format!("type names must start with an upper-case letter (`{}`)", sd.name)));
        }
        let parent = match &sd.parent {
            None => None,
            Some(p) => match self.struct_ids.get(p) {
                Some(&id) => Some(id),
                None => return Err(Diag::new(sd.pos, format!("unknown parent class `{p}` (declare it first)"))),
            },
        };
        // a derived class starts with all the fields of its parent
        let mut fields: Vec<FieldDef> = parent.map(|p| self.structs[p].fields.clone()).unwrap_or_default();
        let mut offset = parent.map(|p| self.structs[p].size).unwrap_or(0);
        for f in &sd.fields {
            if fields.iter().any(|x| x.name == f.name) {
                return Err(Diag::new(f.pos, format!("duplicate field `{}`", f.name)));
            }
            if f.ty == TypeRef::Named(sd.name.clone()) {
                return Err(Diag::new(f.pos, "a struct cannot contain itself"));
            }
            let lay = self.resolve_type(&f.ty, f.pos)?;
            let init = match (&f.init, lay) {
                (None, _) => None,
                (Some(e), Lay::Prim(t)) => {
                    let v = self
                        .const_eval(e)
                        .ok_or_else(|| Diag::new(e.pos, "field defaults must be compile-time constants"))?;
                    if t == Ty::Bool || !t.literal_fits(v) {
                        return Err(Diag::new(e.pos, format!("default {v} does not fit in `{}`", t.name())));
                    }
                    if f.array.is_some() {
                        return Err(Diag::new(e.pos, "array fields cannot have a default"));
                    }
                    Some(v)
                }
                (Some(e), _) => return Err(Diag::new(e.pos, "struct fields cannot have a default")),
            };
            let obj = Self::mk_obj(lay, self.decl_dims(&f.array, &None)?);
            let size = self.lay_size(lay) * obj.total().unwrap_or(1);
            fields.push(FieldDef { name: f.name.clone(), obj, offset, init });
            offset += size;
        }
        if offset > 0xFFFF {
            return Err(Diag::new(sd.pos, "struct too large"));
        }
        let id = self.structs.len();
        self.structs.push(StructDef { name: sd.name.clone(), fields, size: offset, methods: HashMap::new(), parent });
        self.struct_ids.insert(sd.name.clone(), id);
        Ok(())
    }

    // ------------------------------------------------------- struct values
    /// A single struct initialised from a `{...}` list that is not all
    /// constants: built by code instead of being data.
    fn runtime_struct_list(&self, lay: Lay, dims: &Option<(u32, [u32; 3])>, init: &Option<Expr>) -> bool {
        match (lay, dims, init) {
            (Lay::Struct(id), None, Some(Expr { kind: ExprKind::List(items), pos })) => {
                self.struct_bytes(id, items, *pos).is_err()
            }
            _ => false,
        }
    }

    /// Is `a` the class `b` or derived from it?
    fn is_sub(&self, mut a: usize, b: usize) -> bool {
        loop {
            if a == b {
                return true;
            }
            match self.structs[a].parent {
                Some(p) => a = p,
                None => return false,
            }
        }
    }

    /// The struct a constructor, `{...}` list or struct-returning call makes
    /// (lists: None, their type comes from where they go).
    fn struct_maker_ty(&self, e: &Expr) -> Option<usize> {
        match &e.kind {
            ExprKind::Call(n, _) => self
                .struct_ids
                .get(n)
                .copied()
                .or_else(|| self.funcs.get(n).and_then(|f| f.ret_struct.as_ref().map(|r| r.0))),
            ExprKind::MethodCall(obj, m, _) => {
                let key = self.method_key(obj, m, e.pos).ok()?;
                self.funcs[&key].ret_struct.as_ref().map(|r| r.0)
            }
            _ => None,
        }
    }

    fn is_struct_maker(&self, e: &Expr) -> bool {
        matches!(e.kind, ExprKind::List(_)) || self.struct_maker_ty(e).is_some()
    }

    /// A hidden struct variable for a temporary value (static frame slot).
    fn hidden_struct(&mut self, id: usize, pos: Pos) -> Expr {
        self.n += 1;
        let name = format!("$t{}", self.n);
        let obj = Obj::new(Lay::Struct(id), None);
        if self.scopes.is_empty() {
            let label = format!("t_{}", self.n);
            self.alloc_bytes(&label, self.structs[id].size);
            self.globals.insert(name.clone(), Sym::Var { obj, label, by_ref: false });
        } else {
            self.declare_local_obj(&name, obj);
        }
        Expr { kind: ExprKind::Name(name), pos }
    }

    /// Copy `size` bytes from the address in HL to `dest`.
    fn copy_hl_to(&mut self, dest: &Expr, size: u32) -> R<()> {
        if self.far_root(dest).is_some() {
            // the source to 24 bits, then a 24-bit copy
            self.e("ld.lil de,$040000");
            self.e("call rt_far_addr");
            return self.copy_hl24_to(dest, size);
        }
        if let Some(a) = self.static_addr(dest)? {
            self.e(&format!("ld de,{a}"));
        } else {
            self.e("push hl");
            self.place_hl(dest)?;
            self.e("ex de,hl");
            self.e("pop hl");
        }
        self.e(&format!("ld bc,{size}"));
        self.e("ldir");
        Ok(())
    }

    /// One constant of a numeric/bool initializer, masked to the type.
    fn prim_const(&self, e: &Expr, t: Ty) -> R<i64> {
        let v = match t {
            Ty::Fixed => self.fixed_const(e).filter(|v| (-32768..=32767).contains(v)),
            Ty::Fixed16 => self.fixed16_const(e).filter(|v| (-0x8000_0000..=0x7FFF_FFFF).contains(v)),
            Ty::Bool => match &e.kind {
                ExprKind::Bool(b) => Some(*b as i64),
                _ => None,
            },
            _ => self.const_eval(e).filter(|&v| t.literal_fits(v)),
        }
        .ok_or_else(|| Diag::new(e.pos, format!("initializer values must be `{}` constants that fit", t.name())))?;
        Ok(mask(v, t))
    }

    fn str_const(&self, e: &Expr) -> R<String> {
        match &e.kind {
            ExprKind::Str(t) => Ok(t.clone()),
            ExprKind::Name(n) => match self.lookup(n) {
                Some(Sym::SConst(t)) => Ok(t),
                _ => Err(Diag::new(e.pos, "string values here must be string constants")),
            },
            _ => Err(Diag::new(e.pos, "string values here must be string constants")),
        }
    }

    /// The bytes of a struct value from a `{...}` list of field values in
    /// declaration order (missing fields: their defaults, or 0 / "").
    fn struct_bytes(&self, id: usize, items: &[Expr], pos: Pos) -> R<Vec<u8>> {
        let sd = &self.structs[id];
        if items.len() > sd.fields.len() {
            return Err(Diag::new(
                pos,
                format!("{} values for `{}`, which has {} fields", items.len(), sd.name, sd.fields.len()),
            ));
        }
        let mut out = Vec::new();
        for (k, f) in sd.fields.iter().enumerate() {
            let n = f.obj.total().unwrap_or(1) as usize;
            let item = items.get(k);
            // the elements of an array field come as a nested list
            let elems: Vec<Option<&Expr>> = match (item, f.obj.len.is_some()) {
                (None, _) => vec![None; n],
                (Some(e), false) => vec![Some(e)],
                (Some(Expr { kind: ExprKind::List(v), pos: p }), true) => {
                    if v.len() > n {
                        return Err(Diag::new(*p, format!("{} values for field `{}` of {n}", v.len(), f.name)));
                    }
                    (0..n).map(|i| v.get(i)).collect()
                }
                (Some(e), true) => {
                    return Err(Diag::new(e.pos, format!("field `{}` is an array: give it a `{{...}}` list", f.name)))
                }
            };
            for el in elems {
                match (f.obj.lay, el) {
                    (Lay::Prim(t), el) => {
                        let v = match el {
                            Some(e) => self.prim_const(e, t)?,
                            None if f.obj.len.is_none() => mask(f.init.unwrap_or(0), t),
                            None => 0,
                        };
                        for b in 0..t.size() {
                            out.push((v >> (8 * b)) as u8);
                        }
                    }
                    (Lay::Str, el) => {
                        let text = match el {
                            Some(e) => self.str_const(e)?,
                            None => String::new(),
                        };
                        let b: Vec<u8> = text.bytes().take(STR_CAP as usize).collect();
                        let mut v = vec![b.len() as u8];
                        v.extend(b);
                        v.resize(STR_SIZE as usize, 0);
                        out.extend(v);
                    }
                    (Lay::Struct(s), None) => out.extend(self.struct_bytes(s, &[], pos)?),
                    (Lay::Struct(s), Some(Expr { kind: ExprKind::List(v), pos: p })) => {
                        out.extend(self.struct_bytes(s, v, *p)?)
                    }
                    (Lay::Struct(_), Some(e)) => {
                        return Err(Diag::new(e.pos, "write a struct field's value as a `{...}` list"))
                    }
                }
            }
        }
        Ok(out)
    }

    /// Data label holding the given bytes.
    fn bytes_label(&mut self, prefix: &str, bytes: &[u8]) -> String {
        self.n += 1;
        let l = format!("{prefix}_{}", self.n);
        let _ = writeln!(self.data, "{l}:");
        for c in bytes.chunks(16) {
            let v: Vec<String> = c.iter().map(|x| x.to_string()).collect();
            let _ = writeln!(self.data, "    db {}", v.join(","));
        }
        l
    }

    /// `sd_Name`: a struct with all its defaults (what a constructor starts from).
    fn struct_image(&mut self, id: usize, pos: Pos) -> R<String> {
        let l = format!("sd_{}", self.structs[id].name);
        if self.struct_images.insert(id) {
            let bytes = self.struct_bytes(id, &[], pos)?;
            let _ = writeln!(self.data, "{l}:");
            for c in bytes.chunks(16) {
                let v: Vec<String> = c.iter().map(|x| x.to_string()).collect();
                let _ = writeln!(self.data, "    db {}", v.join(","));
            }
        }
        Ok(l)
    }

    /// `Type(args)` built in `t`: defaults, then `init(args)` if the class
    /// has one, else the arguments go to the fields in order.
    fn construct(&mut self, t: &Expr, cid: usize, args: &[Expr], pos: Pos) -> R<()> {
        if let Some(key) = self.structs[cid].methods.get("init").cloned() {
            let img = self.struct_image(cid, pos)?;
            self.e(&format!("ld hl,{img}"));
            self.copy_hl_to(t, self.structs[cid].size)?;
            let mut all: Vec<&Expr> = vec![t];
            all.extend(args.iter());
            self.call_fn(&key, &all, pos)?;
            return Ok(());
        }
        self.fill_fields(t, cid, args, pos)
    }

    /// Defaults, then `args` to the fields in declaration order.
    fn fill_fields(&mut self, t: &Expr, cid: usize, args: &[Expr], pos: Pos) -> R<()> {
        let img = self.struct_image(cid, pos)?;
        self.e(&format!("ld hl,{img}"));
        self.copy_hl_to(t, self.structs[cid].size)?;
        let fields: Vec<String> = self.structs[cid].fields.iter().map(|f| f.name.clone()).collect();
        if args.len() > fields.len() {
            return Err(Diag::new(
                pos,
                format!("`{}` has {} fields, got {} values (or give it an `init` method)", self.structs[cid].name, fields.len(), args.len()),
            ));
        }
        for (f, a) in fields.iter().zip(args) {
            let fe = Expr { kind: ExprKind::Field(Box::new(t.clone()), f.clone()), pos: a.pos };
            self.assign(&fe, a)?;
        }
        Ok(())
    }

    /// Store a struct value in `dest` (of struct type `id`): another struct
    /// (the same class or a derived one: its `id` part is copied), a `{...}`
    /// list, a constructor or a call returning a struct. `direct`: `dest`
    /// cannot appear in `value`, so a constructor may build in place.
    fn struct_into(&mut self, dest: &Expr, id: usize, value: &Expr, direct: bool) -> R<()> {
        let size = self.structs[id].size;
        let tname = self.structs[id].name.clone();
        // a `far` struct is filled in place by copying only
        let direct = direct && self.far_root(dest).is_none();
        let not_a = |me: &Self, other: usize| {
            Diag::new(value.pos, format!("a `{}` is not a `{tname}`", me.structs[other].name))
        };
        match &value.kind {
            ExprKind::List(items) => match self.struct_bytes(id, items, value.pos) {
                Ok(bytes) => {
                    // all constants: a copy of a ready-made image
                    let l = self.bytes_label("si", &bytes);
                    self.e(&format!("ld hl,{l}"));
                    self.copy_hl_to(dest, size)
                }
                Err(_) if direct => self.fill_fields(dest, id, items, value.pos),
                Err(_) => {
                    // `v = {v.y, v.x}`: build it aside first
                    let t = self.hidden_struct(id, value.pos);
                    self.fill_fields(&t, id, items, value.pos)?;
                    self.place_hl(&t)?;
                    self.copy_hl_to(dest, size)
                }
            },
            ExprKind::Call(n, args) if self.struct_ids.contains_key(n) => {
                let cid = self.struct_ids[n];
                if !self.is_sub(cid, id) {
                    return Err(not_a(self, cid));
                }
                if direct && cid == id {
                    return self.construct(dest, cid, args, value.pos);
                }
                let t = self.hidden_struct(cid, value.pos);
                self.construct(&t, cid, args, value.pos)?;
                self.place_hl(&t)?;
                self.copy_hl_to(dest, size)
            }
            ExprKind::Call(..) | ExprKind::MethodCall(..) if self.struct_maker_ty(value).is_some() => {
                let rid = self.struct_maker_ty(value).unwrap();
                if !self.is_sub(rid, id) {
                    return Err(not_a(self, rid));
                }
                match &value.kind {
                    ExprKind::Call(n, args) => {
                        self.call(n, args, value.pos)?;
                    }
                    ExprKind::MethodCall(obj, m, args) => {
                        self.method_call(obj, m, args, value.pos)?;
                    }
                    _ => unreachable!(),
                }
                // HL = the function's return buffer
                self.copy_hl_to(dest, size)
            }
            _ => {
                let src = self.obj_of(value)?;
                match src.lay {
                    Lay::Struct(s) if src.len.is_none() => {
                        if !self.is_sub(s, id) {
                            return Err(not_a(self, s));
                        }
                    }
                    _ => return Err(Diag::new(value.pos, format!("expected a `{tname}` value"))),
                }
                if self.far_root(value).is_some() {
                    self.far_addr(value)?;
                    return self.copy_hl24_to(dest, size);
                }
                self.place_hl(value)?;
                self.copy_hl_to(dest, size)
            }
        }
    }

    /// Does this struct (or a nested one) have field defaults?
    fn has_defaults(&self, id: usize) -> bool {
        self.structs[id].fields.iter().any(|f| {
            f.init.is_some() || matches!(f.obj.lay, Lay::Struct(s) if self.has_defaults(s))
        })
    }

    /// Store the field defaults of a struct object at a static address.
    fn init_struct(&mut self, base: &str, id: usize, len: Option<u32>, pos: Pos) -> R<()> {
        if !self.has_defaults(id) {
            return Ok(());
        }
        let size = self.structs[id].size;
        let count = len.unwrap_or(1);
        if count > 16 {
            return Err(Diag::new(pos, "arrays of more than 16 structs with field defaults are not supported yet"));
        }
        self.comment(pos, &format!("defaults of {}", self.structs[id].name));
        for i in 0..count {
            let elem = format!("{base}+{}", i * size);
            let fields = self.structs[id].fields.clone();
            for f in fields {
                let at = format!("{elem}+{}", f.offset);
                match (f.obj.lay, f.init) {
                    (Lay::Prim(t), Some(v)) => {
                        self.load_imm(v, t);
                        self.store(&at, t);
                    }
                    (Lay::Struct(s), _) => self.init_struct(&at, s, f.obj.total(), pos)?,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn declare_func(&mut self, f: &Func, owner: Option<usize>) -> R<()> {
        let key = match owner {
            None => f.name.clone(),
            Some(id) => format!("{}.{}", self.structs[id].name, f.name),
        };
        if self.funcs.contains_key(&key)
            || (owner.is_none()
                && (INTRINSICS.contains(&f.name.as_str())
                    || Ty::from_name(&f.name).is_some()
                    || self.struct_ids.contains_key(&f.name)))
        {
            return Err(Diag::new(f.pos, format!("function `{key}` is already defined or reserved")));
        }
        let mut params = Vec::new();
        let mut seen = HashSet::new();
        let safe = Self::safe(&key);
        if let Some(id) = owner {
            if self.structs[id].fields.iter().any(|x| x.name == f.name) {
                return Err(Diag::new(f.pos, format!("method `{}` has the same name as a field", f.name)));
            }
            let slot = format!("p_{safe}_self");
            self.alloc_bytes(&slot, 2);
            params.push(("self".to_string(), Lay::Struct(id), slot));
            seen.insert("self".to_string());
            self.structs[id].methods.insert(f.name.clone(), key.clone());
        }
        for (p, ty) in &f.params {
            if !seen.insert(p.clone()) {
                return Err(Diag::new(f.pos, format!("duplicate parameter `{p}`")));
            }
            let lay = self.resolve_type(ty, f.pos)?;
            let slot = format!("p_{safe}_{p}");
            self.alloc_bytes(&slot, match lay {
                Lay::Prim(t) => t.size(),
                Lay::Struct(_) | Lay::Str => 2, // passed by reference
            });
            params.push((p.clone(), lay, slot));
        }
        let label = match owner {
            None => format!("f_{}", f.name),
            Some(_) => format!("m_{safe}"),
        };
        let ret_str = if f.ret_str {
            let l = format!("r_{}", Self::safe(&key));
            self.alloc_bytes(&l, STR_SIZE);
            Some(l)
        } else {
            None
        };
        let ret_struct = match &f.ret_named {
            None => None,
            Some(n) => {
                let Some(&id) = self.struct_ids.get(n) else {
                    return Err(Diag::new(f.pos, format!("unknown return type `{n}`")));
                };
                let l = format!("r_{}", Self::safe(&key));
                self.alloc_bytes(&l, self.structs[id].size);
                Some((id, l))
            }
        };
        self.funcs.insert(key, FnSig { label, params, ret: f.ret, ret_str, ret_struct });
        Ok(())
    }

    fn declare_global(&mut self, s: &Stmt) -> R<()> {
        let StmtKind::VarDecl { ty, name, array, init, is_const } = &s.kind else { unreachable!() };
        self.check_new_name(name, s.pos)?;
        let dims = self.decl_dims(array, init)?;
        let array = &dims.map(|(n, sub)| Self::mk_obj(Lay::Prim(Ty::Byte), Some((n, sub))).total().unwrap());
        if *is_const {
            let sym = self.const_sym(init.as_ref().unwrap(), s.pos)?;
            self.globals.insert(name.clone(), sym);
            return Ok(());
        }
        let lay = match ty {
            Some(t) => self.resolve_type(t, s.pos)?,
            None if matches!(init, Some(Expr { kind: ExprKind::List(_), .. })) => {
                return Err(Diag::new(s.pos, "an initialised array needs an element type"));
            }
            None if self.is_str(init.as_ref().unwrap()) => Lay::Str,
            None if self.struct_maker_ty(init.as_ref().unwrap()).is_some() => {
                Lay::Struct(self.struct_maker_ty(init.as_ref().unwrap()).unwrap())
            }
            None => Lay::Prim(self.infer_decl(init.as_ref().unwrap())?),
        };
        let label = format!("g_{name}");
        if self.runtime_struct_list(lay, &dims, init) {
            // `V w = {k, k * 2}`: filled in by the code (init_global)
            self.alloc_bytes(&label, self.lay_size(lay));
        } else if let Some(Expr { kind: ExprKind::List(items), .. }) = init {
            // initial values are part of the program image: no code at all
            let data = self.decl_data(lay, dims, items, s.pos)?;
            let _ = write!(self.data, "{label}:\n{data}");
        } else {
            let bytes = self.lay_size(lay) * array.unwrap_or(1);
            self.alloc_bytes(&label, bytes);
        }
        self.globals.insert(name.clone(), Sym::Var { obj: Self::mk_obj(lay, dims), label, by_ref: false });
        Ok(())
    }

    fn infer_decl(&self, init: &Expr) -> R<Ty> {
        if let ExprKind::Str(_) = init.kind {
            return Err(Diag::new(init.pos, "string variables are not supported yet"));
        }
        Ok(match self.natural(init)? {
            Some(t) => t,
            None => literal_ty(self.const_eval(init).unwrap_or(0)),
        })
    }

    fn func(&mut self, f: &Func, key: String) -> R<()> {
        let sig = self.funcs[&key].clone();
        self.cur_fn = key.clone();
        self.cur_ret = Some(sig.ret);
        self.cur_ret_str = sig.ret_str.clone();
        self.cur_ret_struct = sig.ret_struct.as_ref().map(|r| r.0);
        self.calls.entry(key.clone()).or_insert((f.pos, HashSet::new()));
        let start = self.code.len();
        let _ = writeln!(self.code, "\n; function {key}");
        self.label(&sig.label);
        let mut params = HashMap::new();
        for (p, lay, slot) in &sig.params {
            let by_ref = matches!(lay, Lay::Struct(_) | Lay::Str);
            params.insert(p.clone(), Sym::Var { obj: Obj::new(*lay, None), label: slot.clone(), by_ref });
        }
        if let Some((id, buf)) = &sig.ret_struct {
            params.insert("$ret".into(), Sym::Var { obj: Obj::new(Lay::Struct(*id), None), label: buf.clone(), by_ref: false });
        }
        self.scopes.push(params);
        self.scopes.push(HashMap::new());
        self.frame_slots = Some(
            sig.params
                .iter()
                .map(|(_, lay, slot)| (slot.clone(), if let Lay::Prim(t) = lay { t.size() } else { 2 }))
                .collect(),
        );
        let r = self.block_noscope(&f.body);
        let frame = self.frame_slots.take().unwrap_or_default();
        self.frames.insert(key.clone(), frame);
        self.scopes.clear();
        self.e("ret");
        let text = self.code.split_off(start);
        self.fn_chunks.push((key, sig.label.clone(), text));
        r
    }

    fn irq_key(&self, line: Option<&Expr>) -> Option<String> {
        match line {
            None => Some("interrupt frame".into()),
            Some(e) => self.const_eval(e).map(|n| format!("interrupt raster({n})")),
        }
    }

    fn declare_interrupt(&mut self, line: Option<&Expr>, pos: Pos) -> R<()> {
        if line.is_some() {
            return Err(Diag::new(pos, "raster interrupts are not available on the Agon (`interrupt frame` is)"));
        }
        let n = match line {
            None => None,
            Some(e) => match self.const_eval(e) {
                Some(n) if (0..=311).contains(&n) => Some(n as u16),
                Some(_) => return Err(Diag::new(e.pos, "raster line must be 0..311")),
                None => return Err(Diag::new(e.pos, "raster line must be a constant")),
            },
        };
        let key = self.irq_key(line).unwrap();
        if self.funcs.contains_key(&key) {
            return Err(Diag::new(pos, format!("`{key}` is defined twice")));
        }
        let label = match n {
            Some(n) => format!("i_raster_{n}"),
            None => "i_frame".to_string(),
        };
        self.funcs.insert(key.clone(), FnSig { label: label.clone(), params: vec![], ret: None, ret_str: None, ret_struct: None });
        self.irqs.push((n, label, key));
        Ok(())
    }

    /// Functions have static frames: one called both from the main program
    /// and from an interrupt handler could be re-entered and corrupted.
    fn check_interrupt_sharing(&mut self) {
        let reach = |root: &str| -> HashSet<String> {
            let mut seen = HashSet::new();
            let mut stack = vec![root.to_string()];
            while let Some(n) = stack.pop() {
                if let Some((_, cs)) = self.calls.get(&n) {
                    for c in cs {
                        if seen.insert(c.clone()) {
                            stack.push(c.clone());
                        }
                    }
                }
            }
            seen
        };
        let main = reach("main");
        let mut irqs = self.irqs.clone();
        if self.funcs.contains_key("sound_tick") {
            irqs.push((None, String::new(), "sound_tick".into()));
        }
        irqs.sort();
        for (_, _, key) in irqs {
            // the handler itself counts too (`sound_tick()` from the main program)
            let mut own = reach(&key);
            own.insert(key.clone());
            let mut shared: Vec<_> = own.intersection(&main).cloned().collect();
            shared.sort();
            if let Some(f) = shared.first() {
                let pos = self.calls.get(&key).map(|c| c.0).unwrap_or_default();
                self.errors.push(Diag::new(
                    pos,
                    format!(
                        "function `{f}` is called both from the main program and from `{key}`; \
                         functions use static frames, so an interrupt would corrupt it (use separate functions)"
                    ),
                ));
            }
        }
    }

    // ---------------------------------------------------------- statements
    fn block(&mut self, body: &[Stmt]) -> R<()> {
        self.scopes.push(HashMap::new());
        let r = self.block_noscope(body);
        self.scopes.pop();
        r
    }

    fn block_noscope(&mut self, body: &[Stmt]) -> R<()> {
        for s in body {
            if let Err(d) = self.stmt(s) {
                self.errors.push(d);
            }
        }
        Ok(())
    }

    /// Does a statement leave itself other than by finishing (a `break` of
    /// an outer loop) or contain inline assembly? Then it stays in place.
    /// A condition with a value known at compile time: `true`, `false`,
    /// constant comparisons, `not`, `and`, `or` of those.
    fn const_cond(&self, e: &Expr) -> Option<bool> {
        match &e.kind {
            ExprKind::Bool(b) => Some(*b),
            ExprKind::Unary(UnOp::Not, x) => self.const_cond(x).map(|b| !b),
            ExprKind::Binary(BinOp::LAnd, a, b) => Some(self.const_cond(a)? && self.const_cond(b)?),
            ExprKind::Binary(BinOp::LOr, a, b) => Some(self.const_cond(a)? || self.const_cond(b)?),
            ExprKind::Binary(op, a, b) if op.is_compare() => {
                let (x, y) = (self.const_eval(a)?, self.const_eval(b)?);
                Some(match op {
                    BinOp::Eq => x == y,
                    BinOp::Ne => x != y,
                    BinOp::Lt => x < y,
                    BinOp::Le => x <= y,
                    BinOp::Gt => x > y,
                    _ => x >= y,
                })
            }
            _ => None,
        }
    }

    fn pinned(s: &Stmt, in_loop: bool) -> bool {
        let all = |b: &[Stmt], l: bool| b.iter().any(|x| Self::pinned(x, l));
        match &s.kind {
            StmtKind::Break => !in_loop,
            StmtKind::Asm(_) => true,
            StmtKind::While { body, .. } | StmtKind::For { body, .. } => all(body, true),
            StmtKind::If { arms, otherwise } => {
                arms.iter().any(|(_, b)| all(b, in_loop)) || otherwise.as_ref().is_some_and(|b| all(b, in_loop))
            }
            _ => false,
        }
    }

    fn stmt(&mut self, s: &Stmt) -> R<()> {
        if !self.outline || self.cur_fn != "main" || Self::pinned(s, false) {
            return self.stmt_inner(s);
        }
        let start = self.code.len();
        let r = self.stmt_inner(s);
        let text = self.code.split_off(start);
        if r.is_err() || asm_size(&text) < OUTLINE_MIN {
            self.code.push_str(&text);
            return r;
        }
        self.outlined += 1;
        let key = format!("main part {}", self.outlined);
        let label = format!("mp_{}", self.outlined);
        self.e(&format!("call {label}"));
        self.fn_chunks.push((key, label.clone(), format!("\n; {label}: part of the main program\n{label}:\n{text}    ret\n")));
        Ok(())
    }

    fn stmt_inner(&mut self, s: &Stmt) -> R<()> {
        self.str_tmp = 0;
        match &s.kind {
            StmtKind::VarDecl { ty, name, array, init, is_const } => {
                let dims = self.decl_dims(array, init)?;
                // `array`: total number of elements over all dimensions
                let array = &dims.map(|(n, sub)| Self::mk_obj(Lay::Prim(Ty::Byte), Some((n, sub))).total().unwrap());
                if self.scopes.is_empty() {
                    // nested block in main program: give it a scope of its own
                    unreachable!("top-level declarations are handled in run()");
                }
                self.check_new_name(name, s.pos)?;
                if *is_const {
                    let sym = self.const_sym(init.as_ref().unwrap(), s.pos)?;
                    self.scopes.last_mut().unwrap().insert(name.clone(), sym);
                    return Ok(());
                }
                let lay0 = match ty {
                    Some(t) => Some(self.resolve_type(t, s.pos)?),
                    None => None,
                };
                if let (Some(Lay::Struct(id)), Some(e)) = (lay0, init) {
                    if self.runtime_struct_list(Lay::Struct(id), &dims, init) {
                        self.comment(s.pos, &format!("local {name}"));
                        self.declare_local_obj(name, Self::mk_obj(Lay::Struct(id), None));
                        let dest = Expr { kind: ExprKind::Name(name.clone()), pos: s.pos };
                        return self.struct_into(&dest, id, e, true);
                    }
                }
                if let Some(Expr { kind: ExprKind::List(items), .. }) = init {
                    // static frame: copy the initial values in on every entry
                    let Some(t) = ty else {
                        return Err(Diag::new(s.pos, "an initialised array needs an element type"));
                    };
                    let lay = self.resolve_type(t, s.pos)?;
                    let n = array.unwrap_or(1);
                    self.comment(s.pos, &format!("local {name}"));
                    let data = self.decl_data(lay, dims, items, s.pos)?;
                    self.n += 1;
                    let tab = format!("ai_{}", self.n);
                    let _ = write!(self.data, "{tab}:\n{data}");
                    let label = self.declare_local_obj(name, Self::mk_obj(lay, dims));
                    self.e(&format!("ld hl,{tab}"));
                    self.e(&format!("ld de,{label}"));
                    self.e(&format!("ld bc,{}", self.lay_size(lay) * n));
                    self.e("ldir");
                    return Ok(());
                }
                let is_string = match ty {
                    Some(t) => self.resolve_type(t, s.pos)? == Lay::Str,
                    None => self.is_str(init.as_ref().unwrap()),
                };
                if is_string {
                    self.comment(s.pos, &format!("local {name}"));
                    if let (Some(e), Some(_)) = (init, array) {
                        let _ = e;
                        return Err(Diag::new(s.pos, "string arrays cannot have an initializer"));
                    }
                    if let Some(e) = init {
                        self.gen_str(e)?;
                    }
                    let label = self.declare_local_obj(name, Self::mk_obj(Lay::Str, dims));
                    match (init, *array) {
                        (Some(_), _) => {
                            self.e(&format!("ld de,{label}"));
                            self.e("call rt_scopy");
                        }
                        (None, None) => {
                            self.e("xor a");
                            self.e(&format!("ld ({label}),a"));
                        }
                        (None, Some(n)) => {
                            // static frame: empty every element on each entry
                            if n > 255 {
                                return Err(Diag::new(s.pos, "local string arrays are limited to 255 elements"));
                            }
                            let l = self.new_label();
                            self.e(&format!("ld hl,{label}"));
                            self.e(&format!("ld de,{STR_SIZE}"));
                            self.e(&format!("ld b,{n}"));
                            self.label(&l);
                            self.e("ld (hl),0");
                            self.e("add hl,de");
                            self.e(&format!("djnz {l}"));
                        }
                    }
                    return Ok(());
                }
                let ty = match ty {
                    Some(t) => match self.resolve_type(t, s.pos)? {
                        Lay::Prim(t) => t,
                        Lay::Str => unreachable!(),
                        Lay::Struct(id) => {
                            self.comment(s.pos, &format!("local {name}"));
                            if let Some(init) = init {
                                if array.is_some() {
                                    return Err(Diag::new(s.pos, "an array of structs takes a `{...}` list"));
                                }
                                self.declare_local_obj(name, Self::mk_obj(Lay::Struct(id), None));
                                let dest = Expr { kind: ExprKind::Name(name.clone()), pos: s.pos };
                                return self.struct_into(&dest, id, init, true);
                            }
                            let label = self.declare_local_obj(name, Self::mk_obj(Lay::Struct(id), dims));
                            // locals live in static frames: re-apply defaults on every entry
                            return self.init_struct(&label, id, *array, s.pos);
                        }
                    },
                    None => {
                        let init = init.as_ref().unwrap();
                        if let Some(id) = self.struct_maker_ty(init) {
                            // `var p = Point(1, 2)`
                            self.comment(s.pos, &format!("local {name}"));
                            self.declare_local_obj(name, Self::mk_obj(Lay::Struct(id), None));
                            let dest = Expr { kind: ExprKind::Name(name.clone()), pos: s.pos };
                            return self.struct_into(&dest, id, init, true);
                        }
                        self.infer_decl(init)?
                    }
                };
                self.comment(s.pos, &format!("local {name}"));
                match init {
                    Some(e) => self.gen_expr(e, ty)?,
                    None if array.is_none() => self.load_imm(0, ty),
                    None => {}
                }
                let label = self.declare_local_obj(name, Self::mk_obj(Lay::Prim(ty), dims));
                if init.is_some() || array.is_none() {
                    self.store(&label, ty);
                }
                Ok(())
            }
            StmtKind::Assign { target, op, value } => {
                self.comment(s.pos, "assign");
                let value = match op {
                    Some(op) => Expr {
                        kind: ExprKind::Binary(*op, Box::new(target.clone()), Box::new(value.clone())),
                        pos: s.pos,
                    },
                    None => value.clone(),
                };
                self.assign(target, &value)
            }
            StmtKind::If { arms, otherwise } => {
                self.comment(s.pos, "if");
                // a condition known now (e.g. `TARGET == TARGET_AGON`): only
                // the arm taken is compiled, so the other may use what this
                // target lacks
                if let Some(k) = arms.iter().position(|(c, _)| self.const_cond(c) != Some(false)) {
                    if self.const_cond(&arms[k].0) == Some(true) && arms[..k].iter().all(|(c, _)| self.const_cond(c) == Some(false)) {
                        return self.block(&arms[k].1);
                    }
                } else {
                    return match otherwise {
                        Some(body) => self.block(body),
                        None => Ok(()),
                    };
                }
                let end = self.new_label();
                for (cond, body) in arms {
                    let next = self.new_label();
                    self.branch_false(cond, &next)?;
                    self.block(body)?;
                    self.e(&format!("jp {end}"));
                    self.label(&next);
                }
                if let Some(body) = otherwise {
                    self.block(body)?;
                }
                self.label(&end);
                Ok(())
            }
            StmtKind::While { cond, body } => {
                self.comment(s.pos, "while");
                // the test at the bottom: one jump per iteration
                let top = self.new_label();
                let test = self.new_label();
                let exit = self.new_label();
                if self.natural(cond)? != Some(Ty::Bool) {
                    return Err(Diag::new(cond.pos, "condition must be `bool` (use a comparison, e.g. `x ~= 0`)"));
                }
                if !matches!(cond.kind, ExprKind::Bool(true)) {
                    self.e(&format!("jp {test}"));
                }
                self.label(&top);
                self.loop_exits.push(exit.clone());
                let r = self.block(body);
                self.loop_exits.pop();
                r?;
                self.label(&test);
                self.branch(cond, &top, true)?;
                self.label(&exit);
                Ok(())
            }
            StmtKind::For { var, start, end, step, body } => self.for_loop(s.pos, var, start, end, step, body),
            StmtKind::Asset { .. } => Err(Diag::new(s.pos, "`asset` declarations must be at the top level")),
            StmtKind::Far(..) => Err(Diag::new(s.pos, "`far` arrays must be declared at the top level")),
            StmtKind::Return(e) => {
                if let Some(id) = self.cur_ret_struct {
                    let Some(e) = e else { return Err(Diag::new(s.pos, "missing return value")) };
                    let dest = Expr { kind: ExprKind::Name("$ret".into()), pos: s.pos };
                    self.struct_into(&dest, id, e, true)?;
                    self.place_hl(&dest)?;
                    self.e("ret");
                    return Ok(());
                }
                if let Some(buf) = self.cur_ret_str.clone() {
                    let Some(e) = e else { return Err(Diag::new(s.pos, "missing return value")) };
                    self.gen_str(e)?;
                    self.e(&format!("ld de,{buf}"));
                    self.e("call rt_scopy");
                    self.e("ret");
                    return Ok(());
                }
                match (self.cur_ret, e) {
                    (None, None) => self.e("jp __main_end"),
                    (None, Some(_)) => return Err(Diag::new(s.pos, "the main program cannot return a value")),
                    (Some(None), None) => self.e("ret"),
                    (Some(None), Some(_)) => {
                        return Err(Diag::new(s.pos, "function has no return type (add `-> type`)"))
                    }
                    (Some(Some(_)), None) => return Err(Diag::new(s.pos, "missing return value")),
                    (Some(Some(t)), Some(e)) => {
                        self.gen_expr(e, t)?;
                        self.e("ret");
                    }
                }
                Ok(())
            }
            StmtKind::Break => {
                let l = self
                    .loop_exits
                    .last()
                    .cloned()
                    .ok_or_else(|| Diag::new(s.pos, "`break` outside of a loop"))?;
                self.e(&format!("jp {l}"));
                Ok(())
            }
            StmtKind::Expr(e) => {
                match &e.kind {
                    ExprKind::Call(name, args) => {
                        self.comment(s.pos, &format!("call {name}"));
                        self.call(name, args, e.pos)?;
                    }
                    ExprKind::MethodCall(obj, m, args) => {
                        self.comment(s.pos, &format!("method {m}"));
                        self.method_call(obj, m, args, e.pos)?;
                    }
                    _ => unreachable!(),
                }
                Ok(())
            }
            StmtKind::Asm(body) => {
                let _ = writeln!(self.code, "    ; line {}: inline asm
    ; asm begin", s.pos.line);
                for line in body.lines() {
                    if line.trim().is_empty() {
                        continue;
                    }
                    self.code.push_str(line);
                    self.code.push('\n');
                }
                Ok(())
            }
        }
    }

    fn for_loop(&mut self, pos: Pos, var: &str, start: &Expr, end: &Expr, step: &Option<Expr>, body: &[Stmt]) -> R<()> {
        self.comment(pos, &format!("for {var}"));
        let step_v = match step {
            None => 1,
            Some(e) => self
                .const_eval(e)
                .ok_or_else(|| Diag::new(e.pos, "`for` step must be a compile-time constant"))?,
        };
        if step_v == 0 {
            return Err(Diag::new(pos, "`for` step cannot be zero"));
        }
        let ty = match join(self.natural(start)?, self.natural(end)?) {
            Some(Ty::Bool) => return Err(Diag::new(pos, "`for` bounds must be integers")),
            Some(t) => t,
            None => {
                let a = self.const_eval(start).unwrap_or(0);
                let b = self.const_eval(end).unwrap_or(0);
                join(Some(literal_ty(a)), Some(literal_ty(b))).unwrap()
            }
        };
        if ty == Ty::Fixed16 {
            return Err(Diag::new(pos, "a `for` loop counts in integers (use `while` for `fixed16`)"));
        }
        if !ty.literal_fits(step_v) {
            return Err(Diag::new(pos, "`for` step does not fit the loop variable type"));
        }
        self.scopes.push(HashMap::new());
        self.gen_expr(start, ty)?;
        let ivar = self.declare_local(var, ty, None);
        self.store(&ivar, ty);
        let end_slot = format!("$end{}", self.n);
        self.gen_expr(end, ty)?;
        let end_lbl = self.declare_local(&end_slot, ty, None);
        self.store(&end_lbl, ty);

        let top = self.new_label();
        let exit = self.new_label();
        // initial check: enter only if i <= end (step > 0) / i >= end (step < 0)
        let op = if step_v > 0 { BinOp::Le } else { BinOp::Ge };
        let cmp = Expr {
            kind: ExprKind::Binary(
                op,
                Box::new(Expr { kind: ExprKind::Name(var.to_string()), pos }),
                Box::new(Expr { kind: ExprKind::Name(end_slot.clone()), pos }),
            ),
            pos,
        };
        // constant bounds: the entry check is known at compile time
        let entered = match (self.const_eval(start), self.const_eval(end)) {
            (Some(a), Some(b)) => Some(if step_v > 0 { a <= b } else { a >= b }),
            _ => None,
        };
        match entered {
            Some(true) => {}
            Some(false) => self.e(&format!("jp {exit}")),
            None => self.branch_false(&cmp, &exit)?,
        }
        let mag = step_v.unsigned_abs() as i64;
        if ty == Ty::Long {
            self.label(&top);
            self.loop_exits.push(exit.clone());
            let r = self.block(body);
            self.loop_exits.pop();
            r?;
            // the distance to the end (unsigned, never negative here):
            // low word in BC, high word in HL; leave when it is below the step
            let (a, b) = if step_v > 0 { (&end_lbl, &ivar) } else { (&ivar, &end_lbl) };
            for i in [
                format!("ld hl,({a})"),
                format!("ld de,({b})"),
                "or a".into(),
                "sbc hl,de".into(),
                "ld c,l".into(),
                "ld b,h".into(),
                format!("ld hl,({a}+2)"),
                format!("ld de,({b}+2)"),
                "sbc hl,de".into(),
                "push hl".into(),
                "ld h,b".into(),
                "ld l,c".into(),
                format!("ld de,{}", mag & 0xFFFF),
                "or a".into(),
                "sbc hl,de".into(),
                "pop hl".into(),
                format!("ld de,{}", mag >> 16),
                "sbc hl,de".into(),
                format!("jp c,{exit}"),
                // i += step
                format!("ld hl,({ivar})"),
                format!("ld de,{}", mask(step_v, ty) & 0xFFFF),
                "add hl,de".into(),
                format!("ld ({ivar}),hl"),
                format!("ld hl,({ivar}+2)"),
                format!("ld de,{}", mask(step_v, ty) >> 16),
                "adc hl,de".into(),
                format!("ld ({ivar}+2),hl"),
                format!("jp {top}"),
            ] {
                self.e(&i);
            }
            self.label(&exit);
            self.scopes.pop();
            return Ok(());
        }
        let end_const = self.const_eval(end);
        let word = ty.size() == 2;
        if mag == 1 && end_const.is_none() {
            // the slot now holds the stop value end + step
            let (r, op) = if word { ("hl", if step_v > 0 { "inc" } else { "dec" }) } else { ("a", if step_v > 0 { "inc" } else { "dec" }) };
            self.e(&format!("ld {r},({end_lbl})"));
            self.e(&format!("{op} {r}"));
            self.e(&format!("ld ({end_lbl}),{r}"));
        }
        self.label(&top);
        self.loop_exits.push(exit.clone());
        let r = self.block(body);
        self.loop_exits.pop();
        r?;
        if mag == 1 {
            // step +-1: advance, then loop while i != end + step
            let op = if step_v > 0 { "inc" } else { "dec" };
            let stop = end_const.map(|v| mask(v + step_v, ty));
            if word {
                self.e(&format!("ld hl,({ivar})"));
                self.e(&format!("{op} hl"));
                self.e(&format!("ld ({ivar}),hl"));
                if let Some(v) = stop {
                    self.e("ld a,l");
                    self.e(&format!("cp {}", v & 0xFF));
                    self.e(&format!("jp nz,{top}"));
                    self.e("ld a,h");
                    self.e(&format!("cp {}", v >> 8));
                } else {
                    self.e(&format!("ld de,({end_lbl})"));
                    self.e("or a");
                    self.e("sbc hl,de");
                }
            } else {
                self.e(&format!("ld a,({ivar})"));
                self.e(&format!("{op} a"));
                self.e(&format!("ld ({ivar}),a"));
                if let Some(v) = stop {
                    self.e(&format!("cp {v}"));
                } else {
                    self.e(&format!("ld hl,{end_lbl}"));
                    self.e("cp (hl)");
                }
            }
            self.e(&format!("jp nz,{top}"));
            self.label(&exit);
            self.scopes.pop();
            return Ok(());
        }
        // remaining = distance to end (unsigned, never negative here)
        let (a, b) = if step_v > 0 { (&end_lbl, &ivar) } else { (&ivar, &end_lbl) };
        if ty.size() == 1 {
            self.e(&format!("ld a,({b})"));
            self.e("ld b,a");
            self.e(&format!("ld a,({a})"));
            self.e("sub b");
            if mag == 1 {
                self.e(&format!("jp z,{exit}"));
            } else {
                self.e(&format!("cp {mag}"));
                self.e(&format!("jp c,{exit}"));
            }
            self.e(&format!("ld a,({ivar})"));
            self.e(&format!("add a,{}", mask(step_v, ty)));
            self.e(&format!("ld ({ivar}),a"));
        } else {
            self.e(&format!("ld hl,({a})"));
            self.e(&format!("ld de,({b})"));
            self.e("or a");
            self.e("sbc hl,de");
            if mag == 1 {
                self.e(&format!("jp z,{exit}"));
            } else {
                self.e(&format!("ld de,{mag}"));
                self.e("or a");
                self.e("sbc hl,de");
                self.e(&format!("jp c,{exit}"));
            }
            self.e(&format!("ld hl,({ivar})"));
            self.e(&format!("ld de,{}", mask(step_v, ty)));
            self.e("add hl,de");
            self.e(&format!("ld ({ivar}),hl"));
        }
        self.e(&format!("jp {top}"));
        self.label(&exit);
        self.scopes.pop();
        Ok(())
    }

    // ------------------------------------------------------------ objects
    fn is_hw(e: &Expr, name: &str) -> bool {
        matches!(&e.kind, ExprKind::Index(b, _) if matches!(&b.kind, ExprKind::Name(n) if n == name))
    }

    /// Layout of a storage expression (variable, array element, field). No code.
    fn obj_of(&self, e: &Expr) -> R<Obj> {
        match &e.kind {
            ExprKind::Name(n) => match self.lookup(n) {
                Some(Sym::Var { obj, .. }) => Ok(obj),
                Some(Sym::Far { lay, len, sub, .. }) => Ok(Obj { lay, len: Some(len), sub }),
                Some(Sym::Const(_) | Sym::FConst(_) | Sym::SConst(_)) => {
                    Err(Diag::new(e.pos, format!("`{n}` is a constant")))
                }
                Some(Sym::Asset { .. }) => {
                    Err(Diag::new(e.pos, format!("`{n}` is an asset (use it with `sprite_load`)")))
                }
                None if n == "memory" || n == "nextreg" || n == "port" => {
                    Err(Diag::new(e.pos, format!("`{n}` must be indexed: `{n}[...]`")))
                }
                None => Err(Diag::new(e.pos, format!("undefined variable `{n}`"))),
            },
            ExprKind::Index(b, _) => {
                if Self::is_hw(e, "nextreg") || Self::is_hw(e, "port") {
                    return Err(Diag::new(e.pos, "`nextreg[...]` and `port[...]` are not available on the Agon"));
                }
                if Self::is_hw(e, "memory") {
                    return Ok(Obj::new(Lay::Prim(Ty::Byte), None));
                }
                let o = self.obj_of(b)?;
                if o.len.is_none() {
                    return Err(Diag::new(e.pos, "indexing something that is not an array"));
                }
                // drop the outermost dimension
                let len = if o.sub[0] > 0 { Some(o.sub[0]) } else { None };
                Ok(Obj { lay: o.lay, len, sub: [o.sub[1], o.sub[2], 0] })
            }
            ExprKind::Field(b, f) => {
                let (id, fd) = self.field(b, f, e.pos)?;
                let _ = id;
                Ok(fd.obj)
            }
            _ if self.struct_maker_ty(e).is_some() => Err(Diag::new(
                e.pos,
                format!("put this `{}` value in a variable first", self.structs[self.struct_maker_ty(e).unwrap()].name),
            )),
            _ => Err(Diag::new(e.pos, "expected a variable, array element or field")),
        }
    }

    fn field(&self, base: &Expr, f: &str, pos: Pos) -> R<(usize, FieldDef)> {
        let o = self.obj_of(base)?;
        let (Lay::Struct(id), None) = (o.lay, o.len) else {
            return Err(Diag::new(pos, format!("`.{f}` used on something that is not a struct")));
        };
        let fd = self.structs[id].fields.iter().find(|x| x.name == f).cloned().ok_or_else(|| {
            let s = &self.structs[id];
            if s.methods.contains_key(f) {
                Diag::new(pos, format!("`{f}` is a method of `{}`; call it with `(...)`", s.name))
            } else {
                Diag::new(pos, format!("`{}` has no field `{f}`", s.name))
            }
        })?;
        Ok((id, fd))
    }

    fn check_index(len: Option<u32>, k: i64, pos: Pos) -> R<()> {
        match len {
            Some(n) if k < 0 || k >= n as i64 => {
                Err(Diag::new(pos, format!("index {k} out of bounds (array has {n} elements)")))
            }
            _ => Ok(()),
        }
    }

    /// Link-time address of a storage expression, if it has one. No code.
    fn static_addr(&self, e: &Expr) -> R<Option<String>> {
        Ok(match &e.kind {
            ExprKind::Name(n) => match self.lookup(n) {
                Some(Sym::Var { label, by_ref: false, .. }) => Some(label),
                _ => None,
            },
            ExprKind::Index(_, i) if Self::is_hw(e, "memory") => match self.const_eval(i) {
                Some(k) if (0..=0xFFFF).contains(&k) => Some(k.to_string()),
                Some(_) => return Err(Diag::new(i.pos, "memory address must be 0..65535")),
                None => None,
            },
            ExprKind::Index(_, _) if Self::is_hw(e, "nextreg") || Self::is_hw(e, "port") => None,
            ExprKind::Index(b, i) => {
                let o = self.obj_of(b)?;
                match self.const_eval(i) {
                    Some(k) => {
                        Self::check_index(o.len, k, i.pos)?;
                        let esz = (self.lay_size(o.lay) * o.inner()) as i64;
                        self.static_addr(b)?.map(|bs| format!("{bs}+{}", k * esz))
                    }
                    None => None,
                }
            }
            ExprKind::Field(b, f) => {
                let (_, fd) = self.field(b, f, e.pos)?;
                self.static_addr(b)?.map(|bs| format!("{bs}+{}", fd.offset))
            }
            _ => None,
        })
    }

    fn add_hl_const(&mut self, n: i64) {
        let n = n & 0xFFFF;
        match n {
            0 => {}
            1..=3 => {
                for _ in 0..n {
                    self.e("inc hl");
                }
            }
            _ => {
                // (DE is free: every caller has its values on the stack)
                self.e(&format!("ld de,{n}"));
                self.e("add hl,de");
            }
        }
    }

    /// `byte(w)` / `byte(w >> 8)` of a 16-bit variable, element or field:
    /// load just the byte wanted into A. false: not this form.
    fn load_word_byte(&mut self, a: &Expr) -> R<bool> {
        let (src, high) = match &a.kind {
            ExprKind::Binary(BinOp::Shr, x, n) if self.const_eval(n) == Some(8) => (&**x, true),
            _ => (a, false),
        };
        if !matches!(self.natural(src)?, Some(Ty::Word | Ty::SWord)) {
            return Ok(false);
        }
        let storage = match &src.kind {
            ExprKind::Name(_) => self.static_addr(src)?.is_some(),
            ExprKind::Field(..) | ExprKind::Index(..) => {
                !(Self::is_hw(src, "memory") || Self::is_hw(src, "nextreg") || Self::is_hw(src, "port")) && self.far_root(src).is_none()
            }
            _ => false,
        };
        if !storage {
            return Ok(false);
        }
        match self.place(src)? {
            Place::Static(addr) => self.e(&format!("ld a,({addr}{})", if high { "+1" } else { "" })),
            Place::Dyn => {
                if high {
                    self.e("inc hl");
                }
                self.e("ld a,(hl)");
            }
        }
        Ok(true)
    }

    /// A byte value that loads into A without touching other registers:
    /// `(label)` of a static byte variable or a constant.
    fn simple_byte(&mut self, i: &Expr) -> R<Option<String>> {
        if self.natural(i)? != Some(Ty::Byte) {
            return Ok(None);
        }
        if let Some(v) = self.const_eval(i) {
            return Ok(Some((v & 0xFF).to_string()));
        }
        if let ExprKind::Name(_) = &i.kind {
            if let Some(a) = self.static_addr(i)? {
                return Ok(Some(format!("({a})")));
            }
        }
        Ok(None)
    }

    /// HL = index expression * element size.
    fn scaled_index(&mut self, i: &Expr, esz: u32) -> R<()> {
        if (!esz.is_power_of_two() || esz >= 4) && esz < 256 && self.natural(i)? == Some(Ty::Byte) {
            // one MLT (written `mul d,e`) for byte index * small element size
            self.gen_expr(i, Ty::Byte)?;
            self.e("ld d,a");
            self.e(&format!("ld e,{esz}"));
            self.e("mul d,e");
            self.e("ex de,hl");
            return Ok(());
        }
        self.gen_expr(i, Ty::Word)?;
        if esz.is_power_of_two() {
            for _ in 0..esz.trailing_zeros() {
                self.e("add hl,hl");
            }
        } else {
            self.e(&format!("ld de,{esz}"));
            self.e("call rt_mul16");
        }
        Ok(())
    }

    /// Locate a storage expression: static address, or address in HL.
    fn place(&mut self, e: &Expr) -> R<Place> {
        if self.far_root(e).is_some() {
            return Err(Diag::new(e.pos, "a `far` array element can only be read or assigned"));
        }
        if let Some(a) = self.static_addr(e)? {
            return Ok(Place::Static(a));
        }
        match &e.kind {
            ExprKind::Name(n) => {
                let Some(Sym::Var { label, .. }) = self.lookup(n) else { unreachable!() };
                self.e(&format!("ld hl,({label})"));
            }
            ExprKind::Index(_, i) if Self::is_hw(e, "memory") => self.gen_expr(i, Ty::Word)?,
            ExprKind::Index(b, i) => {
                let o = self.obj_of(b)?;
                let esz = self.lay_size(o.lay) * o.inner();
                if let Some(k) = self.const_eval(i) {
                    Self::check_index(o.len, k, i.pos)?;
                    self.place_hl(b)?;
                    self.add_hl_const(k * esz as i64);
                } else if let Some(bs) = self.static_addr(b)? {
                    if esz == 1 && self.natural(i)? == Some(Ty::Byte) {
                        self.gen_expr(i, Ty::Byte)?;
                        self.e("ld e,a");
                        self.e("ld d,0");
                        self.e(&format!("ld hl,{bs}"));
                        self.e("add hl,de");
                    } else {
                        self.scaled_index(i, esz)?;
                        self.e(&format!("ld de,{bs}"));
                        self.e("add hl,de");
                    }
                } else if let Some(iv) = self.simple_byte(i)? {
                    // a byte variable or constant as the index: base first
                    self.place_hl(b)?;
                    self.e(&format!("ld a,{iv}"));
                    if esz == 1 {
                        self.e("ld e,a");
                        self.e("ld d,0");
                        self.e("add hl,de");
                    } else if esz < 256 {
                        self.e("ld d,a");
                        self.e(&format!("ld e,{esz}"));
                        self.e("mul d,e");
                        self.e("add hl,de");
                    } else {
                        self.e("push hl");
                        self.scaled_index(i, esz)?;
                        self.e("pop de");
                        self.e("add hl,de");
                    }
                } else {
                    self.scaled_index(i, esz)?;
                    self.e("push hl");
                    self.place_hl(b)?;
                    self.e("pop de");
                    self.e("add hl,de");
                }
            }
            ExprKind::Field(b, f) => {
                let (_, fd) = self.field(b, f, e.pos)?;
                self.place_hl(b)?;
                self.add_hl_const(fd.offset as i64);
            }
            _ => return Err(Diag::new(e.pos, "expected a variable, array element or field")),
        }
        Ok(Place::Dyn)
    }

    /// HL = address of a storage expression.
    fn place_hl(&mut self, e: &Expr) -> R<()> {
        if let Place::Static(a) = self.place(e)? {
            self.e(&format!("ld hl,{a}"));
        }
        Ok(())
    }

    /// Load a primitive storage expression into A/HL; returns its type.
    fn load_obj(&mut self, e: &Expr) -> R<Ty> {
        if self.far_root(e).is_some() {
            let ty = self.far_element(e)?;
            let l = ".lil";
            if ty.size() == 4 {
                // DE:HL = the 4 bytes
                for i in ["ld.lil e,(hl)", "inc.lil hl", "ld.lil d,(hl)", "inc.lil hl", "ld.lil a,(hl)", "inc.lil hl", "ld.lil h,(hl)", "ld l,a", "ex de,hl"] {
                    self.e(i);
                }
                return Ok(ty);
            }
            self.e(&format!("ld{l} a,(hl)"));
            if ty.size() == 2 {
                self.e(&format!("inc{l} hl"));
                self.e(&format!("ld{l} h,(hl)"));
                self.e("ld l,a");
            }
            return Ok(ty);
        }
        let Obj { lay: Lay::Prim(ty), len: None, .. } = self.obj_of(e)? else {
            return Err(Diag::new(e.pos, "not a simple value"));
        };
        match self.place(e)? {
            Place::Static(a) => self.load(&a, ty),
            Place::Dyn if ty.size() == 1 => self.e("ld a,(hl)"),
            Place::Dyn if ty.size() == 4 => {
                self.e("ld e,(hl)");
                self.e("inc hl");
                self.e("ld d,(hl)");
                self.e("inc hl");
                self.e("ld a,(hl)");
                self.e("inc hl");
                self.e("ld h,(hl)");
                self.e("ld l,a");
                self.e("ex de,hl");
            }
            Place::Dyn => {
                self.e("ld a,(hl)");
                self.e("inc hl");
                self.e("ld h,(hl)");
                self.e("ld l,a");
            }
        }
        Ok(ty)
    }

    fn assign(&mut self, target: &Expr, value: &Expr) -> R<()> {
        let obj = self.obj_of(target)?;
        if obj.len.is_some() && self.far_root(target).is_none() {
            return Err(Diag::new(target.pos, "cannot assign to a whole array"));
        }
        if let (true, Obj { lay: Lay::Struct(id), len: None, .. }) = (self.far_root(target).is_some(), obj) {
            return self.struct_into(target, id, value, false);
        }
        if let (true, Obj { lay: Lay::Str, len: None, .. }) = (self.far_root(target).is_some(), obj) {
            // a `far` string: the value in a temporary (cut to its size), then copied
            let t = self.str_temp();
            self.gen_str(value)?;
            self.e(&format!("ld de,{t}"));
            self.e("call rt_scopy");
            self.e(&format!("ld hl,{t}"));
            return self.copy_hl_to(target, STR_SIZE);
        }
        if self.far_root(target).is_some() {
            let Obj { lay: Lay::Prim(ty), len: None, .. } = obj else {
                // the error message
                return self.far_element(target).map(|_| ());
            };
            self.gen_expr(value, ty)?;
            self.push(ty);
            self.far_element(target)?;
            let l = ".lil";
            if ty.size() == 1 {
                self.e("pop af");
                self.e(&format!("ld{l} (hl),a"));
            } else {
                // pushed as DE (high word, 4 bytes only) then HL
                for w in 0..ty.size() / 2 {
                    if w > 0 {
                        self.e(&format!("inc{l} hl"));
                    }
                    self.e("pop de");
                    self.e(&format!("ld{l} (hl),e"));
                    self.e(&format!("inc{l} hl"));
                    self.e(&format!("ld{l} (hl),d"));
                }
            }
            return Ok(());
        }
        match obj.lay {
            Lay::Prim(ty) => {
                if let Some(a) = self.static_addr(target)? {
                    self.gen_expr(value, ty)?;
                    self.store(&a, ty);
                    return Ok(());
                }
                if self.update_in_place(target, value, ty)? {
                    return Ok(());
                }
                // constant or plain variable of the same type: address first
                let cv = if matches!(ty, Ty::Byte | Ty::SByte | Ty::Word | Ty::SWord) { self.const_eval(value).filter(|&v| ty.literal_fits(v)) } else { None };
                let simple = match &value.kind {
                    ExprKind::Name(_) if self.natural(value)? == Some(ty) => self.static_addr(value)?,
                    _ => None,
                };
                if cv.is_some() || simple.is_some() {
                    self.place(target)?;
                    match (cv, ty.size()) {
                        (Some(v), 1) => self.e(&format!("ld (hl),{}", mask(v, ty))),
                        (Some(v), _) => {
                            let v = mask(v, ty);
                            self.e(&format!("ld (hl),{}", v & 0xFF));
                            self.e("inc hl");
                            self.e(&format!("ld (hl),{}", v >> 8));
                        }
                        (None, 1) => {
                            self.e(&format!("ld a,({})", simple.unwrap()));
                            self.e("ld (hl),a");
                        }
                        (None, 4) => {
                            let src = simple.unwrap();
                            for half in ["", "+2"] {
                                self.e(&format!("ld de,({src}{half})"));
                                self.e("ld (hl),e");
                                self.e("inc hl");
                                self.e("ld (hl),d");
                                if half.is_empty() {
                                    self.e("inc hl");
                                }
                            }
                        }
                        (None, _) => {
                            self.e(&format!("ld de,({})", simple.unwrap()));
                            self.e("ld (hl),e");
                            self.e("inc hl");
                            self.e("ld (hl),d");
                        }
                    }
                    return Ok(());
                }
                self.gen_expr(value, ty)?;
                self.push(ty);
                self.place(target)?;
                if ty.size() == 1 {
                    self.e("pop af");
                    self.e("ld (hl),a");
                } else if ty.size() == 4 {
                    for k in 0..2 {
                        self.e("pop bc");
                        self.e("ld (hl),c");
                        self.e("inc hl");
                        self.e("ld (hl),b");
                        if k == 0 {
                            self.e("inc hl");
                        }
                    }
                } else {
                    self.e("pop de");
                    self.e("ld (hl),e");
                    self.e("inc hl");
                    self.e("ld (hl),d");
                }
            }
            Lay::Str => {
                // `s = s .. a .. b`: append to s itself, no temporary copy
                // (only if nothing on the right can call a function, which
                // could change s first)
                let mut parts = Vec::new();
                concat_parts(value, &mut parts);
                if parts.len() > 1 && same_expr(parts[0], target) && parts[1..].iter().all(|p| no_calls(p)) {
                    if let Some(a) = self.static_addr(target)? {
                        for p in &parts[1..] {
                            self.gen_append(&a, p)?;
                        }
                        return Ok(());
                    }
                }
                self.gen_str(value)?;
                if let Some(a) = self.static_addr(target)? {
                    self.e(&format!("ld de,{a}"));
                } else {
                    self.e("push hl");
                    self.place_hl(target)?;
                    self.e("ex de,hl");
                    self.e("pop hl");
                }
                self.e("call rt_scopy");
            }
            Lay::Struct(id) => self.struct_into(target, id, value, false)?,
        }
        Ok(())
    }

    /// `t += x` (also -= &= |= ~=) on an element or field: its address is
    /// worked out once and the value changed in memory. false: not this form.
    fn update_in_place(&mut self, target: &Expr, value: &Expr, ty: Ty) -> R<bool> {
        // t = -t
        if let ExprKind::Unary(UnOp::Neg, x) = &value.kind {
            if !same_expr(x, target) || !matches!(ty, Ty::SByte | Ty::SWord | Ty::Fixed | Ty::Byte | Ty::Word) {
                return Ok(false);
            }
            self.place(target)?;
            if ty.size() == 1 {
                self.e("ld a,(hl)");
                self.e("neg");
                self.e("ld (hl),a");
            } else {
                self.e("xor a");
                self.e("sub (hl)");
                self.e("ld (hl),a");
                self.e("inc hl");
                self.e("ld a,0");
                self.e("sbc a,(hl)");
                self.e("ld (hl),a");
            }
            return Ok(true);
        }
        let ExprKind::Binary(op, l, r) = &value.kind else { return Ok(false) };
        if self.update_field_by_field(target, *op, l, r, ty)? {
            return Ok(true);
        }
        let op = *op;
        if !matches!(op, BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor) || !same_expr(l, target) {
            return Ok(false);
        }
        if !matches!(ty, Ty::Byte | Ty::SByte | Ty::Word | Ty::SWord | Ty::Fixed) {
            return Ok(false);
        }
        let rt = self.natural(r)?;
        let int = ty != Ty::Fixed;
        // a constant (integers), or a value of the same size after widening
        let k = if int { self.const_eval(r).filter(|&v| ty.literal_fits(v) || (op == BinOp::Sub && ty.literal_fits(-v))) } else { None };
        let rty = match (k, rt) {
            (Some(_), _) => ty,
            (None, Some(t)) => {
                let j = join(Some(ty), Some(t)).unwrap();
                let fixed_ok = (ty == Ty::Fixed) == (j == Ty::Fixed);
                if j.size() != ty.size() || j == Ty::Bool || !fixed_ok || (!int && !matches!(op, BinOp::Add | BinOp::Sub)) {
                    return Ok(false);
                }
                j
            }
            (None, None) => return Ok(false),
        };
        let mn = match op {
            BinOp::Add => "add a,",
            BinOp::Sub => "sub ",
            BinOp::And => "and ",
            BinOp::Or => "or ",
            _ => "xor ",
        };
        if ty.size() == 1 {
            match k {
                Some(v) => {
                    self.place(target)?;
                    let v = v & 0xFF;
                    if (op == BinOp::Add && v == 1) || (op == BinOp::Sub && v == 255) {
                        self.e("inc (hl)");
                    } else if (op == BinOp::Sub && v == 1) || (op == BinOp::Add && v == 255) {
                        self.e("dec (hl)");
                    } else {
                        self.e("ld a,(hl)");
                        self.e(&format!("{mn}{v}"));
                        self.e("ld (hl),a");
                    }
                }
                None => {
                    self.gen_expr(r, rty)?;
                    self.e("push af");
                    self.place(target)?;
                    self.e("pop bc");
                    self.e("ld a,(hl)");
                    self.e(&format!("{mn}b"));
                    self.e("ld (hl),a");
                }
            }
            return Ok(true);
        }
        // 16 bits
        if let Some(v) = k {
            let v = if op == BinOp::Sub { -v } else { v } & 0xFFFF;
            self.place(target)?;
            match op {
                BinOp::Add | BinOp::Sub if v == 1 => {
                    let done = self.new_label();
                    self.e("inc (hl)");
                    self.e(&format!("jr nz,{done}"));
                    self.e("inc hl");
                    self.e("inc (hl)");
                    self.label(&done);
                }
                BinOp::Add | BinOp::Sub => {
                    self.e("ld e,(hl)");
                    self.e("inc hl");
                    self.e("ld d,(hl)");
                    self.e("ex de,hl");
                    self.e(&format!("ld bc,{v}"));
                    self.e("add hl,bc");
                    self.e("ex de,hl");
                    self.e("ld (hl),d");
                    self.e("dec hl");
                    self.e("ld (hl),e");
                }
                _ => {
                    for (k, part) in [v & 0xFF, v >> 8].into_iter().enumerate() {
                        if k == 1 {
                            self.e("inc hl");
                        }
                        self.e("ld a,(hl)");
                        self.e(&format!("{mn}{part}"));
                        self.e("ld (hl),a");
                    }
                }
            }
            return Ok(true);
        }
        self.gen_expr(r, rty)?;
        self.e("push hl");
        self.place(target)?;
        self.e("pop de");
        match op {
            BinOp::Add => {
                self.e("ld c,(hl)");
                self.e("inc hl");
                self.e("ld b,(hl)");
                self.e("ex de,hl");
                self.e("add hl,bc");
                self.e("ex de,hl");
                self.e("ld (hl),d");
                self.e("dec hl");
                self.e("ld (hl),e");
            }
            BinOp::Sub => {
                self.e("ld c,(hl)");
                self.e("inc hl");
                self.e("ld b,(hl)");
                self.e("push hl");
                self.e("ld h,b");
                self.e("ld l,c");
                self.e("or a");
                self.e("sbc hl,de");
                self.e("ex de,hl");
                self.e("pop hl");
                self.e("ld (hl),d");
                self.e("dec hl");
                self.e("ld (hl),e");
            }
            _ => {
                for reg in ["e", "d"] {
                    if reg == "d" {
                        self.e("inc hl");
                    }
                    self.e("ld a,(hl)");
                    self.e(&format!("{mn}{reg}"));
                    self.e("ld (hl),a");
                }
            }
        }
        Ok(true)
    }

    /// `o.x += o.dx` (also -= &= |= and xor): both fields of the same
    /// element, whose address is worked out once. false: not this form.
    fn update_field_by_field(&mut self, target: &Expr, op: BinOp, l: &Expr, r: &Expr, ty: Ty) -> R<bool> {
        if !matches!(op, BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor) || !same_expr(l, target) {
            return Ok(false);
        }
        let (ExprKind::Field(tb, tf), ExprKind::Field(rb, rf)) = (&target.kind, &r.kind) else { return Ok(false) };
        if !same_expr(tb, rb) || self.static_addr(tb)?.is_some() || self.far_root(target).is_some() {
            return Ok(false);
        }
        let Some(rt) = self.natural(r)? else { return Ok(false) };
        let int = |t: Ty| matches!(t, Ty::Byte | Ty::SByte | Ty::Word | Ty::SWord);
        let ok = (int(ty) && int(rt) && rt.size() <= ty.size()) || (ty == Ty::Fixed && rt == Ty::Fixed && matches!(op, BinOp::Add | BinOp::Sub));
        if !ok {
            return Ok(false);
        }
        let (_, tfd) = self.field(tb, tf, target.pos)?;
        let (_, rfd) = self.field(rb, rf, r.pos)?;
        self.place_hl(tb)?;
        // the other field into C (B: high byte, sign-extended for sbyte)
        if rfd.offset > 0 {
            // DE = HL + offset
            self.e(&format!("ld de,{}", rfd.offset));
            self.e("ex de,hl");
            self.e("add hl,de");
            self.e("ex de,hl");
        } else {
            self.e("ld d,h");
            self.e("ld e,l");
        }
        self.e("ld a,(de)");
        self.e("ld c,a");
        if ty.size() == 2 {
            if rt.size() == 2 {
                self.e("inc de");
                self.e("ld a,(de)");
                self.e("ld b,a");
            } else if rt.signed() {
                self.e("rla");
                self.e("sbc a,a");
                self.e("ld b,a");
            } else {
                self.e("ld b,0");
            }
        }
        self.add_hl_const(tfd.offset as i64);
        let (lo, hi) = match op {
            BinOp::Add => ("add a,c", "adc a,b"),
            BinOp::Sub => ("sub c", "sbc a,b"),
            BinOp::And => ("and c", "and b"),
            BinOp::Or => ("or c", "or b"),
            _ => ("xor c", "xor b"),
        };
        self.e("ld a,(hl)");
        self.e(lo);
        self.e("ld (hl),a");
        if ty.size() == 2 {
            self.e("inc hl");
            self.e("ld a,(hl)");
            self.e(hi);
            self.e("ld (hl),a");
        }
        Ok(true)
    }

    // ------------------------------------------------------- loads/stores
    fn load_imm(&mut self, v: i64, ty: Ty) {
        if ty.size() == 1 {
            if v & 0xFF == 0 {
                self.e("xor a");
            } else {
                self.e(&format!("ld a,{}", v & 0xFF));
            }
        } else if ty.size() == 2 {
            self.e(&format!("ld hl,{}", v & 0xFFFF));
        } else {
            let v = mask(v, ty);
            self.e(&format!("ld hl,{}", v & 0xFFFF));
            self.e(&format!("ld de,{}", v >> 16));
        }
    }
    fn load(&mut self, label: &str, ty: Ty) {
        match ty.size() {
            1 => self.e(&format!("ld a,({label})")),
            2 => self.e(&format!("ld hl,({label})")),
            _ => {
                self.e(&format!("ld hl,({label})"));
                self.e(&format!("ld de,({label}+2)"));
            }
        }
    }
    fn store(&mut self, label: &str, ty: Ty) {
        match ty.size() {
            1 => self.e(&format!("ld ({label}),a")),
            2 => self.e(&format!("ld ({label}),hl")),
            _ => {
                self.e(&format!("ld ({label}),hl"));
                self.e(&format!("ld ({label}+2),de"));
            }
        }
    }
    fn push(&mut self, ty: Ty) {
        match ty.size() {
            1 => self.e("push af"),
            2 => self.e("push hl"),
            _ => {
                self.e("push de");
                self.e("push hl");
            }
        }
    }
    fn pop(&mut self, ty: Ty) {
        match ty.size() {
            1 => self.e("pop af"),
            2 => self.e("pop hl"),
            _ => {
                self.e("pop hl");
                self.e("pop de");
            }
        }
    }
    /// Call a 32-bit runtime routine.
    fn call32(&mut self, routine: &str) {
        self.uses_long = true;
        self.e(&format!("call {routine}"));
    }

    /// Convert the value in A/HL from `from` to `to` (truncating if needed).
    fn convert(&mut self, from: Ty, to: Ty) {
        match (from.size(), to.size()) {
            (1, 2) => {
                self.e("ld l,a");
                if from.signed() {
                    self.e("rla");
                    self.e("sbc a,a");
                    self.e("ld h,a");
                } else {
                    self.e("ld h,0");
                }
            }
            (2, 1) | (4, 1) => self.e("ld a,l"),
            (1, 4) | (2, 4) => {
                if from.size() == 1 {
                    self.convert(from, Ty::int(2, from.signed()));
                }
                if from.signed() {
                    self.e("ld a,h");
                    self.e("rla");
                    self.e("sbc a,a");
                    self.e("ld e,a");
                    self.e("ld d,a");
                } else {
                    self.e("ld de,0");
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------- type queries
    fn const_eval(&self, e: &Expr) -> Option<i64> {
        match &e.kind {
            ExprKind::Int(v) => Some(*v),
            ExprKind::Name(n) => match self.lookup(n) {
                Some(Sym::Const(v)) => Some(v),
                _ => None,
            },
            ExprKind::Unary(UnOp::Neg, x) => self.const_eval(x).map(|v| -v),
            ExprKind::Unary(UnOp::BitNot, x) => self.const_eval(x).map(|v| !v),
            ExprKind::Binary(op, l, r) if !op.is_compare() && !op.is_logic() => {
                let a = self.const_eval(l)?;
                let b = self.const_eval(r)?;
                Some(match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a.checked_mul(b)?,
                    BinOp::Div if b != 0 => a / b,
                    BinOp::Mod if b != 0 => a % b,
                    BinOp::And => a & b,
                    BinOp::Or => a | b,
                    BinOp::Xor => a ^ b,
                    BinOp::Shl if (0..32).contains(&b) => a << b,
                    BinOp::Shr if (0..32).contains(&b) => a >> b,
                    _ => return None,
                })
            }
            ExprKind::Call(n, args) if (n == "image_width" || n == "image_height") && args.len() == 1 => {
                let (_, w, h) = self.image_arg(&args[0]).ok()?;
                Some(if n == "image_width" { w } else { h } as i64)
            }
            ExprKind::Call(n, args) if (n == "rgb" || n == "rgb9") && args.len() == 3 => {
                let v: Option<Vec<i64>> = args.iter().map(|a| self.const_eval(a)).collect();
                let v = v?;
                Some(if n == "rgb" {
                    (v[0] & 7) << 5 | (v[1] & 7) << 2 | v[2] & 3
                } else {
                    (v[0] & 7) << 6 | (v[1] & 7) << 3 | v[2] & 7
                })
            }
            ExprKind::Call(n, args) if matches!(n.as_str(), "abs" | "min" | "max" | "clamp") => {
                let v: Option<Vec<i64>> = args.iter().map(|a| self.const_eval(a)).collect();
                let v = v?;
                match (n.as_str(), v.as_slice()) {
                    ("abs", [a]) => Some(a.abs()),
                    ("min", [a, b]) => Some(*a.min(b)),
                    ("max", [a, b]) => Some(*a.max(b)),
                    ("clamp", [x, lo, hi]) => Some(*x.max(lo).min(hi)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The type an expression has on its own; `None` for untyped integer
    /// constants (which adapt to the context).
    fn natural(&self, e: &Expr) -> R<Option<Ty>> {
        Ok(match &e.kind {
            ExprKind::Int(_) => None,
            ExprKind::Fixed(v) => Some(fixed_kind(*v)),
            ExprKind::Name(n) if matches!(self.lookup(n), Some(Sym::FConst(_))) => {
                let Some(Sym::FConst(v)) = self.lookup(n) else { unreachable!() };
                Some(fixed_kind(v))
            }
            ExprKind::Name(n) if matches!(self.lookup(n), Some(Sym::SConst(_))) => {
                return Err(Diag::new(e.pos, "a string cannot be used as a number here"))
            }
            ExprKind::Bool(_) => Some(Ty::Bool),
            ExprKind::Str(_) => return Err(Diag::new(e.pos, "a string cannot be used as a number here")),
            ExprKind::List(_) => {
                return Err(Diag::new(e.pos, "a `{...}` list is only allowed as an array initializer"));
            }
            ExprKind::Binary(BinOp::Concat, ..) => {
                return Err(Diag::new(e.pos, "a string cannot be used as a number here"))
            }
            ExprKind::Name(n) if matches!(self.lookup(n), Some(Sym::Const(_))) => None,
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) => match self.obj_of(e)? {
                Obj { lay: Lay::Prim(t), len: None, .. } => Some(t),
                Obj { len: Some(_), .. } => return Err(Diag::new(e.pos, "array used without an index")),
                Obj { lay: Lay::Str, .. } => return Err(Diag::new(e.pos, "a string cannot be used as a number here")),
                Obj { lay, .. } => {
                    return Err(Diag::new(e.pos, format!("a whole `{}` cannot be used as a value here", self.lay_name(lay))))
                }
            },
            ExprKind::MethodCall(obj, m, _) => {
                let key = self.method_key(obj, m, e.pos)?;
                match self.funcs[&key].ret {
                    Some(t) => Some(t),
                    None => return Err(Diag::new(e.pos, format!("method `{key}` does not return a value"))),
                }
            }
            ExprKind::Call(n, args) => {
                if let Some(t) = Ty::from_name(n) {
                    Some(t)
                } else if self.funcs.get(n).is_some_and(|f| f.ret_str.is_some()) {
                    return Err(Diag::new(e.pos, format!("`{n}` returns a string, not a number")));
                } else if let Some((id, _)) = self.funcs.get(n).and_then(|f| f.ret_struct.clone()) {
                    return Err(Diag::new(e.pos, format!("`{n}` returns a `{}`, not a number", self.structs[id].name)));
                } else if let Some(f) = self.funcs.get(n) {
                    match f.ret {
                        Some(t) => Some(t),
                        None => return Err(Diag::new(e.pos, format!("function `{n}` does not return a value"))),
                    }
                } else if n == "key" {
                    Some(Ty::Bool)
                } else if n == "kempston" {
                    Some(Ty::Byte)
                } else if n == "frames" {
                    Some(Ty::Word)
                } else if n == "point" {
                    Some(Ty::Byte)
                } else if n == "sample_playing" || n == "music_playing" {
                    Some(Ty::Bool)
                } else if matches!(n.as_str(), "addr" | "random" | "image_width" | "image_height" | "layer2_width" | "layer2_height") {
                    Some(Ty::Word)
                } else if n == "any_key" {
                    Some(Ty::Bool)
                } else if matches!(n.as_str(), "abs" | "min" | "max" | "clamp") {
                    let mut t = None;
                    for a in args {
                        t = join(t, self.natural(a)?);
                    }
                    if t == Some(Ty::Bool) {
                        return Err(Diag::new(e.pos, format!("`{n}` of `bool`")));
                    }
                    t
                } else if n == "sqrt" {
                    match args.first().map(|a| self.natural(a)).transpose()?.flatten() {
                        Some(Ty::Fixed) => Some(Ty::Fixed),
                        _ => Some(Ty::Byte),
                    }
                } else if n == "sin" || n == "cos" {
                    Some(Ty::Fixed)
                } else if n == "atan2" {
                    Some(Ty::Byte)
                } else if n == "note_period" {
                    Some(Ty::Word)
                } else if n == "round" || n == "val" {
                    Some(Ty::SWord)
                } else if matches!(n.as_str(), "len" | "find" | "asc") {
                    Some(Ty::Byte)
                } else if matches!(n.as_str(), "sub" | "chr" | "str" | "upper" | "lower") {
                    return Err(Diag::new(e.pos, format!("`{n}` returns a string, not a number")));
                } else if INTRINSICS.contains(&n.as_str()) {
                    return Err(Diag::new(e.pos, format!("`{n}` does not return a value")));
                } else if self.struct_ids.contains_key(n) {
                    return Err(Diag::new(
                        e.pos,
                        format!("`{n}(...)` makes a `{n}`: use it in a declaration, assignment, `return` or as an argument"),
                    ));
                } else {
                    return Err(Diag::new(e.pos, format!("undefined function `{n}`")));
                }
            }
            ExprKind::Unary(UnOp::Not, _) => Some(Ty::Bool),
            ExprKind::Unary(_, x) => self.natural(x)?,
            ExprKind::Binary(op, l, r) => {
                if op.is_compare() || op.is_logic() {
                    Some(Ty::Bool)
                } else if matches!(op, BinOp::Shl | BinOp::Shr) {
                    // `1 << v`: a constant shifted by a variable has the
                    // constant's natural type (and widens to the destination)
                    match self.natural(l)? {
                        None if self.const_eval(e).is_none() => {
                            Some(literal_ty(self.const_eval(l).unwrap_or(0)))
                        }
                        t => t,
                    }
                } else {
                    let (a, b) = (self.natural(l)?, self.natural(r)?);
                    if a == Some(Ty::Bool) || b == Some(Ty::Bool) {
                        return Err(Diag::new(e.pos, "arithmetic on `bool` values"));
                    }
                    join(a, b)
                }
            }
        })
    }

    // --------------------------------------------------------- expressions
    /// Generate code leaving the value of `e`, converted to `want`, in A
    /// (8-bit / bool) or HL (16-bit).
    fn gen_expr(&mut self, e: &Expr, want: Ty) -> R<()> {
        let nat = self.natural(e)?;
        if want == Ty::Bool {
            if nat != Some(Ty::Bool) {
                return Err(Diag::new(e.pos, format!("expected `bool`, found `{}` (use a comparison, e.g. `x ~= 0`)", nat.map_or("integer", |t| t.name()))));
            }
            return self.gen_bool(e);
        }
        if nat == Some(Ty::Bool) {
            return Err(Diag::new(e.pos, format!("expected `{}`, found `bool`", want.name())));
        }
        if want.is_wide() {
            return self.gen_wide(e, want, nat);
        }
        if want == Ty::Fixed {
            return self.gen_fixed(e, nat);
        }
        if nat == Some(Ty::Fixed) {
            return Err(Diag::new(
                e.pos,
                format!("expected `{}`, found `fixed` (convert with `{}(x)` or `round(x)`)", want.name(), want.name()),
            ));
        }
        if let Some(v) = self.const_eval(e) {
            if !want.literal_fits(v) {
                return Err(Diag::new(e.pos, format!("constant {v} does not fit in `{}`", want.name())));
            }
            self.load_imm(v, want);
            return Ok(());
        }
        let Some(nat) = nat else {
            return Err(Diag::new(e.pos, "invalid constant expression (division by zero or overflow?)"));
        };
        if nat.size() > want.size() {
            return Err(Diag::new(
                e.pos,
                format!("cannot implicitly narrow `{}` to `{}` (use `{}(...)`)", nat.name(), want.name(), want.name()),
            ));
        }
        match &e.kind {
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) => {
                let ty = self.load_obj(e)?;
                self.convert(ty, want);
            }
            ExprKind::Call(n, args) => {
                let ty = self.call(n, args, e.pos)?.expect("checked by natural()");
                self.convert(ty, want);
            }
            ExprKind::MethodCall(obj, m, args) => {
                let ty = self.method_call(obj, m, args, e.pos)?.expect("checked by natural()");
                self.convert(ty, want);
            }
            ExprKind::Unary(op, x) => {
                let ty = Ty::int(want.size(), nat.signed() || want.signed());
                self.gen_expr(x, ty)?;
                match (op, ty.size()) {
                    (UnOp::Neg, 1) => self.e("neg"),
                    (UnOp::BitNot, 1) => self.e("cpl"),
                    (UnOp::Neg, _) => {
                        self.e("xor a");
                        self.e("sub l");
                        self.e("ld l,a");
                        self.e("sbc a,a");
                        self.e("sub h");
                        self.e("ld h,a");
                    }
                    (UnOp::BitNot, _) => {
                        self.e("ld a,h");
                        self.e("cpl");
                        self.e("ld h,a");
                        self.e("ld a,l");
                        self.e("cpl");
                        self.e("ld l,a");
                    }
                    (UnOp::Not, _) => unreachable!(),
                }
            }
            ExprKind::Binary(op, l, r) => {
                let ty = Ty::int(want.size(), nat.signed() || want.signed());
                self.gen_arith(*op, l, r, ty, e.pos)?;
            }
            ExprKind::Int(_) | ExprKind::Fixed(_) | ExprKind::Bool(_) | ExprKind::Str(_) | ExprKind::List(_) => {
                unreachable!()
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------- strings
    /// Is `e` a string-valued expression?
    fn is_str(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Str(_) | ExprKind::Binary(BinOp::Concat, ..) => true,
            ExprKind::Name(n) if matches!(self.lookup(n), Some(Sym::SConst(_))) => true,
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) => {
                matches!(self.obj_of(e), Ok(Obj { lay: Lay::Str, len: None, .. }))
            }
            ExprKind::Call(n, _) => {
                matches!(n.as_str(), "sub" | "chr" | "str" | "upper" | "lower")
                    || self.funcs.get(n).is_some_and(|f| f.ret_str.is_some())
            }
            ExprKind::MethodCall(obj, m, _) => self
                .method_key(obj, m, e.pos)
                .ok()
                .is_some_and(|k| self.funcs[&k].ret_str.is_some()),
            _ => false,
        }
    }

    /// A fresh string temporary for the current statement (per function,
    /// so calls made while evaluating do not clobber it).
    fn str_temp(&mut self) -> String {
        let l = format!("t_{}_{}", Self::safe(&self.cur_fn), self.str_tmp);
        self.str_tmp += 1;
        if self.str_tmps.insert(l.clone()) {
            self.alloc_bytes(&l, STR_SIZE);
        }
        l
    }

    fn pstring_label(&mut self, s: &str, pos: Pos) -> R<String> {
        // literals may be up to 255 characters (print, play, find ...);
        // copying one into a string variable keeps the first STR_CAP
        if s.len() > 255 {
            return Err(Diag::new(pos, "string literal longer than 255 characters"));
        }
        if let Some(l) = self.pstrings.get(s) {
            return Ok(l.clone());
        }
        let l = format!("ps_{}", self.pstrings.len());
        self.pstrings.insert(s.to_string(), l.clone());
        Ok(l)
    }

    /// HL = address of the (length-prefixed) string value of `e`.
    fn gen_str(&mut self, e: &Expr) -> R<()> {
        match &e.kind {
            ExprKind::Str(s) => {
                let l = self.pstring_label(s, e.pos)?;
                self.e(&format!("ld hl,{l}"));
            }
            ExprKind::Name(n) if matches!(self.lookup(n), Some(Sym::SConst(_))) => {
                let Some(Sym::SConst(t)) = self.lookup(n) else { unreachable!() };
                let l = self.pstring_label(&t, e.pos)?;
                self.e(&format!("ld hl,{l}"));
            }
            ExprKind::Index(..) | ExprKind::Field(..) if self.is_str(e) && self.far_root(e).is_some() => {
                // a `far` string: copied into a temporary first
                if self.obj_of(e)?.len.is_some() {
                    return Err(Diag::new(e.pos, "use every index of a `far` array: one element at a time"));
                }
                let t = self.str_temp();
                self.far_addr(e)?;
                self.e(&format!("ld.lil de,{t}"));
                self.e(&format!("ld.lil bc,{STR_SIZE}"));
                self.e("ldir.lil");
                self.e(&format!("ld hl,{t}"));
            }
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) if self.is_str(e) => self.place_hl(e)?,
            ExprKind::Binary(BinOp::Concat, ..) => {
                let t = self.str_temp();
                self.gen_str_into(&t, e)?;
                self.e(&format!("ld hl,{t}"));
            }
            ExprKind::Call(n, args) if matches!(n.as_str(), "sub" | "chr" | "str" | "upper" | "lower") => {
                let argc = |k: usize| -> R<()> {
                    if args.len() == k {
                        Ok(())
                    } else {
                        Err(Diag::new(e.pos, format!("`{n}` expects {k} argument(s), got {}", args.len())))
                    }
                };
                let t = self.str_temp();
                match n.as_str() {
                    "str" => {
                        argc(1)?;
                        self.gen_str_into(&t, &args[0])?;
                    }
                    "chr" => {
                        argc(1)?;
                        self.gen_expr(&args[0], Ty::Byte)?;
                        self.e(&format!("ld de,{t}"));
                        self.e("ld c,a");
                        self.e("xor a");
                        self.e("ld (de),a");
                        self.e("ld a,c");
                        self.e("call rt_sapp_chr");
                    }
                    "sub" => {
                        // sub(s, from, count), 0-based
                        argc(3)?;
                        self.gen_expr(&args[2], Ty::Byte)?;
                        self.e("push af");
                        self.gen_expr(&args[1], Ty::Byte)?;
                        self.e("push af");
                        self.gen_str(&args[0])?;
                        self.e("pop af");
                        self.e("ld b,a");
                        self.e("pop af");
                        self.e("ld c,a");
                        self.e(&format!("ld de,{t}"));
                        self.e("call rt_ssub");
                    }
                    _ => {
                        argc(1)?;
                        self.gen_str(&args[0])?;
                        self.e(&format!("ld de,{t}"));
                        self.e("call rt_scopy");
                        self.e(&format!("ld hl,{t}"));
                        self.e(if n == "upper" { "call rt_supper" } else { "call rt_slower" });
                    }
                }
                self.e(&format!("ld hl,{t}"));
            }
            ExprKind::Call(n, args) if self.funcs.get(n).is_some_and(|f| f.ret_str.is_some()) => {
                self.call(n, args, e.pos)?;
                let buf = self.funcs[n].ret_str.clone().unwrap();
                self.e(&format!("ld hl,{buf}"));
            }
            ExprKind::MethodCall(obj, m, args) if self.is_str(e) => {
                let key = self.method_key(obj, m, e.pos)?;
                self.method_call(obj, m, args, e.pos)?;
                let buf = self.funcs[&key].ret_str.clone().unwrap();
                self.e(&format!("ld hl,{buf}"));
            }
            _ => {
                let what = match self.natural(e) {
                    Ok(Some(t)) => format!("`{}`", t.name()),
                    _ => "a number".into(),
                };
                return Err(Diag::new(e.pos, format!("expected a string, found {what} (use `str(x)`)")));
            }
        }
        Ok(())
    }

    /// Build the string value of `e` (string or number) in buffer `t`.
    fn gen_str_into(&mut self, t: &str, e: &Expr) -> R<()> {
        match &e.kind {
            ExprKind::Binary(BinOp::Concat, l, r) => {
                self.gen_str_into(t, l)?;
                self.gen_append(t, r)
            }
            _ if self.is_str(e) => {
                self.gen_str(e)?;
                self.e(&format!("ld de,{t}"));
                self.e("call rt_scopy");
                Ok(())
            }
            _ => {
                self.e("xor a");
                self.e(&format!("ld ({t}),a"));
                self.gen_append(t, e)
            }
        }
    }

    /// Append the string or number `e` to buffer `t` (numbers are formatted
    /// like `print` does).
    fn gen_append(&mut self, t: &str, e: &Expr) -> R<()> {
        if let ExprKind::Binary(BinOp::Concat, l, r) = &e.kind {
            self.gen_append(t, l)?;
            return self.gen_append(t, r);
        }
        if self.is_str(e) {
            self.gen_str(e)?;
            self.e(&format!("ld de,{t}"));
            self.e("call rt_scat");
            return Ok(());
        }
        let routine = match self.natural(e)? {
            Some(Ty::Bool) => {
                self.gen_expr(e, Ty::Bool)?;
                "rt_print_bool"
            }
            Some(Ty::Fixed) => {
                self.gen_expr(e, Ty::Fixed)?;
                "rt_print_fixed"
            }
            Some(Ty::Long) => {
                self.uses_long = true;
                self.gen_expr(e, Ty::Long)?;
                "rt_print_s32"
            }
            Some(Ty::Fixed16) => {
                self.uses_long = true;
                self.gen_expr(e, Ty::Fixed16)?;
                "rt_print_fixed16"
            }
            None if !Ty::SWord.literal_fits(self.const_eval(e).unwrap_or(0)) => {
                self.uses_long = true;
                self.gen_expr(e, Ty::Long)?;
                "rt_print_s32"
            }
            Some(ty) => {
                self.gen_expr(e, ty)?;
                self.convert(ty, Ty::int(2, ty.signed()));
                if ty.signed() { "rt_print_s16" } else { "rt_print_u16" }
            }
            None => {
                let v = self.const_eval(e).ok_or_else(|| Diag::new(e.pos, "invalid constant expression"))?;
                self.gen_expr(e, if v < 0 { Ty::SWord } else { Ty::Word })?;
                if v < 0 { "rt_print_s16" } else { "rt_print_u16" }
            }
        };
        // 32-bit values: DE holds the high word
        let wide = routine.ends_with("32") || routine.ends_with("16");
        if wide {
            self.e("push de");
        }
        self.e(&format!("ld de,{t}"));
        self.e("call rt_fmt_on");
        if wide {
            self.e("pop de");
        }
        self.e(&format!("call {routine}"));
        self.e("call rt_fmt_off");
        Ok(())
    }

    /// HL = first string, DE = second (the first is copied to a temporary
    /// when evaluating the second could overwrite it).
    fn gen_str_pair(&mut self, a: &Expr, b: &Expr) -> R<()> {
        self.gen_str(a)?;
        if contains_call(b) {
            let t = self.str_temp();
            self.e(&format!("ld de,{t}"));
            self.e("call rt_scopy");
            self.e(&format!("ld hl,{t}"));
        }
        self.e("push hl");
        self.gen_str(b)?;
        self.e("ex de,hl");
        self.e("pop hl");
        Ok(())
    }

    fn const_sym(&self, init: &Expr, pos: Pos) -> R<Sym> {
        if let ExprKind::Str(t) = &init.kind {
            return Ok(Sym::SConst(t.clone()));
        }
        if let Some(v) = self.const_eval(init) {
            return Ok(Sym::Const(v));
        }
        if matches!(self.natural(init).ok().flatten(), Some(Ty::Fixed | Ty::Fixed16)) {
            if let Some(v) = self.fixed16_const(init) {
                if !(-0x8000_0000..=0x7FFF_FFFF).contains(&v) {
                    return Err(Diag::new(init.pos, "constant does not fit in `fixed16` (-32768 .. 32767.99)"));
                }
                return Ok(Sym::FConst(v));
            }
        }
        Err(Diag::new(pos, "`const` needs a compile-time constant value"))
    }

    /// Value of a constant expression as raw 8.8 fixed point (integer
    /// constants are scaled by 256). Rounds toward zero like the runtime.
    fn fixed_const(&self, e: &Expr) -> Option<i64> {
        if let Some(v) = self.const_eval(e) {
            return v.checked_mul(256);
        }
        match &e.kind {
            ExprKind::Fixed(v) => Some(round8(*v)),
            ExprKind::Name(n) => match self.lookup(n) {
                Some(Sym::FConst(v)) => Some(round8(v)),
                _ => None,
            },
            ExprKind::Unary(UnOp::Neg, x) => self.fixed_const(x).map(|v| -v),
            ExprKind::Binary(op, l, r) => {
                let (a, b) = (self.fixed_const(l)?, self.fixed_const(r)?);
                match op {
                    BinOp::Add => Some(a + b),
                    BinOp::Sub => Some(a - b),
                    BinOp::Mul => Some(a * b / 256),
                    BinOp::Div if b != 0 => Some(a * 256 / b),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn check_fixed(v: i64, pos: Pos) -> R<()> {
        if (-32768..=32767).contains(&v) {
            Ok(())
        } else {
            Err(Diag::new(pos, format!("constant {} does not fit in `fixed` (-128 .. 127.99)", v as f64 / 256.0)))
        }
    }

    fn is_fixed(&self, e: &Expr) -> R<bool> {
        Ok(self.natural(e)? == Some(Ty::Fixed))
    }

    /// Generate a `fixed` value in HL.
    fn gen_fixed(&mut self, e: &Expr, nat: Option<Ty>) -> R<()> {
        if let Some(v) = self.fixed_const(e) {
            Self::check_fixed(v, e.pos)?;
            self.load_imm(v, Ty::Fixed);
            return Ok(());
        }
        match nat {
            Some(Ty::Fixed) => {}
            Some(t) => {
                return Err(Diag::new(e.pos, format!("expected `fixed`, found `{}` (convert with `fixed(x)`)", t.name())))
            }
            None => return Err(Diag::new(e.pos, "invalid constant expression (overflow?)")),
        }
        match &e.kind {
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) => {
                self.load_obj(e)?;
            }
            ExprKind::Call(n, args) => {
                self.call(n, args, e.pos)?;
            }
            ExprKind::MethodCall(obj, m, args) => {
                self.method_call(obj, m, args, e.pos)?;
            }
            ExprKind::Unary(UnOp::Neg, x) => {
                self.gen_expr(x, Ty::Fixed)?;
                self.e("call rt_neghl");
            }
            ExprKind::Unary(..) => return Err(Diag::new(e.pos, "bitwise `~` on a `fixed` value")),
            ExprKind::Binary(op, l, r) => self.gen_fixed_binary(*op, l, r, e.pos)?,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn gen_fixed_binary(&mut self, op: BinOp, l: &Expr, r: &Expr, pos: Pos) -> R<()> {
        let (lf, rf) = (self.is_fixed(l)?, self.is_fixed(r)?);
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mod => self.gen_arith(op, l, r, Ty::Fixed, pos),
            BinOp::Shl | BinOp::Shr => self.gen_arith(op, l, r, Ty::Fixed, pos),
            BinOp::And | BinOp::Or | BinOp::Xor => Err(Diag::new(pos, "bitwise operators on `fixed` values")),
            BinOp::Mul | BinOp::Div if lf && rf => {
                if op == BinOp::Div && self.fixed_const(r) == Some(0) {
                    return Err(Diag::new(pos, "division by zero"));
                }
                let rhs = self.gen_operands(l, r, Ty::Fixed, Ty::Fixed)?;
                if let Rhs::Imm(v) = rhs {
                    self.e(&format!("ld de,{v}"));
                }
                self.e(if op == BinOp::Mul { "call rt_fmul" } else { "call rt_fdiv" });
                Ok(())
            }
            BinOp::Mul | BinOp::Div => {
                // fixed * integer, integer * fixed, fixed / integer: plain 16-bit arithmetic
                let (f, i) = if lf { (l, r) } else { (r, l) };
                if op == BinOp::Div && !lf {
                    return Err(Diag::new(pos, "integer / fixed: convert the left side with `fixed(x)`"));
                }
                match self.const_eval(i) {
                    Some(0) if op == BinOp::Div => return Err(Diag::new(pos, "division by zero")),
                    Some(v) if op == BinOp::Mul && v > 0 && v & (v - 1) == 0 => {
                        self.gen_expr(f, Ty::Fixed)?;
                        for _ in 0..v.trailing_zeros() {
                            self.e("add hl,hl");
                        }
                        return Ok(());
                    }
                    Some(v) => {
                        if !Ty::SWord.literal_fits(v) {
                            return Err(Diag::new(i.pos, format!("constant {v} does not fit in `sword`")));
                        }
                        self.gen_expr(f, Ty::Fixed)?;
                        self.e(&format!("ld de,{}", v & 0xFFFF));
                    }
                    None => {
                        let it = self.natural(i)?.unwrap_or(Ty::SWord);
                        let it = if it.size() == 1 { Ty::SWord } else { it };
                        self.gen_expr(i, it)?;
                        self.e("push hl");
                        self.gen_expr(f, Ty::Fixed)?;
                        self.e("pop de");
                    }
                }
                self.e(if op == BinOp::Mul { "call rt_mul16" } else { "call rt_divs16" });
                Ok(())
            }
            _ => unreachable!("comparisons are handled by gen_bool"),
        }
    }

    // ------------------------------------------------- long and fixed16
    /// Value of a constant expression as raw 16.16 fixed point.
    fn fixed16_const(&self, e: &Expr) -> Option<i64> {
        if let Some(v) = self.const_eval(e) {
            return v.checked_mul(65536);
        }
        match &e.kind {
            ExprKind::Fixed(v) => Some(*v),
            ExprKind::Name(n) => match self.lookup(n) {
                Some(Sym::FConst(v)) => Some(v),
                _ => None,
            },
            ExprKind::Unary(UnOp::Neg, x) => self.fixed16_const(x).map(|v| -v),
            ExprKind::Binary(op, l, r) => {
                let (a, b) = (self.fixed16_const(l)?, self.fixed16_const(r)?);
                match op {
                    BinOp::Add => Some(a + b),
                    BinOp::Sub => Some(a - b),
                    BinOp::Mul => Some(a.checked_mul(b)? / 65536),
                    BinOp::Div if b != 0 => Some(a.checked_mul(65536)? / b),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn is_fixedish(&self, e: &Expr) -> R<bool> {
        Ok(matches!(self.natural(e)?, Some(Ty::Fixed | Ty::Fixed16)))
    }

    /// Generate a `long` or `fixed16` value in DE:HL (DE = high word).
    fn gen_wide(&mut self, e: &Expr, want: Ty, nat: Option<Ty>) -> R<()> {
        if want == Ty::Long {
            if let Some(v) = self.const_eval(e) {
                if !Ty::Long.literal_fits(v) {
                    return Err(Diag::new(e.pos, format!("constant {v} does not fit in `long`")));
                }
                self.load_imm(v, Ty::Long);
                return Ok(());
            }
        } else if let Some(v) = self.fixed16_const(e) {
            if !(-0x8000_0000..=0x7FFF_FFFF).contains(&v) {
                return Err(Diag::new(e.pos, "constant does not fit in `fixed16` (-32768 .. 32767.99)"));
            }
            self.load_imm(v, Ty::Fixed16);
            return Ok(());
        }
        let Some(nat) = nat else {
            return Err(Diag::new(e.pos, "invalid constant expression (overflow?)"));
        };
        match (want, nat) {
            (Ty::Long, Ty::Fixed | Ty::Fixed16) => {
                return Err(Diag::new(e.pos, format!("expected `long`, found `{}` (convert with `long(x)`)", nat.name())))
            }
            (Ty::Fixed16, t) if !matches!(t, Ty::Fixed | Ty::Fixed16) => {
                return Err(Diag::new(
                    e.pos,
                    format!("expected `fixed16`, found `{}` (convert with `fixed16(x)`)", t.name()),
                ))
            }
            _ => {}
        }
        match &e.kind {
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) => {
                let t = self.load_obj(e)?;
                self.widen(t, want);
            }
            ExprKind::Call(n, args) => {
                let t = self.call(n, args, e.pos)?.expect("checked by natural()");
                self.widen(t, want);
            }
            ExprKind::MethodCall(obj, m, args) => {
                let t = self.method_call(obj, m, args, e.pos)?.expect("checked by natural()");
                self.widen(t, want);
            }
            ExprKind::Unary(UnOp::Neg, x) => {
                self.gen_expr(x, want)?;
                self.call32("rt_neg32");
            }
            ExprKind::Unary(UnOp::BitNot, x) if want == Ty::Long => {
                self.gen_expr(x, want)?;
                self.call32("rt_cpl32");
            }
            ExprKind::Unary(..) => return Err(Diag::new(e.pos, "bitwise `~` on a `fixed16` value")),
            ExprKind::Binary(op, l, r) => self.gen_wide_binary(*op, l, r, want, e.pos)?,
            _ => unreachable!(),
        }
        Ok(())
    }

    /// Widen a value just computed as `from` (A, HL or DE:HL) to `to`.
    fn widen(&mut self, from: Ty, to: Ty) {
        match (from, to) {
            (f, t) if f == t => {}
            (Ty::Fixed, Ty::Fixed16) => {
                self.e("ld a,h");
                self.e("rla");
                self.e("sbc a,a");
                self.e("ld d,a");
                self.e("ld e,h");
                self.e("ld h,l");
                self.e("ld l,0");
            }
            (f, _) => self.convert(f, Ty::Long),
        }
    }

    /// Left operand in DE:HL, right operand in DE':HL' (the shadow set).
    fn gen_wide_operands(&mut self, l: &Expr, r: &Expr, lty: Ty, rty: Ty) -> R<()> {
        let rconst = if rty == Ty::Long {
            match self.const_eval(r) {
                Some(v) if !Ty::Long.literal_fits(v) => {
                    return Err(Diag::new(r.pos, format!("constant {v} does not fit in `long`")))
                }
                c => c,
            }
        } else {
            self.fixed16_const(r)
        };
        self.uses_long = true;
        if let Some(v) = rconst {
            self.gen_expr(l, lty)?;
            let v = v & 0xFFFF_FFFF;
            self.e("exx");
            self.e(&format!("ld hl,{}", v & 0xFFFF));
            self.e(&format!("ld de,{}", v >> 16));
            self.e("exx");
            return Ok(());
        }
        self.gen_expr(l, lty)?;
        self.e("push de");
        self.e("push hl");
        self.gen_expr(r, rty)?;
        self.e("exx");
        self.e("pop hl");
        self.e("pop de");
        Ok(())
    }

    /// A constant right operand of 32-bit arithmetic in `want`'s raw form.
    fn wide_const(&self, r: &Expr, want: Ty) -> Option<i64> {
        if want == Ty::Long {
            self.const_eval(r).filter(|&v| Ty::Long.literal_fits(v))
        } else {
            self.fixed16_const(r)
        }
    }

    fn gen_wide_binary(&mut self, op: BinOp, l: &Expr, r: &Expr, want: Ty, pos: Pos) -> R<()> {
        let zero = |s: &Self| s.const_eval(r) == Some(0) || s.fixed16_const(r) == Some(0);
        if matches!(op, BinOp::Div | BinOp::Mod) && zero(self) {
            return Err(Diag::new(pos, "division by zero"));
        }
        match op {
            BinOp::Shl | BinOp::Shr => {
                let routine = if op == BinOp::Shl { "rt_shl32" } else { "rt_sar32" };
                match self.const_eval(r) {
                    Some(n) if (0..=255).contains(&n) => {
                        self.gen_expr(l, want)?;
                        if n > 0 {
                            self.e(&format!("ld b,{n}"));
                            self.call32(routine);
                        }
                    }
                    Some(_) => return Err(Diag::new(r.pos, "shift count must be 0..255")),
                    None => {
                        self.gen_expr(r, Ty::Byte)?;
                        self.e("push af");
                        self.gen_expr(l, want)?;
                        self.e("pop af");
                        self.e("ld b,a");
                        self.call32(routine);
                    }
                }
            }
            BinOp::And | BinOp::Or | BinOp::Xor if want == Ty::Fixed16 => {
                return Err(Diag::new(pos, "bitwise operators on `fixed16` values"))
            }
            BinOp::Mul | BinOp::Div | BinOp::Mod if want == Ty::Fixed16 => {
                let (lf, rf) = (self.is_fixedish(l)?, self.is_fixedish(r)?);
                let lf = lf || (self.const_eval(l).is_none() && self.fixed16_const(l).is_some());
                let rf = rf || (self.const_eval(r).is_none() && self.fixed16_const(r).is_some());
                if lf && rf {
                    self.gen_wide_operands(l, r, Ty::Fixed16, Ty::Fixed16)?;
                    self.call32(match op {
                        BinOp::Mul => "rt_fmul32",
                        BinOp::Div => "rt_fdiv32",
                        _ => "rt_mods32",
                    });
                } else if op == BinOp::Mod {
                    return Err(Diag::new(pos, "`%` on `fixed16` needs two fixed point values"));
                } else if op == BinOp::Div && !lf {
                    return Err(Diag::new(pos, "integer / fixed16: convert the left side with `fixed16(x)`"));
                } else {
                    // fixed16 * integer, fixed16 / integer: plain 32-bit arithmetic
                    let (f, i) = if lf { (l, r) } else { (r, l) };
                    self.gen_wide_operands(f, i, Ty::Fixed16, Ty::Long)?;
                    self.call32(if op == BinOp::Mul { "rt_mul32" } else { "rt_divs32" });
                }
            }
            BinOp::Add | BinOp::Sub if self.wide_const(r, want).is_some() => {
                // DE:HL += constant, inline
                let v = self.wide_const(r, want).unwrap();
                let v = if op == BinOp::Sub { v.wrapping_neg() } else { v } & 0xFFFF_FFFF;
                self.uses_long = true;
                self.gen_expr(l, want)?;
                if v & 0xFFFF != 0 {
                    self.e(&format!("ld bc,{}", v & 0xFFFF));
                    self.e("add hl,bc");
                    self.e("ex de,hl");
                    self.e(&format!("ld bc,{}", v >> 16));
                    self.e("adc hl,bc");
                    self.e("ex de,hl");
                } else if v != 0 {
                    self.e("ex de,hl");
                    self.e(&format!("ld bc,{}", v >> 16));
                    self.e("add hl,bc");
                    self.e("ex de,hl");
                }
            }
            _ => {
                self.gen_wide_operands(l, r, want, want)?;
                self.call32(match op {
                    BinOp::Add => "rt_add32",
                    BinOp::Sub => "rt_sub32",
                    BinOp::Mul => "rt_mul32",
                    BinOp::Div => "rt_divs32",
                    BinOp::Mod => "rt_mods32",
                    BinOp::And => "rt_and32",
                    BinOp::Or => "rt_or32",
                    BinOp::Xor => "rt_xor32",
                    _ => unreachable!("comparisons are handled by gen_bool"),
                });
            }
        }
        Ok(())
    }

    /// `long(x)`, `fixed16(x)`, and conversions of 32-bit values to the
    /// other types. Fixed point to integer rounds down (floor).
    fn cast_wide(&mut self, target: Ty, a: &Expr, pos: Pos) -> R<Ty> {
        if target == Ty::Bool {
            return Err(Diag::new(pos, "use a comparison instead of `bool(...)`"));
        }
        let from = match self.natural(a)? {
            Some(Ty::Bool) => return Err(Diag::new(pos, format!("cannot convert `bool` to `{}`", target.name()))),
            Some(t) => t,
            None => {
                // a constant
                return match target {
                    Ty::Fixed16 => {
                        self.gen_wide(a, Ty::Fixed16, None)?;
                        Ok(target)
                    }
                    Ty::Long => {
                        self.gen_wide(a, Ty::Long, None)?;
                        Ok(target)
                    }
                    _ => unreachable!("only a 32-bit target gets here with a constant"),
                };
            }
        };
        self.uses_long = true;
        match (from, target) {
            (f, t) if f == t => self.gen_expr(a, t)?,
            (Ty::Fixed16, Ty::Long) => {
                self.gen_expr(a, Ty::Fixed16)?;
                self.e("ex de,hl");
                self.convert(Ty::SWord, Ty::Long);
            }
            (Ty::Fixed, Ty::Long) => {
                self.gen_expr(a, Ty::Fixed)?;
                self.e("ld l,h");
                self.e("ld a,h");
                self.e("rla");
                self.e("sbc a,a");
                self.e("ld h,a");
                self.convert(Ty::SWord, Ty::Long);
            }
            (f, Ty::Long) => {
                self.gen_expr(a, f)?;
                self.convert(f, Ty::Long);
            }
            (Ty::Fixed, Ty::Fixed16) => self.gen_expr(a, Ty::Fixed16)?,
            (f, Ty::Fixed16) => {
                // integer -> 16.16: the low word becomes the integer part
                if f == Ty::Long {
                    self.gen_expr(a, Ty::Long)?;
                } else {
                    self.gen_expr(a, f)?;
                    self.convert(f, Ty::Long);
                }
                self.e("ex de,hl");
                self.e("ld hl,0");
            }
            (Ty::Fixed16, Ty::Fixed) => {
                self.gen_expr(a, Ty::Fixed16)?;
                self.e("ld l,h");
                self.e("ld h,e");
            }
            (Ty::Long, Ty::Fixed) => {
                self.gen_expr(a, Ty::Long)?;
                self.e("ld h,l");
                self.e("ld l,0");
            }
            (Ty::Fixed16, t) => {
                self.gen_expr(a, Ty::Fixed16)?;
                self.e("ex de,hl");
                self.convert(Ty::SWord, t);
            }
            (Ty::Long, t) => {
                self.gen_expr(a, Ty::Long)?;
                self.convert(Ty::SWord, t);
            }
            _ => unreachable!(),
        }
        Ok(target)
    }

    /// True if loading `e` cannot clobber B/C/D/E.
    fn is_simple(&self, e: &Expr) -> bool {
        if self.const_eval(e).is_some() {
            return true;
        }
        matches!(e.kind, ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..))
            && !Self::is_hw(e, "nextreg")
            && !Self::is_hw(e, "port")
            && matches!(self.obj_of(e), Ok(Obj { lay: Lay::Prim(_), len: None, .. }))
            && matches!(self.static_addr(e), Ok(Some(_)))
    }

    /// Left operand in A/HL (as `lty`); right in B/DE (as `rty`) or immediate.
    fn gen_operands(&mut self, l: &Expr, r: &Expr, lty: Ty, rty: Ty) -> R<Rhs> {
        if rty == Ty::Fixed {
            if let Some(v) = self.fixed_const(r) {
                Self::check_fixed(v, r.pos)?;
                self.gen_expr(l, lty)?;
                return Ok(Rhs::Imm(v & 0xFFFF));
            }
        } else if let Some(v) = self.const_eval(r) {
            if !rty.literal_fits(v) {
                return Err(Diag::new(r.pos, format!("constant {v} does not fit in `{}`", rty.name())));
            }
            self.gen_expr(l, lty)?;
            return Ok(Rhs::Imm(mask(v, rty)));
        }
        self.gen_expr(r, rty)?;
        if self.is_simple(l) {
            self.e(if rty.size() == 1 { "ld b,a" } else { "ex de,hl" });
            self.gen_expr(l, lty)?;
        } else {
            self.push(rty);
            self.gen_expr(l, lty)?;
            self.e(if rty.size() == 1 { "pop bc" } else { "pop de" });
        }
        Ok(Rhs::Reg)
    }

    fn gen_arith(&mut self, op: BinOp, l: &Expr, r: &Expr, ty: Ty, pos: Pos) -> R<()> {
        // byte * byte -> word with a single MLT (written `mul d,e`)
        if op == BinOp::Mul && ty.size() == 2 {
            let (a, b) = (self.natural(l)?, self.natural(r)?);
            // only for leaf operands: a compound byte expression must still
            // be evaluated at the destination width (no 8-bit overflow)
            let small = |t: Option<Ty>, e: &Expr| match t {
                Some(t) => {
                    t == Ty::Byte
                        && matches!(e.kind, ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) | ExprKind::Call(..) | ExprKind::MethodCall(..))
                }
                None => matches!(self.const_eval(e), Some(0..=255)),
            };
            if small(a, l) && small(b, r) {
                let rhs = self.gen_operands(l, r, Ty::Byte, Ty::Byte)?;
                self.e("ld d,a");
                self.e(&format!("ld e,{}", self.rhs8(rhs)));
                self.e("mul d,e");
                self.e("ex de,hl");
                return Ok(());
            }
        }
        if matches!(op, BinOp::Shl | BinOp::Shr) {
            let rhs = self.gen_operands(l, r, ty, Ty::Byte)?;
            return self.gen_shift(op, ty, rhs);
        }
        if matches!(op, BinOp::Div | BinOp::Mod) && self.const_eval(r) == Some(0) {
            return Err(Diag::new(pos, "division by zero"));
        }
        let rhs = self.gen_operands(l, r, ty, ty)?;
        if ty.size() == 1 {
            let x = self.rhs8(rhs);
            match op {
                BinOp::Add => self.e(&format!("add a,{x}")),
                BinOp::Sub => self.e(&format!("sub {x}")),
                BinOp::And => self.e(&format!("and {x}")),
                BinOp::Or => self.e(&format!("or {x}")),
                BinOp::Xor => self.e(&format!("xor {x}")),
                BinOp::Mul => {
                    self.e("ld d,a");
                    self.e(&format!("ld e,{x}"));
                    self.e("mul d,e");
                    self.e("ld a,e");
                }
                BinOp::Div | BinOp::Mod if !ty.signed() && matches!(rhs, Rhs::Imm(_)) => {
                    let Rhs::Imm(v) = rhs else { unreachable!() };
                    if v & (v - 1) == 0 {
                        if op == BinOp::Div {
                            for _ in 0..v.trailing_zeros() {
                                self.e("srl a");
                            }
                        } else {
                            self.e(&format!("and {}", v - 1));
                        }
                    } else {
                        self.e("ld l,a");
                        self.e("ld h,0");
                        self.udiv_const(v, op == BinOp::Mod);
                        self.e("ld a,l");
                    }
                }
                BinOp::Div | BinOp::Mod => {
                    // widen both to 16 bits and use the 16-bit routine
                    self.convert(ty, Ty::int(2, ty.signed()));
                    match rhs {
                        Rhs::Imm(v) => {
                            let v = if ty.signed() && v >= 128 { v - 256 } else { v };
                            self.e(&format!("ld de,{}", v & 0xFFFF));
                        }
                        Rhs::Reg => {
                            self.e("ld a,b");
                            self.e("ld e,a");
                            if ty.signed() {
                                self.e("rla");
                                self.e("sbc a,a");
                                self.e("ld d,a");
                            } else {
                                self.e("ld d,0");
                            }
                        }
                    }
                    self.e(if ty.signed() { "call rt_divs16" } else { "call rt_divu16" });
                    self.e(if op == BinOp::Div { "ld a,l" } else { "ld a,e" });
                }
                _ => unreachable!(),
            }
        } else {
            if let Rhs::Imm(v) = rhs {
                match op {
                    BinOp::Add if v <= 3 => {
                        for _ in 0..v {
                            self.e("inc hl");
                        }
                        return Ok(());
                    }
                    BinOp::Sub if v <= 3 => {
                        for _ in 0..v {
                            self.e("dec hl");
                        }
                        return Ok(());
                    }
                    // (DE: the right operand's register, free here)
                    BinOp::Add => {
                        self.e(&format!("ld de,{v}"));
                        self.e("add hl,de");
                        return Ok(());
                    }
                    BinOp::Sub => {
                        self.e(&format!("ld de,{}", (-v) & 0xFFFF));
                        self.e("add hl,de");
                        return Ok(());
                    }
                    BinOp::And | BinOp::Or | BinOp::Xor => {
                        let m = match op {
                            BinOp::And => "and",
                            BinOp::Or => "or",
                            _ => "xor",
                        };
                        // per byte: and 0 / or 255 set it, and 255 / or 0 /
                        // xor 0 keep it
                        for (r, b) in [("h", (v >> 8) & 0xFF), ("l", v & 0xFF)] {
                            match (op, b) {
                                (BinOp::And, 0) => self.e(&format!("ld {r},0")),
                                (BinOp::Or, 255) => self.e(&format!("ld {r},255")),
                                (BinOp::And, 255) | (BinOp::Or, 0) | (BinOp::Xor, 0) => {}
                                _ => {
                                    self.e(&format!("ld a,{r}"));
                                    self.e(&format!("{m} {b}"));
                                    self.e(&format!("ld {r},a"));
                                }
                            }
                        }
                        return Ok(());
                    }
                    BinOp::Mul if v != 0 => {
                        self.mul_const(v);
                        return Ok(());
                    }
                    BinOp::Div | BinOp::Mod if !ty.signed() => {
                        self.udiv_const(v, op == BinOp::Mod);
                        return Ok(());
                    }
                    _ => self.e(&format!("ld de,{v}")),
                }
            }
            match op {
                BinOp::Add => self.e("add hl,de"),
                BinOp::Sub => {
                    self.e("or a");
                    self.e("sbc hl,de");
                }
                BinOp::And | BinOp::Or | BinOp::Xor => {
                    let m = match op {
                        BinOp::And => "and",
                        BinOp::Or => "or",
                        _ => "xor",
                    };
                    self.e("ld a,h");
                    self.e(&format!("{m} d"));
                    self.e("ld h,a");
                    self.e("ld a,l");
                    self.e(&format!("{m} e"));
                    self.e("ld l,a");
                }
                BinOp::Mul => self.e("call rt_mul16"),
                BinOp::Div => self.e(if ty.signed() { "call rt_divs16" } else { "call rt_divu16" }),
                BinOp::Mod => {
                    self.e(if ty.signed() { "call rt_divs16" } else { "call rt_divu16" });
                    self.e("ex de,hl");
                }
                _ => unreachable!(),
            }
        }
        Ok(())
    }

    /// HL = HL * v (low 16 bits), v != 0
    fn mul_const(&mut self, v: i64) {
        let v = (v & 0xFFFF) as u64;
        let bits = 64 - v.leading_zeros();
        if v & (v - 1) == 0 {
            for _ in 0..v.trailing_zeros() {
                self.e("add hl,hl");
            }
        } else if bits - 1 + v.count_ones() - 1 <= 9 {
            // shift and add
            self.e("ld d,h");
            self.e("ld e,l");
            for b in (0..bits - 1).rev() {
                self.e("add hl,hl");
                if v >> b & 1 == 1 {
                    self.e("add hl,de");
                }
            }
        } else {
            self.e(&format!("ld de,{v}"));
            self.e("call rt_mul16");
        }
    }

    /// HL = HL / v or HL % v (unsigned 16-bit, constant v != 0) without a
    /// division loop: q = (x * M) >> (16 + s) with a magic multiplier M,
    /// chosen here and checked for every 16-bit x.
    fn udiv_const(&mut self, v: i64, modulo: bool) {
        let d = (v & 0xFFFF) as u64;
        if d == 1 {
            if modulo {
                self.e("ld hl,0");
            }
            return;
        }
        if d & (d - 1) == 0 {
            if modulo {
                let m = d - 1;
                self.e("ld a,h");
                self.e(&format!("and {}", m >> 8));
                self.e("ld h,a");
                self.e("ld a,l");
                self.e(&format!("and {}", m & 0xFF));
                self.e("ld l,a");
            } else {
                self.shr_hl(d.trailing_zeros());
            }
            return;
        }
        if modulo {
            self.e("push hl");
        }
        match udiv_magic(d) {
            Some((false, m, sh)) => {
                self.e(&format!("ld de,{m}"));
                self.e("call rt_mulhi16");
                self.shr_hl(sh);
            }
            Some((true, m, sh)) => {
                // 17-bit multiplier: t = hi(x * m); q = ((x - t) / 2 + t) >> (s - 1)
                self.e("push hl");
                self.e(&format!("ld de,{m}"));
                self.e("call rt_mulhi16");
                self.e("pop de");
                self.e("ex de,hl");
                self.e("or a");
                self.e("sbc hl,de");
                self.e("srl h");
                self.e("rr l");
                self.e("add hl,de");
                self.shr_hl(sh - 1);
            }
            None => {
                self.e(&format!("ld de,{d}"));
                self.e("call rt_divu16");
            }
        }
        if modulo {
            // x - q * d
            self.mul_const(d as i64);
            self.e("ex de,hl");
            self.e("pop hl");
            self.e("or a");
            self.e("sbc hl,de");
        }
    }

    /// HL >>= n (logical)
    fn shr_hl(&mut self, n: u32) {
        self.shift_hl_const(BinOp::Shr, false, n);
    }

    /// HL shifted by a constant n (unrolled; `signed`: arithmetic right shift)
    fn shift_hl_const(&mut self, op: BinOp, signed: bool, n: u32) {
        let left = op == BinOp::Shl;
        let mut n = n.min(16);
        if n >= 8 {
            if left {
                self.e("ld h,l");
                self.e("ld l,0");
            } else {
                self.e("ld l,h");
                if signed {
                    self.e("ld a,h");
                    self.e("rla");
                    self.e("sbc a,a");
                    self.e("ld h,a");
                } else {
                    self.e("ld h,0");
                }
            }
            n -= 8;
            if n == 8 {
                // (16: all of it)
                if left {
                    self.e("ld h,0");
                } else {
                    self.e("ld l,h");
                }
                return;
            }
        }
        for _ in 0..n {
            if left {
                self.e("add hl,hl");
            } else {
                self.e(if signed { "sra h" } else { "srl h" });
                self.e("rr l");
            }
        }
    }

    /// DE shifted by B & 31 (A, B change): a loop
    fn shift_de_by_b(&mut self, op: BinOp, signed: bool) {
        let done = self.new_label();
        let top = self.new_label();
        self.e("ld a,b");
        self.e("and 31");
        self.e(&format!("jr z,{done}"));
        self.e("ld b,a");
        self.label(&top);
        if op == BinOp::Shl {
            self.e("sla e");
            self.e("rl d");
        } else {
            self.e(if signed { "sra d" } else { "srl d" });
            self.e("rr e");
        }
        self.e(&format!("djnz {top}"));
        self.label(&done);
    }

    /// `ld a,<operand>` source for a byte constant or a plain byte variable
    fn trivial8(&self, e: &Expr) -> R<Option<String>> {
        if let Some(v) = self.const_eval(e) {
            if (0..=255).contains(&v) && self.natural(e)? != Some(Ty::Fixed) {
                return Ok(Some(v.to_string()));
            }
            return Ok(None);
        }
        if let ExprKind::Name(_) = &e.kind {
            if self.natural(e)? == Some(Ty::Byte) {
                return Ok(self.static_addr(e)?.map(|a| format!("({a})")));
            }
        }
        Ok(None)
    }

    fn rhs8(&self, r: Rhs) -> String {
        match r {
            Rhs::Reg => "b".into(),
            Rhs::Imm(v) => format!("{v}"),
        }
    }

    fn gen_shift(&mut self, op: BinOp, ty: Ty, rhs: Rhs) -> R<()> {
        let left = op == BinOp::Shl;
        match (ty.size(), rhs) {
            (1, Rhs::Imm(n)) => {
                if n >= 8 && (left || !ty.signed()) {
                    self.e("xor a");
                } else {
                    let ins = if left { "add a,a" } else if ty.signed() { "sra a" } else { "srl a" };
                    for _ in 0..n.min(7) {
                        self.e(ins);
                    }
                }
            }
            (1, Rhs::Reg) => {
                // on DE, count in B
                self.e("ld e,a");
                if ty.signed() {
                    self.e("rla");
                    self.e("sbc a,a");
                    self.e("ld d,a");
                } else {
                    self.e("ld d,0");
                }
                self.shift_de_by_b(op, ty.signed());
                self.e("ld a,e");
            }
            (_, Rhs::Imm(n)) if n <= 2 => {
                for _ in 0..n {
                    if left {
                        self.e("add hl,hl");
                    } else {
                        self.e(if ty.signed() { "sra h" } else { "srl h" });
                        self.e("rr l");
                    }
                }
            }
            (_, Rhs::Imm(n)) if n >= 16 && (left || !ty.signed()) => self.e("ld hl,0"),
            (_, Rhs::Imm(n)) => self.shift_hl_const(op, ty.signed(), n as u32),
            (_, Rhs::Reg) => {
                self.e("ex de,hl");
                self.shift_de_by_b(op, ty.signed());
                self.e("ex de,hl");
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------- booleans
    /// Compare l and r, leaving the result in the flags as if `left - right`
    /// were computed unsigned (signed operands are bias-adjusted).
    fn gen_compare_flags(&mut self, l: &Expr, r: &Expr, pos: Pos) -> R<()> {
        if self.is_str(l) || self.is_str(r) {
            if !(self.is_str(l) && self.is_str(r)) {
                return Err(Diag::new(pos, "cannot compare a string with a number (use `str(x)` or `val(s)`)"));
            }
            self.gen_str_pair(l, r)?;
            self.e("call rt_scmp");
            return Ok(());
        }
        let (a, b) = (self.natural(l)?, self.natural(r)?);
        let ty = match join(a, b) {
            Some(t) => t,
            None => join(
                Some(literal_ty(self.const_eval(l).unwrap_or(0))),
                Some(literal_ty(self.const_eval(r).unwrap_or(0))),
            )
            .unwrap(),
        };
        if (a == Some(Ty::Bool)) != (b == Some(Ty::Bool)) {
            return Err(Diag::new(pos, "cannot compare `bool` with a number"));
        }
        if ty.is_wide() {
            // Z: equal, C: left < right (signed)
            self.gen_wide_operands(l, r, ty, ty)?;
            self.call32("rt_cmp32");
            return Ok(());
        }
        let rhs = self.gen_operands(l, r, ty, ty)?;
        if ty.size() == 1 {
            match (rhs, ty.signed()) {
                (Rhs::Imm(v), false) => self.e(&format!("cp {v}")),
                (Rhs::Reg, false) => self.e("cp b"),
                (Rhs::Imm(v), true) => {
                    self.e("xor $80");
                    self.e(&format!("cp {}", v ^ 0x80));
                }
                (Rhs::Reg, true) => {
                    self.e("xor $80");
                    self.e("ld c,a");
                    self.e("ld a,b");
                    self.e("xor $80");
                    self.e("ld b,a");
                    self.e("ld a,c");
                    self.e("cp b");
                }
            }
        } else {
            if let Rhs::Imm(v) = rhs {
                let v = if ty.signed() { v ^ 0x8000 } else { v };
                self.e(&format!("ld de,{v}"));
            } else if ty.signed() {
                self.e("ld a,d");
                self.e("xor $80");
                self.e("ld d,a");
            }
            if ty.signed() {
                self.e("ld a,h");
                self.e("xor $80");
                self.e("ld h,a");
            }
            self.e("or a");
            self.e("sbc hl,de");
        }
        Ok(())
    }

    /// Materialize a boolean expression as 0/1 in A.
    fn gen_bool(&mut self, e: &Expr) -> R<()> {
        match &e.kind {
            ExprKind::Bool(b) => self.e(if *b { "ld a,1" } else { "xor a" }),
            ExprKind::Unary(UnOp::Not, x) => {
                self.gen_bool(x)?;
                self.e("xor 1");
            }
            ExprKind::Binary(op, l, r) if op.is_logic() => {
                let done = self.new_label();
                self.gen_bool(l)?;
                self.e("or a");
                self.e(&format!("jp {},{done}", if *op == BinOp::LAnd { "z" } else { "nz" }));
                self.gen_bool(r)?;
                self.label(&done);
            }
            ExprKind::Binary(op, l, r) if op.is_compare() => {
                self.gen_compare_flags(l, r, e.pos)?;
                let done = self.new_label();
                match op {
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Ge => {
                        let cc = match op {
                            BinOp::Eq => "z",
                            BinOp::Ne => "nz",
                            BinOp::Lt => "c",
                            _ => "nc",
                        };
                        self.e("ld a,1");
                        self.e(&format!("jp {cc},{done}"));
                        self.e("xor a");
                    }
                    BinOp::Gt => {
                        self.e("ld a,0");
                        self.e(&format!("jp c,{done}"));
                        self.e(&format!("jp z,{done}"));
                        self.e("inc a");
                    }
                    _ => {
                        // Le
                        self.e("ld a,1");
                        self.e(&format!("jp c,{done}"));
                        self.e(&format!("jp z,{done}"));
                        self.e("xor a");
                    }
                }
                self.label(&done);
            }
            ExprKind::Name(_) | ExprKind::Index(..) | ExprKind::Field(..) => {
                self.load_obj(e)?;
            }
            ExprKind::Call(n, args) => {
                self.call(n, args, e.pos)?;
            }
            ExprKind::MethodCall(obj, m, args) => {
                self.method_call(obj, m, args, e.pos)?;
            }
            _ => return Err(Diag::new(e.pos, "expected a boolean expression")),
        }
        Ok(())
    }

    /// Jump to `target` if the boolean `cond` is false.
    fn branch_false(&mut self, cond: &Expr, target: &str) -> R<()> {
        if self.natural(cond)? != Some(Ty::Bool) {
            return Err(Diag::new(cond.pos, "condition must be `bool` (use a comparison, e.g. `x ~= 0`)"));
        }
        self.branch(cond, target, false)
    }

    /// Jump to `target` when `cond` evaluates to `when`; fall through
    /// otherwise. `and` / `or` / `not` become jumps (short-circuit).
    fn branch(&mut self, cond: &Expr, target: &str, when: bool) -> R<()> {
        match &cond.kind {
            ExprKind::Bool(b) => {
                if *b == when {
                    self.e(&format!("jp {target}"));
                }
            }
            ExprKind::Unary(UnOp::Not, x) => self.branch(x, target, !when)?,
            ExprKind::Binary(op @ (BinOp::LAnd | BinOp::LOr), l, r) => {
                // and/false, or/true: either side decides alone
                if (*op == BinOp::LAnd) != when {
                    self.branch(l, target, when)?;
                    self.branch(r, target, when)?;
                } else {
                    let skip = self.new_label();
                    self.branch(l, &skip, !when)?;
                    self.branch(r, target, when)?;
                    self.label(&skip);
                }
            }
            ExprKind::Binary(op, l, r) if op.is_compare() => {
                let op = if when { *op } else { negate_compare(*op) };
                // jump when `l op r` holds
                let (op, r) = self.simplify_compare(op, l, r)?;
                if self.compare_with_zero(op, l, &r, target)? {
                    return Ok(());
                }
                self.gen_compare_flags(l, &r, cond.pos)?;
                match op {
                    BinOp::Eq => self.e(&format!("jp z,{target}")),
                    BinOp::Ne => self.e(&format!("jp nz,{target}")),
                    BinOp::Lt => self.e(&format!("jp c,{target}")),
                    BinOp::Ge => self.e(&format!("jp nc,{target}")),
                    BinOp::Le => {
                        self.e(&format!("jp c,{target}"));
                        self.e(&format!("jp z,{target}"));
                    }
                    _ => {
                        // Gt: neither less nor equal
                        let skip = self.new_label();
                        self.e(&format!("jp c,{skip}"));
                        self.e(&format!("jp nz,{target}"));
                        self.label(&skip);
                    }
                }
            }
            _ => {
                self.gen_bool(cond)?;
                self.e("or a");
                self.e(&format!("jp {},{target}", if when { "nz" } else { "z" }));
            }
        }
        Ok(())
    }

    /// The integer type a comparison of `l` with the constant `v` is made in
    /// (None: not a plain byte / word comparison).
    fn int_compare_ty(&mut self, l: &Expr, r: &Expr) -> R<Option<(Ty, i64)>> {
        if !matches!(r.kind, ExprKind::Int(_)) && !matches!(&r.kind, ExprKind::Name(_) | ExprKind::Unary(UnOp::Neg, _)) {
            return Ok(None);
        }
        let Some(v) = self.const_eval(r) else { return Ok(None) };
        if self.is_str(l) || self.is_str(r) || self.const_eval(l).is_some() {
            return Ok(None);
        }
        let ty = match join(self.natural(l)?, self.natural(r)?) {
            Some(t) => t,
            None => return Ok(None),
        };
        let (min, max) = match ty {
            Ty::Byte => (0, 255),
            Ty::SByte => (-128, 127),
            Ty::Word => (0, 65535),
            Ty::SWord => (-32768, 32767),
            _ => return Ok(None),
        };
        if self.natural(r)? == Some(Ty::Fixed) || v < min || v > max {
            return Ok(None);
        }
        Ok(Some((ty, v)))
    }

    /// `x > c` -> `x >= c + 1` and `x <= c` -> `x < c + 1` (one jump instead
    /// of two) when c + 1 still fits the comparison's type.
    fn simplify_compare(&mut self, op: BinOp, l: &Expr, r: &Expr) -> R<(BinOp, Expr)> {
        if matches!(op, BinOp::Gt | BinOp::Le) {
            if let Some((ty, v)) = self.int_compare_ty(l, r)? {
                let max = match ty {
                    Ty::Byte => 255,
                    Ty::SByte => 127,
                    Ty::Word => 65535,
                    _ => 32767,
                };
                if v < max {
                    let op = if op == BinOp::Gt { BinOp::Ge } else { BinOp::Lt };
                    return Ok((op, Expr { kind: ExprKind::Int(v + 1), pos: r.pos }));
                }
            }
        }
        Ok((op, r.clone()))
    }

    /// Comparisons with 0 that need no subtraction: the sign bit of signed
    /// values, `ld a,h / or l` for words. Emits the jump; false: not handled.
    fn compare_with_zero(&mut self, op: BinOp, l: &Expr, r: &Expr, target: &str) -> R<bool> {
        let Some((ty, 0)) = self.int_compare_ty(l, r)? else { return Ok(false) };
        let word = ty.size() == 2;
        let jump = match op {
            BinOp::Lt | BinOp::Ge if ty.signed() => {
                self.gen_expr(l, ty)?;
                self.e(if word { "bit 7,h" } else { "bit 7,a" });
                if op == BinOp::Lt { "nz" } else { "z" }
            }
            BinOp::Eq | BinOp::Ne if word => {
                self.gen_expr(l, ty)?;
                self.e("ld a,h");
                self.e("or l");
                if op == BinOp::Eq { "z" } else { "nz" }
            }
            BinOp::Eq | BinOp::Ne => {
                self.gen_expr(l, ty)?;
                self.e("or a");
                if op == BinOp::Eq { "z" } else { "nz" }
            }
            _ => return Ok(false),
        };
        self.e(&format!("jp {jump},{target}"));
        Ok(true)
    }

    // ---------------------------------------------------------------- calls
    fn call(&mut self, name: &str, args: &[Expr], pos: Pos) -> R<Option<Ty>> {
        if self.struct_ids.contains_key(name) {
            return Err(Diag::new(
                pos,
                format!("`{name}(...)` makes a `{name}`: use it in a declaration, assignment, `return` or as an argument"),
            ));
        }
        let argc = |n: usize| -> R<()> {
            if args.len() != n {
                Err(Diag::new(pos, format!("`{name}` expects {n} argument(s), got {}", args.len())))
            } else {
                Ok(())
            }
        };
        if let Some(target) = Ty::from_name(name) {
            argc(1)?;
            let a = &args[0];
            if target.is_wide() || self.natural(a)?.is_some_and(|t| t.is_wide()) {
                return self.cast_wide(target, a, pos).map(Some);
            }
            if target == Ty::Fixed {
                if let Some(v) = self.fixed_const(a) {
                    Self::check_fixed(v, a.pos)?;
                    self.load_imm(v, Ty::Fixed);
                    return Ok(Some(Ty::Fixed));
                }
                let from = self.natural(a)?.unwrap();
                if from == Ty::Bool {
                    return Err(Diag::new(pos, "cannot convert `bool` to `fixed`"));
                }
                if from == Ty::Fixed {
                    self.gen_expr(a, Ty::Fixed)?;
                } else {
                    self.gen_expr(a, from)?;
                    if from.size() == 1 {
                        self.e("ld h,a");
                    } else {
                        self.e("ld h,l");
                    }
                    self.e("ld l,0");
                }
                return Ok(Some(Ty::Fixed));
            }
            if self.natural(a)? == Some(Ty::Fixed) && target != Ty::Bool {
                // fixed -> integer: floor (arithmetic shift right by 8)
                self.gen_expr(a, Ty::Fixed)?;
                self.e("ld l,h");
                self.e("ld a,h");
                self.e("rla");
                self.e("sbc a,a");
                self.e("ld h,a");
                self.convert(Ty::SWord, target);
                return Ok(Some(target));
            }
            if let Some(v) = self.const_eval(a) {
                if target == Ty::Bool {
                    self.load_imm((v != 0) as i64, Ty::Byte);
                } else {
                    self.load_imm(v, target);
                }
                return Ok(Some(target));
            }
            let from = self.natural(a)?.unwrap();
            if target == Ty::Bool {
                return Err(Diag::new(pos, "use a comparison instead of `bool(...)`"));
            }
            if target.size() == 1 && from.size() == 2 && self.load_word_byte(a)? {
                return Ok(Some(target));
            }
            if from == Ty::Bool {
                self.gen_expr(a, Ty::Bool)?;
                self.convert(Ty::Byte, target);
            } else {
                self.gen_expr(a, from)?;
                self.convert(from, target);
            }
            return Ok(Some(target));
        }
        if matches!(name, "border" | "cpu_speed") && !self.funcs.contains_key(name) {
            // the Agon has no border and one CPU speed: the argument is
            // still evaluated, nothing else happens
            argc(1)?;
            self.gen_expr(&args[0], Ty::Byte)?;
            return Ok(None);
        }
        match name {
            "print" | "write" => {
                let is_print = name == "print";
                for (i, a) in args.iter().enumerate() {
                    if i > 0 && is_print {
                        self.e("call rt_space");
                    }
                    if let ExprKind::Str(s) = &a.kind {
                        let l = self.string_label(s);
                        self.e(&format!("ld hl,{l}"));
                        self.e("call rt_print_str");
                        continue;
                    }
                    if self.is_str(a) {
                        self.gen_str(a)?;
                        self.e("call rt_print_pstr");
                        continue;
                    }
                    match self.natural(a)? {
                        Some(Ty::Bool) => {
                            self.gen_expr(a, Ty::Bool)?;
                            self.e("call rt_print_bool");
                        }
                        Some(Ty::Fixed) => {
                            self.gen_expr(a, Ty::Fixed)?;
                            self.e("call rt_print_fixed");
                        }
                        Some(Ty::Long) => {
                            self.gen_expr(a, Ty::Long)?;
                            self.call32("rt_print_s32");
                        }
                        Some(Ty::Fixed16) => {
                            self.gen_expr(a, Ty::Fixed16)?;
                            self.call32("rt_print_fixed16");
                        }
                        None if !Ty::SWord.literal_fits(self.const_eval(a).unwrap_or(0)) => {
                            self.gen_expr(a, Ty::Long)?;
                            self.call32("rt_print_s32");
                        }
                        // evaluated at the expression's own type, then widened
                        Some(t) => {
                            self.gen_expr(a, t)?;
                            let w = Ty::int(2, t.signed());
                            self.convert(t, w);
                            self.e(if t.signed() { "call rt_print_s16" } else { "call rt_print_u16" });
                        }
                        None => {
                            let v = self.const_eval(a).unwrap();
                            let t = if v < 0 { Ty::SWord } else { Ty::Word };
                            self.gen_expr(a, t)?;
                            self.e(if v < 0 { "call rt_print_s16" } else { "call rt_print_u16" });
                        }
                    }
                }
                if is_print {
                    self.e("call rt_newline");
                }
                return Ok(None);
            }
            "vsync" => {
                argc(0)?;
                self.e("call rt_vsync");
                return Ok(None);
            }
            "ay_write" => {
                // ay_write(chip 0..2, register 0..15, value): atomic w.r.t. interrupts
                argc(3)?;
                self.gen_expr(&args[2], Ty::Byte)?;
                self.e("push af");
                self.gen_expr(&args[1], Ty::Byte)?;
                self.e("push af");
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("ld d,a");
                self.e("pop af");
                self.e("pop hl");
                self.e("ld e,h");
                self.e("call rt_ay_write");
                return Ok(None);
            }
            "note_period" => {
                // AY tone period of note n (n = octave * 12 + semitone, A4 = 57)
                argc(1)?;
                self.uses_notes = true;
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("call rt_note_period");
                return Ok(Some(Ty::Word));
            }
            "len" => {
                argc(1)?;
                self.gen_str(&args[0])?;
                self.e("ld a,(hl)");
                return Ok(Some(Ty::Byte));
            }
            "asc" => {
                argc(2)?;
                self.gen_expr(&args[1], Ty::Byte)?;
                self.e("push af");
                self.gen_str(&args[0])?;
                self.e("pop af");
                self.e("call rt_sasc");
                return Ok(Some(Ty::Byte));
            }
            "find" => {
                argc(2)?;
                self.gen_str_pair(&args[0], &args[1])?;
                self.e("call rt_sfind");
                return Ok(Some(Ty::Byte));
            }
            "val" => {
                argc(1)?;
                self.gen_str(&args[0])?;
                self.e("call rt_sval");
                return Ok(Some(Ty::SWord));
            }
            "sub" | "chr" | "str" | "upper" | "lower" => {
                return Err(Diag::new(pos, format!("the string returned by `{name}` is not used")));
            }
            "abs" => {
                argc(1)?;
                let Some(ty) = self.natural(&args[0])? else {
                    return Err(Diag::new(pos, "invalid constant expression"));
                };
                self.gen_expr(&args[0], ty)?;
                if ty.is_wide() {
                    self.e("bit 7,d");
                    self.uses_long = true;
                    self.e("call nz,rt_neg32");
                    return Ok(Some(ty));
                }
                if ty.signed() {
                    if ty.size() == 1 {
                        let l = self.new_label();
                        self.e("bit 7,a");
                        self.e(&format!("jr z,{l}"));
                        self.e("neg");
                        self.label(&l);
                    } else {
                        self.e("bit 7,h");
                        self.e("call nz,rt_neghl");
                    }
                }
                return Ok(Some(ty));
            }
            "min" | "max" => {
                argc(2)?;
                let Some(ty) = join(self.natural(&args[0])?, self.natural(&args[1])?) else {
                    return Err(Diag::new(pos, "invalid constant expression"));
                };
                if ty.is_wide() {
                    self.gen_wide_operands(&args[0], &args[1], ty, ty)?;
                    self.call32(&format!("rt_{name}32"));
                    return Ok(Some(ty));
                }
                let wide = if ty == Ty::Fixed { ty } else { Ty::int(2, ty.signed()) };
                let rhs = self.gen_operands(&args[0], &args[1], wide, wide)?;
                if let Rhs::Imm(v) = rhs {
                    self.e(&format!("ld de,{v}"));
                }
                let sign = if ty.signed() { "s" } else { "u" };
                self.e(&format!("call rt_{name}_{sign}16"));
                if ty.size() == 1 {
                    self.e("ld a,l");
                }
                return Ok(Some(ty));
            }
            "clamp" => {
                argc(3)?;
                let inner = Expr { kind: ExprKind::Call("max".into(), vec![args[0].clone(), args[1].clone()]), pos };
                return self.call("min", &[inner, args[2].clone()], pos);
            }
            "sqrt" => {
                argc(1)?;
                if self.is_fixed(&args[0])? {
                    // sqrt(x) * 256 = sqrt(raw * 256): 24-bit integer square root
                    self.gen_expr(&args[0], Ty::Fixed)?;
                    let l = self.new_label();
                    self.e("bit 7,h");
                    self.e(&format!("jr z,{l}"));
                    self.e("ld hl,0");
                    self.label(&l);
                    self.e("ld a,h");
                    self.e("ld h,l");
                    self.e("ld l,0");
                    self.e("call rt_isqrt24");
                    self.e("ex de,hl");
                    return Ok(Some(Ty::Fixed));
                }
                self.gen_expr(&args[0], Ty::Word)?;
                self.e("call rt_isqrt16");
                self.e("ld a,d");
                return Ok(Some(Ty::Byte));
            }
            "sin" | "cos" => {
                // angle: byte, 256 units per turn
                argc(1)?;
                self.uses_trig = true;
                self.gen_expr(&args[0], Ty::Byte)?;
                if name == "cos" {
                    self.e("add a,64");
                }
                self.e("ld l,a");
                self.e("ld h,0");
                self.e("add hl,hl");
                self.e("ld de,rt_sin_tab");
                self.e("add hl,de");
                self.e("ld a,(hl)");
                self.e("inc hl");
                self.e("ld h,(hl)");
                self.e("ld l,a");
                return Ok(Some(Ty::Fixed));
            }
            "atan2" => {
                argc(2)?;
                self.uses_trig = true;
                let ty = match join(self.natural(&args[0])?, self.natural(&args[1])?) {
                    Some(Ty::Fixed) => Ty::Fixed,
                    _ => Ty::SWord,
                };
                self.gen_expr(&args[1], ty)?;
                self.e("push hl");
                self.gen_expr(&args[0], ty)?;
                self.e("pop de");
                self.e("call rt_atan2");
                return Ok(Some(Ty::Byte));
            }
            "round" => {
                argc(1)?;
                self.gen_expr(&args[0], Ty::Fixed)?;
                self.e("ld de,128");
                self.e("add hl,de");
                self.e("ld l,h");
                self.e("ld a,h");
                self.e("rla");
                self.e("sbc a,a");
                self.e("ld h,a");
                return Ok(Some(Ty::SWord));
            }
            "random" => {
                // random(n): 0..n-1 (n = 0: full 16-bit value)
                argc(1)?;
                self.gen_expr(&args[0], Ty::Word)?;
                self.e("call rt_random");
                return Ok(Some(Ty::Word));
            }
            "seed" => {
                argc(1)?;
                self.gen_expr(&args[0], Ty::Word)?;
                self.e("call rt_seed");
                return Ok(None);
            }
            "pause" => {
                argc(1)?;
                self.gen_expr(&args[0], Ty::Word)?;
                self.e("call rt_pause");
                return Ok(None);
            }
            "any_key" => {
                argc(0)?;
                self.e("call rt_any_key");
                return Ok(Some(Ty::Bool));
            }
            "wait_key" => {
                argc(0)?;
                self.e("call rt_wait_key");
                return Ok(None);
            }
            "plot" | "point" | "hline" => {
                // D = y, HL = x, A = colour, BC = length (hline)
                let n = if name == "point" { 2 } else if name == "plot" { 3 } else { 4 };
                argc(n)?;
                let colour = if name == "point" { None } else { self.trivial8(&args[n - 1])? };
                if name != "point" && colour.is_none() {
                    self.gen_expr(&args[n - 1], Ty::Byte)?;
                    self.e("push af");
                }
                if name == "hline" {
                    self.gen_expr(&args[2], Ty::Word)?;
                    self.e("push hl");
                }
                // y = a byte variable +- a constant: loaded after x, no push
                let offset = match &args[1].kind {
                    ExprKind::Binary(op @ (BinOp::Add | BinOp::Sub), l, r) => match (self.trivial8(l)?, self.const_eval(r)) {
                        (Some(v), Some(k)) if v.starts_with('(') && (0..=255).contains(&k) => {
                            Some((v, if *op == BinOp::Add { "add a," } else { "sub " }, k))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                match self.trivial8(&args[1])? {
                    Some(y) => {
                        self.gen_expr(&args[0], Ty::Word)?;
                        self.e(&format!("ld a,{y}"));
                        self.e("ld d,a");
                    }
                    None if offset.is_some() => {
                        let (v, op, k) = offset.unwrap();
                        self.gen_expr(&args[0], Ty::Word)?;
                        self.e(&format!("ld a,{v}"));
                        self.e(&format!("{op}{k}"));
                        self.e("ld d,a");
                    }
                    None => {
                        self.gen_expr(&args[1], Ty::Byte)?;
                        self.e("push af");
                        self.gen_expr(&args[0], Ty::Word)?;
                        self.e("pop af");
                        self.e("ld d,a");
                    }
                }
                if name == "hline" {
                    self.e("pop bc");
                }
                match (name, colour) {
                    ("point", _) => {
                        self.e("call rt_point");
                        return Ok(Some(Ty::Byte));
                    }
                    (_, Some(c)) => self.e(&format!("ld a,{c}")),
                    (_, None) => self.e("pop af"),
                }
                self.e(if name == "plot" { "call rt_plot" } else { "call rt_hline" });
                return Ok(None);
            }
            "layer2_mode" => {
                argc(1)?;
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("call rt_l2_setmode");
                return Ok(None);
            }
            "layer2_width" => {
                argc(0)?;
                self.e("ld hl,(rt_l2wid)");
                return Ok(Some(Ty::Word));
            }
            "layer2_height" => {
                argc(0)?;
                self.e("ld a,(rt_l2hmax)");
                self.e("ld l,a");
                self.e("ld h,0");
                self.e("inc hl");
                return Ok(Some(Ty::Word));
            }
            "addr" => {
                argc(1)?;
                self.obj_of(&args[0])?;
                if Self::is_hw(&args[0], "nextreg") || Self::is_hw(&args[0], "port") {
                    return Err(Diag::new(args[0].pos, "registers and ports have no memory address"));
                }
                self.place_hl(&args[0])?;
                return Ok(Some(Ty::Word));
            }
            "dma_copy" => {
                // HL = source, DE = destination, BC = length
                argc(3)?;
                self.gen_expr(&args[2], Ty::Word)?;
                self.e("push hl");
                self.gen_expr(&args[1], Ty::Word)?;
                self.e("push hl");
                self.gen_expr(&args[0], Ty::Word)?;
                self.e("pop de");
                self.e("pop bc");
                self.e("call rt_dma_copy");
                return Ok(None);
            }
            "dma_fill" => {
                // DE = destination, BC = length, A = value
                argc(3)?;
                self.gen_expr(&args[2], Ty::Byte)?;
                self.e("push af");
                self.gen_expr(&args[1], Ty::Word)?;
                self.e("push hl");
                self.gen_expr(&args[0], Ty::Word)?;
                self.e("ex de,hl");
                self.e("pop bc");
                self.e("pop af");
                self.e("call rt_dma_fill");
                return Ok(None);
            }
            "layer2_flip" => {
                argc(0)?;
                self.e("call rt_l2_flip");
                return Ok(None);
            }
            "layer2_clear" => {
                argc(1)?;
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("call rt_l2_clear");
                return Ok(None);
            }
            "key" => {
                argc(1)?;
                if let Some(k) = self.const_eval(&args[0]) {
                    if !(0..64).contains(&k) || k % 8 > 4 {
                        return Err(Diag::new(args[0].pos, "invalid key code (use the KEY_ constants)"));
                    }
                }
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("call rt_key");
            
                return Ok(Some(Ty::Bool));
            }
            "sprite_load" => {
                argc(2)?;
                let found = match &args[1].kind {
                    ExprKind::Name(n) => self.lookup(n),
                    _ => None,
                };
                let Some(Sym::Asset { label, patterns: Some(count), .. }) = found else {
                    return Err(Diag::new(args[1].pos, "second argument must be a sprite asset (.png / .spr)"));
                };
                if let Some(first) = self.const_eval(&args[0]) {
                    if first < 0 || first + count as i64 > 64 {
                        return Err(Diag::new(
                            args[0].pos,
                            format!("patterns {first}..{} do not fit the 64 pattern slots", first + count as i64 - 1),
                        ));
                    }
                }
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e(&format!("ld hl,{label}"));
                self.e(&format!("ld d,{count}"));
                self.e("call rt_sprite_upload");
                return Ok(None);
            }
            "sprite_picture" => {
                // pattern p is the picture: a sprite of any size (one VDP
                // bitmap: the VDP walks one sprite on each line, not one for
                // every 16x16 cell)
                argc(2)?;
                let (label, w, h) = self.image_arg(&args[1])?;
                if w > 255 || h > 255 {
                    return Err(Diag::new(args[1].pos, format!("a sprite picture is at most 255x255 (this one is {w}x{h})")));
                }
                if let Some(p) = self.const_eval(&args[0]) {
                    if !(0..64).contains(&p) {
                        return Err(Diag::new(args[0].pos, "the pattern must be 0..63"));
                    }
                }
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e(&format!("ld hl,{label}"));
                self.e("call rt_sprite_picture");
                return Ok(None);
            }
            "draw_image" => {
                argc(3)?;
                let (label, _, _) = self.image_arg(&args[0])?;
                self.gen_expr(&args[1], Ty::SWord)?;
                self.e("ld (rt_img_x),hl");
                self.gen_expr(&args[2], Ty::SWord)?;
                self.e("ld (rt_img_y),hl");
                self.e(&format!("ld hl,{label}"));
                self.e("call rt_draw_image");
                return Ok(None);
            }
            "draw_image_part" => {
                argc(7)?;
                let (label, _, _) = self.image_arg(&args[0])?;
                for (arg, ty, var) in [
                    (&args[1], Ty::SWord, "rt_img_x"),
                    (&args[2], Ty::SWord, "rt_img_y"),
                    (&args[3], Ty::Word, "rt_img_px"),
                    (&args[4], Ty::Word, "rt_img_py"),
                    (&args[5], Ty::Word, "rt_img_pw"),
                    (&args[6], Ty::Word, "rt_img_ph"),
                ] {
                    self.gen_expr(arg, ty)?;
                    self.e(&format!("ld ({var}),hl"));
                }
                self.e(&format!("ld hl,{label}"));
                self.e("call rt_draw_part");
                return Ok(None);
            }
            "sample_play" | "sample_loop" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(Diag::new(pos, format!("`{name}` takes a sample and maybe a voice (0-2)")));
                }
                let label = self.sample_arg(&args[0])?;
                self.smp_voice(args.get(1))?;
                self.e(&format!("ld hl,{label}"));
                self.e(if name == "sample_loop" { "ld a,1" } else { "xor a" });
                self.e("call rt_smp_play");
                return Ok(None);
            }
            "music_play" | "music_once" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(Diag::new(pos, format!("`{name}` takes a music asset and an optional AY chip (0-2)")));
                }
                let label = match &args[0].kind {
                    ExprKind::Name(n) => match self.lookup(n) {
                        Some(Sym::Asset { label, .. }) if self.music.contains(&label) => label,
                        _ => return Err(Diag::new(args[0].pos, format!("`{n}` is not music (`asset name = \"file.pt3\"`)"))),
                    },
                    _ => return Err(Diag::new(args[0].pos, "expected the name of a music asset")),
                };
                if let Some(chip) = args.get(1) {
                    self.gen_expr(chip, Ty::Byte)?;
                    self.e("ld d,a");
                } else {
                    self.e("ld d,0");
                }
                self.e(&format!("ld hl,{label}"));
                self.e(if name == "music_play" { "ld a,1" } else { "xor a" });
                self.e("call rt_mus_play");
                return Ok(None);
            }
            "music_stop" => {
                argc(0)?;
                self.e("call rt_mus_stop");
                return Ok(None);
            }
            "music_playing" => {
                argc(0)?;
                self.e("ld a,(rt_mus_on)");
                return Ok(Some(Ty::Bool));
            }
            "sample_stop" | "sample_playing" => {
                if args.len() > 1 {
                    return Err(Diag::new(pos, format!("`{name}` takes a voice (0-2), or nothing for all")));
                }
                let stop = name == "sample_stop";
                if args.is_empty() {
                    self.e(if stop { "call rt_smp_stopall" } else { "call rt_smp_any" });
                } else {
                    self.smp_voice(args.first())?;
                    self.e(if stop { "call rt_smp_stop" } else { "call rt_smp_playing" });
                }
                return Ok(if stop { None } else { Some(Ty::Bool) });
            }
            "image_width" | "image_height" => {
                argc(1)?;
                let (_, w, h) = self.image_arg(&args[0])?;
                let v = if name == "image_width" { w } else { h };
                self.e(&format!("ld hl,{v}"));
                return Ok(Some(Ty::Word));
            }
            "kempston" => {
                // 0 (or no argument): joystick port 1, the cursor keys and
                // space; 1: joystick port 2
                if args.len() > 1 {
                    return Err(Diag::new(pos, format!("`kempston` expects 0 or 1 argument(s), got {}", args.len())));
                }
                match args.first().map(|a| (a, self.const_eval(a))) {
                    None | Some((_, Some(0))) => self.e("call rt_kempston"),
                    Some((_, Some(1))) => self.e("call rt_kempston2"),
                    Some((a, Some(_))) => {
                        return Err(Diag::new(a.pos, "`kempston` expects 0 (first joystick) or 1 (second)"));
                    }
                    Some((a, None)) => {
                        self.gen_expr(a, Ty::Byte)?;
                        self.e("call rt_kempston_n");
                    }
                }
                return Ok(Some(Ty::Byte));
            }
            "frames" => {
                argc(0)?;
                self.e("call rt_frames_get");
                return Ok(Some(Ty::Word));
            }
            "cls" => {
                argc(0)?;
                self.e("call rt_cls");
                return Ok(None);
            }
            "at" => {
                argc(2)?;
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("call rt_set_row");
                self.gen_expr(&args[1], Ty::Byte)?;
                self.e("call rt_set_col");
                return Ok(None);
            }
            "ink" => {
                argc(1)?;
                self.gen_expr(&args[0], Ty::Byte)?;
                self.e("call rt_set_ink");
                return Ok(None);
            }
            "memory" | "nextreg" | "port" => {
                return Err(Diag::new(pos, format!("`{name}` is accessed with `{name}[...]`, not called")))
            }
            _ => {}
        }
        if !self.funcs.contains_key(name) {
            return Err(Diag::new(pos, format!("undefined function `{name}`")));
        }
        let args: Vec<&Expr> = args.iter().collect();
        self.call_fn(name, &args, pos)
    }

    /// The class of the method being compiled (for `super`).
    fn cur_class(&self) -> Option<usize> {
        let (t, _) = self.cur_fn.split_once('.')?;
        self.struct_ids.get(t).copied()
    }

    /// `super.m()` / `Type.m(obj, ...)`: the class named instead of an object.
    fn static_method_owner(&self, obj: &Expr, pos: Pos) -> R<Option<usize>> {
        let ExprKind::Name(n) = &obj.kind else { return Ok(None) };
        if self.lookup(n).is_some() {
            return Ok(None);
        }
        if n == "super" {
            let parent = self.cur_class().and_then(|c| self.structs[c].parent);
            return match parent {
                Some(p) => Ok(Some(p)),
                None => Err(Diag::new(pos, "`super` can only be used in a method of a class that `extends` another")),
            };
        }
        Ok(self.struct_ids.get(n).copied())
    }

    fn method_key(&self, obj: &Expr, m: &str, pos: Pos) -> R<String> {
        if let Some(id) = self.static_method_owner(obj, pos)? {
            return self.structs[id]
                .methods
                .get(m)
                .cloned()
                .ok_or_else(|| Diag::new(pos, format!("`{}` has no method `{m}`", self.structs[id].name)));
        }
        let o = self.obj_of(obj)?;
        let (Lay::Struct(id), None) = (o.lay, o.len) else {
            return Err(Diag::new(pos, format!("`.{m}()` called on something that is not a struct/class value")));
        };
        self.structs[id]
            .methods
            .get(m)
            .cloned()
            .ok_or_else(|| Diag::new(pos, format!("`{}` has no method `{m}`", self.structs[id].name)))
    }

    fn method_call(&mut self, obj: &Expr, m: &str, args: &[Expr], pos: Pos) -> R<Option<Ty>> {
        let key = self.method_key(obj, m, pos)?;
        let this = Expr { kind: ExprKind::Name("self".into()), pos };
        let mut all: Vec<&Expr> = match &obj.kind {
            // `super.m(...)`: on self; `Type.m(obj, ...)`: the object is the first argument
            ExprKind::Name(n) if n == "super" && self.lookup(n).is_none() => vec![&this],
            _ if self.static_method_owner(obj, pos)?.is_some() => vec![],
            _ => vec![obj],
        };
        all.extend(args.iter());
        self.call_fn(&key, &all, pos)
    }

    /// Evaluate an argument for a parameter of layout `lay` into A/HL.
    /// Struct arguments are passed by reference (address in HL).
    fn gen_arg(&mut self, a: &Expr, lay: Lay) -> R<Ty> {
        match lay {
            Lay::Prim(t) => {
                self.gen_expr(a, t)?;
                Ok(t)
            }
            Lay::Str => {
                self.gen_str(a)?;
                // a function's string result is in the function's own buffer:
                // another argument, or the called function, may call it again
                let own = match &a.kind {
                    ExprKind::Call(n, _) => self.funcs.get(n).is_some_and(|f| f.ret_str.is_some()),
                    ExprKind::MethodCall(..) => true,
                    _ => false,
                };
                if own {
                    let t = self.str_temp();
                    self.e(&format!("ld de,{t}"));
                    self.e("call rt_scopy");
                    self.e(&format!("ld hl,{t}"));
                }
                Ok(Ty::Word)
            }
            Lay::Struct(id) => {
                if self.is_struct_maker(a) {
                    // a constructor, list or struct-returning call: build it in a temporary
                    let t = self.hidden_struct(id, a.pos);
                    self.struct_into(&t, id, a, true)?;
                    self.place_hl(&t)?;
                    return Ok(Ty::Word);
                }
                let o = self.obj_of(a)?;
                if !matches!(o.lay, Lay::Struct(s) if self.is_sub(s, id)) || o.len.is_some() {
                    return Err(Diag::new(a.pos, format!("expected a `{}` value", self.structs[id].name)));
                }
                self.place_hl(a)?;
                Ok(Ty::Word)
            }
        }
    }

    fn call_fn(&mut self, key: &str, args: &[&Expr], pos: Pos) -> R<Option<Ty>> {
        let sig = self.funcs[key].clone();
        let shown = if sig.params.first().is_some_and(|p| p.0 == "self") { sig.params.len() - 1 } else { sig.params.len() };
        if args.len() != sig.params.len() {
            return Err(Diag::new(
                pos,
                format!("`{key}` expects {shown} argument(s), got {}", args.len() + shown - sig.params.len()),
            ));
        }
        let caller = self.cur_fn.clone();
        self.calls.entry(caller.clone()).or_insert((pos, HashSet::new())).1.insert(key.to_string());
        // replaced by a frame save/restore if the call is recursive
        let _ = writeln!(self.code, "    ;@rec_save {caller}|{key}");
        // If no argument contains a call, store each one directly into the
        // callee's frame; otherwise evaluate all onto the stack first.
        // A function calling itself must not overwrite a parameter that a
        // later argument still reads: `gcd(b, a % b)`.
        let has_call = args.iter().any(|a| contains_call(a)) || (key == caller && args.len() > 1);
        if !has_call {
            for (a, (_, lay, slot)) in args.iter().zip(&sig.params) {
                let t = self.gen_arg(a, *lay)?;
                self.store(slot, t);
            }
        } else {
            let mut tys = Vec::new();
            for (a, (_, lay, _)) in args.iter().zip(&sig.params) {
                let t = self.gen_arg(a, *lay)?;
                self.push(t);
                tys.push(t);
            }
            for ((_, _, slot), t) in sig.params.iter().zip(tys).rev() {
                self.pop(t);
                self.store(slot, t);
            }
        }
        self.e(&format!("call {}", sig.label));
        let _ = writeln!(self.code, "    ;@rec_restore {caller}|{key}");
        Ok(sig.ret)
    }

    /// Recursion with static frames: a call from `f` to `g` where `g` can
    /// call back into `f` saves `f`'s frame on the stack before the
    /// arguments are evaluated and restores it after the call (the return
    /// value waits in the shadow registers). The markers left by `call_fn`
    /// become that code, or nothing for an ordinary call.
    /// Leave out the functions nothing refers to: from the main program, the
    /// data, the interrupt handlers and the methods, along the labels their
    /// code uses (calls, `asm` blocks, the arm of a known `if` only).
    fn drop_dead_functions(&mut self, prog: &Program) {
        let plain: HashSet<&str> = prog.items.iter().filter_map(|i| if let Item::Func(f) = i { Some(f.name.as_str()) } else { None }).collect();
        let keep_always = |key: &str| !plain.contains(key) || key == "sound_tick";
        let by_label: HashMap<&str, usize> = self.fn_chunks.iter().enumerate().map(|(i, c)| (c.1.as_str(), i)).collect();
        let mut live = vec![false; self.fn_chunks.len()];
        let mut work: Vec<usize> = Vec::new();
        let visit = |text: &str, live: &mut Vec<bool>, work: &mut Vec<usize>| {
            let b = text.as_bytes();
            let mut i = 0;
            while i < b.len() {
                if b[i].is_ascii_alphabetic() || b[i] == b'_' {
                    let st = i;
                    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                        i += 1;
                    }
                    if let Some(&k) = by_label.get(&text[st..i]) {
                        if !live[k] {
                            live[k] = true;
                            work.push(k);
                        }
                    }
                } else {
                    i += 1;
                }
            }
        };
        visit(&self.code, &mut live, &mut work);
        visit(&self.data, &mut live, &mut work);
        for (_, label, _) in &self.irqs {
            visit(label, &mut live, &mut work);
        }
        for (k, c) in self.fn_chunks.iter().enumerate() {
            if keep_always(&c.0) && !live[k] {
                live[k] = true;
                work.push(k);
            }
        }
        while let Some(k) = work.pop() {
            let text = self.fn_chunks[k].2.clone();
            visit(&text, &mut live, &mut work);
        }
        let mut k = 0;
        self.fn_chunks.retain(|_| {
            k += 1;
            live[k - 1]
        });
    }

    fn expand_recursion(&mut self) {
        let mut reach: HashMap<String, HashSet<String>> = HashMap::new();
        let mut reaches = |from: &str, to: &str| -> bool {
            let set = reach.entry(from.to_string()).or_insert_with(|| {
                let mut seen = HashSet::new();
                let mut stack = vec![from.to_string()];
                while let Some(n) = stack.pop() {
                    if let Some((_, cs)) = self.calls.get(&n) {
                        for c in cs {
                            if seen.insert(c.clone()) {
                                stack.push(c.clone());
                            }
                        }
                    }
                }
                seen
            });
            set.contains(to)
        };
        let mut used = false;
        let mut expand = |text: &str| -> String {
            if !text.contains(";@rec_") {
                return text.to_string();
            }
            let mut out = String::with_capacity(text.len());
            for line in text.lines() {
                let t = line.trim_start();
                let (save, rest) = if let Some(r) = t.strip_prefix(";@rec_save ") {
                    (true, r)
                } else if let Some(r) = t.strip_prefix(";@rec_restore ") {
                    (false, r)
                } else {
                    out.push_str(line);
                    out.push('\n');
                    continue;
                };
                let (caller, callee) = rest.split_once('|').unwrap();
                if caller == "main" || !reaches(callee, caller) {
                    continue;
                }
                let Some(frame) = self.frames.get(caller) else { continue };
                used = true;
                out.push_str(&frame_code(frame, save));
            }
            out
        };
        self.code = expand(&self.code);
        for c in &mut self.fn_chunks {
            c.2 = expand(&c.2);
        }
        self.uses_recursion = used;
    }

    fn string_label(&mut self, s: &str) -> String {
        if let Some(l) = self.strings.get(s) {
            return l.clone();
        }
        let l = format!("s_{}", self.strings.len());
        self.strings.insert(s.to_string(), l.clone());
        l
    }

}

impl Gen {
    /// The Agon program: a MOS executable at $040000. The runtime, the data
    /// and the stack form the 64K data segment; the code follows them and
    /// may run past its end.
    fn finish_agon(&self, opts: &Options) -> String {
        use crate::runtime_agon as rt;
        let code = if opts.optimize { peephole::optimize(&self.code) } else { self.code.clone() };
        let mut out = String::new();
        let _ = writeln!(out, "; Generated by lz80nc {} (LZ80N compiler, Agon) -- do not edit", env!("CARGO_PKG_VERSION"));
        out.push_str("    DEVICE AGON\n    ORG $040000\n\n");
        // layer2_flip: a double-buffered screen mode
        let uses = |what: &str| code.contains(what) || self.fn_chunks.iter().any(|c| c.2.contains(what));
        let flips = uses("call rt_l2_flip");
        let sprites = uses("rt_spr_") || uses("rt_sprite_upload");
        let _ = writeln!(out, "RT_L2_DBL equ {}\n", flips as u8);
        // the core (the same in every program), then its links
        out.push_str(&rt::core());
        out.push_str(rt::LINK);
        if sprites {
            out.push_str(rt::SPR);
        }
        // (a new screen mode: the VDP takes the sprites again)
        out.push_str(if sprites { "rt_spr_hook:\n    jp rt_spr_remode\n" } else { "rt_spr_hook:\n    ret\n" });
        let pictures = uses("call rt_draw_image") || uses("call rt_draw_part") || uses("call rt_sprite_picture");
        if pictures {
            out.push_str(rt::IMG);
        } else if sprites {
            out.push_str("rt_spr_picup:\n    ret\n");
        }
        let music = uses("rt_mus_");
        let sound = uses("call rt_ay_write") || music;
        if sound {
            out.push_str(rt::SND);
        }
        if music {
            out.push_str(rt::MUS);
        }
        let samples = uses("call rt_smp_");
        if samples {
            out.push_str(rt::SMP);
        }
        // the sound module's driver runs from vsync
        // (and the music's)
        if sound {
            out.push_str("rt_snd_hook:\n    jp rt_snd_run\nrt_snd_tick:\n");
            if let Some(f) = self.funcs.get("sound_tick") {
                let _ = writeln!(out, "    call {}", f.label);
            }
            out.push_str(if music { "    jp rt_mus_frame\n\n" } else { "    ret\n\n" });
        } else {
            out.push_str("rt_snd_hook:\n    ret\n");
        }
        // `interrupt frame`: the VBLANK interrupt (GPIO port B pin 1) chained
        // in front of MOS's handler
        let frame_irq = self.irqs.iter().find(|i| i.0.is_none()).map(|i| i.1.clone());
        match &frame_irq {
            Some(l) => {
                out.push_str(rt::IRQ);
                let _ = writeln!(out, "    call {l}\n    jp rt_isr_end\n");
            }
            None => out.push_str("rt_irq_restore:\n    ret\n"),
        }
        if self.uses_recursion {
            out.push_str(rt::RECURSION);
        }
        if self.uses_long {
            out.push_str(&runtime::long());
        }
        if self.uses_notes {
            out.push_str(&notes_asm());
        }
        if self.uses_trig {
            out.push_str(&trig_asm());
        }
        out.push_str("\n; ---- data ----\n");
        out.push_str(if flips { rt::TSH_DATA } else { rt::TSH_NONE });
        if sprites {
            out.push_str(rt::SPR_DATA);
        }
        if sound {
            out.push_str(rt::SND_DATA);
        }
        if samples {
            out.push_str(rt::SMP_DATA);
        }
        if music {
            out.push_str(rt::MUS_DATA);
        }
        if pictures {
            out.push_str(rt::IMG_DATA);
        }
        let mut strings: Vec<_> = self.strings.iter().collect();
        strings.sort_by(|a, b| a.1.cmp(b.1));
        for (s, l) in strings {
            let bytes: Vec<String> = s.bytes().chain(std::iter::once(0)).map(|b| b.to_string()).collect();
            let _ = writeln!(out, "{l}: db {}", bytes.join(","));
        }
        let mut ps: Vec<_> = self.pstrings.iter().collect();
        ps.sort_by(|a, b| a.1.cmp(b.1));
        for (s, l) in ps {
            let mut bytes = vec![s.len().to_string()];
            bytes.extend(s.bytes().map(|b| b.to_string()));
            let _ = writeln!(out, "{l}: db {}", bytes.join(","));
        }
        for (l, bytes) in &self.assets {
            let _ = writeln!(out, "{l}:");
            for chunk in bytes.chunks(16) {
                let row: Vec<String> = chunk.iter().map(|b| b.to_string()).collect();
                let _ = writeln!(out, "    db {}", row.join(","));
            }
        }
        out.push_str(&self.data);
        let _ = write!(
            out,
            "\n__stack_bottom:\n    ds {}\n__stack_top:\n    ASSERT __stack_top <= $050000, \"the data (variables, arrays, strings) and the stack do not fit in the 64K data segment\"\n\n; ---- main program ----\n__main:\n",
            rt::STACK_SIZE
        );
        for (label, len, noinit) in &self.agon_bss {
            if !noinit {
                let _ = writeln!(out, "    ld.lil hl,{label}\n    ld.lil bc,{len}\n    call rt_zero24");
            }
        }
        if frame_irq.is_some() {
            out.push_str("    call rt_irq_install\n");
        }
        out.push_str(&code);
        for (_, _, chunk) in &self.fn_chunks {
            out.push_str(&if opts.optimize { peephole::optimize(chunk) } else { chunk.clone() });
        }
        // pictures and other data above the 64K data segment
        for (label, bytes) in &self.agon_far {
            let _ = writeln!(out, "{label}:");
            for chunk in bytes.chunks(32) {
                let row: Vec<String> = chunk.iter().map(|b| b.to_string()).collect();
                let _ = writeln!(out, "    db {}", row.join(","));
            }
        }
        out.push_str("\n__program_end:\n");
        // `far` arrays without data: after the program, up to the MOS's area
        let mut off = 0;
        for (label, len, _) in &self.agon_bss {
            let _ = writeln!(out, "{label} equ __program_end + {off}");
            off += len;
        }
        let _ = writeln!(
            out,
            "    ASSERT __program_end + {off} <= $0AF000, \"the program and its far arrays need more than the Agon's 444K of memory\""
        );
        split_data_lines(&out)
    }

    fn zero_page(bytes: &[u8]) -> bool {
        bytes.iter().all(|&b| b == 0)
    }

    /// Pages cleared at startup.
    fn zero_pages(&self) -> Vec<u32> {
        self.far_pages
            .iter()
            .filter(|(p, b, _)| Self::zero_page(b) && !self.noinit_pages.contains(p))
            .map(|(p, _, _)| *p)
            .collect()
    }
}

/// smallest statement of the main program worth moving out (when needed)
const OUTLINE_MIN: usize = 48;

/// Estimated number of bytes the assembler makes of `text`. Exact for data,
/// slightly high rather than low for instructions.
fn asm_size(text: &str) -> usize {
    let mut n = 0;
    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if line.is_empty() || line.ends_with(':') {
            continue;
        }
        let line = match line.split_once(": ") {
            Some((lbl, rest)) if !lbl.contains(' ') && !lbl.contains('"') => rest.trim(),
            _ => line,
        };
        let (op, args) = match line.split_once(char::is_whitespace) {
            Some((o, a)) => (o.to_ascii_lowercase(), a.trim()),
            None => (line.to_ascii_lowercase(), ""),
        };
        n += match op.as_str() {
            "db" | "defb" | "dm" => data_items(args, 1),
            "dw" | "defw" => data_items(args, 2),
            "ds" | "defs" | "block" => args.split(',').next().and_then(|v| v.trim().parse().ok()).unwrap_or(0),
            "org" | "assert" | "mmu" | "device" | "opt" | "savenex" | "equ" | "align" | "if" | "endif" | "macro"
            | "endm" | "output" | "include" | "incbin" => 0,
            _ => insn_size(&op, args),
        };
    }
    n
}

fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            ';' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

fn data_items(args: &str, unit: usize) -> usize {
    let mut n = 0;
    let mut cur = String::new();
    let mut in_str = false;
    for c in args.chars().chain(std::iter::once(',')) {
        match c {
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            ',' if !in_str => {
                let t = cur.trim();
                if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
                    n += t.len() - 2;
                } else if !t.is_empty() {
                    n += unit;
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    n
}

fn insn_size(op: &str, args: &str) -> usize {
    let a = args.to_ascii_lowercase();
    let ops: Vec<&str> = a.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    const R8: &[&str] = &["a", "b", "c", "d", "e", "h", "l", "i", "r", "ixh", "ixl", "iyh", "iyl", "f"];
    const R16: &[&str] = &["bc", "de", "hl", "sp", "ix", "iy", "af", "af'"];
    const CC: &[&str] = &["z", "nz", "c", "nc", "p", "m", "pe", "po"];
    const IND: &[&str] = &["(hl)", "(bc)", "(de)", "(sp)", "(c)", "(ix)", "(iy)"];
    let is_reg = |o: &str| R8.contains(&o) || R16.contains(&o) || IND.contains(&o);
    let index = a.contains("ix") || a.contains("iy");
    let disp = a.contains("(ix+") || a.contains("(ix-") || a.contains("(iy+") || a.contains("(iy-");
    let mut size = match op {
        "jr" | "djnz" => return 2,
        "jp" | "call" => {
            if ops.last().is_some_and(|o| IND.contains(o)) {
                1
            } else {
                3
            }
        }
        "push" => {
            if ops.first().is_some_and(|o| R16.contains(o)) {
                1
            } else {
                4 // (push nn: expanded)
            }
        }
        "ret" | "rst" | "pop" | "ex" | "exx" | "di" | "ei" | "halt" | "nop" | "scf" | "ccf" | "cpl"
        | "daa" | "rla" | "rra" | "rlca" | "rrca" | "inc" | "dec" => 1,
        "nextreg" => {
            if ops.get(1) == Some(&"a") {
                3
            } else {
                4
            }
        }
        "ldir" | "lddr" | "ldi" | "ldd" | "cpir" | "cpdr" | "cpi" | "cpd" | "ini" | "outi" | "inir" | "otir"
        | "neg" | "reti" | "retn" | "im" | "rld" | "rrd" | "mul" | "swapnib" | "mirror" | "ldix" | "ldirx"
        | "lddx" | "lddrx" | "ldpirx" | "ldws" | "pixeldn" | "pixelad" | "setae" | "outinb" | "bsla" | "bsra"
        | "bsrl" | "bsrf" | "brlc" => 2,
        "test" => 3,
        "bit" | "set" | "res" | "rl" | "rr" | "rlc" | "rrc" | "sla" | "sra" | "srl" | "sll" | "sli" => 2,
        "in" | "out" => 2,
        "adc" | "sbc" if ops.first() == Some(&"hl") => 2,
        "add" if ops.first() == Some(&"hl") || ops.first() == Some(&"de") || ops.first() == Some(&"bc") => {
            match ops.get(1) {
                Some(&"a") => 2,
                Some(o) if R16.contains(o) => 1,
                _ => 4, // (add rr,nn: expanded)
            }
        }
        _ => {
            // ld / alu with an optional immediate or address
            let imm: Vec<&&str> = ops.iter().filter(|o| !is_reg(o) && !CC.contains(o)).collect();
            if imm.is_empty() {
                1
            } else {
                let wide = ops.iter().any(|o| R16.contains(o) && *o != "af")
                    || imm.iter().any(|o| o.starts_with('(') && !o.starts_with("(ix") && !o.starts_with("(iy"));
                if op == "ld" && ops.iter().any(|o| ["bc", "de", "sp"].contains(o)) && imm.iter().any(|o| o.starts_with('(')) {
                    4
                } else if wide {
                    3
                } else {
                    2
                }
            }
        }
    };
    if index {
        size += 1;
    }
    if disp {
        size += 1;
    }
    size
}

fn contains_call(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call(n, args) => Ty::from_name(n).is_none() || args.iter().any(contains_call),
        ExprKind::MethodCall(..) => true,
        ExprKind::Index(b, i) => contains_call(b) || contains_call(i),
        ExprKind::Field(b, _) => contains_call(b),
        ExprKind::Unary(_, x) => contains_call(x),
        ExprKind::Binary(_, l, r) => contains_call(l) || contains_call(r),
        _ => false,
    }
}

/// Magic multiplier for unsigned 16-bit division by `d`:
/// (17-bit?, M, s) with q = (x * M) >> (16 + s), checked for every x.
fn udiv_magic(d: u64) -> Option<(bool, u64, u32)> {
    for s in 0..=16u32 {
        let m = ((1u64 << (16 + s)) + d - 1) / d;
        if m < 0x10000 && (0..0x10000u64).all(|x| (x * m) >> (16 + s) == x / d) {
            return Some((false, m, s));
        }
    }
    for s in 1..=16u32 {
        let m = ((1u64 << (16 + s)) + d - 1) / d;
        if (0x10000..0x20000).contains(&m) {
            let mp = m - 0x10000;
            let ok = (0..0x10000u64).all(|x| {
                let t = (x * mp) >> 16;
                (((x - t) >> 1) + t) >> (s - 1) == x / d
            });
            if ok {
                return Some((true, mp, s));
            }
        }
    }
    None
}

/// The comparison that holds exactly when `op` does not.
fn negate_compare(op: BinOp) -> BinOp {
    match op {
        BinOp::Eq => BinOp::Ne,
        BinOp::Ne => BinOp::Eq,
        BinOp::Lt => BinOp::Ge,
        BinOp::Ge => BinOp::Lt,
        BinOp::Gt => BinOp::Le,
        _ => BinOp::Gt,
    }
}

/// Structurally equal expressions (positions ignored).
/// The operands of a `..` chain, left to right.
fn concat_parts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    if let ExprKind::Binary(BinOp::Concat, l, r) = &e.kind {
        concat_parts(l, out);
        concat_parts(r, out);
    } else {
        out.push(e);
    }
}

/// No user function or method is called while `e` is evaluated (the
/// built-in pure functions are fine).
fn no_calls(e: &Expr) -> bool {
    use ExprKind as K;
    const PURE: &[&str] = &[
        "str", "chr", "sub", "upper", "lower", "len", "abs", "min", "max", "sqrt", "sin", "cos", "byte", "sbyte",
        "word", "sword", "long", "fixed", "fixed16",
    ];
    match &e.kind {
        K::Int(_) | K::Fixed(_) | K::Bool(_) | K::Str(_) | K::Name(_) => true,
        K::Index(a, b) | K::Binary(_, a, b) => no_calls(a) && no_calls(b),
        K::Field(a, _) | K::Unary(_, a) => no_calls(a),
        K::Call(n, args) => PURE.contains(&n.as_str()) && args.iter().all(no_calls),
        K::MethodCall(..) => false,
        K::List(xs) => xs.iter().all(no_calls),
    }
}

fn same_expr(a: &Expr, b: &Expr) -> bool {
    use ExprKind as K;
    match (&a.kind, &b.kind) {
        (K::Int(x), K::Int(y)) | (K::Fixed(x), K::Fixed(y)) => x == y,
        (K::Bool(x), K::Bool(y)) => x == y,
        (K::Str(x), K::Str(y)) | (K::Name(x), K::Name(y)) => x == y,
        (K::Index(a1, a2), K::Index(b1, b2)) => same_expr(a1, b1) && same_expr(a2, b2),
        (K::Field(a1, f), K::Field(b1, g)) => f == g && same_expr(a1, b1),
        (K::Unary(o, x), K::Unary(p, y)) => std::mem::discriminant(o) == std::mem::discriminant(p) && same_expr(x, y),
        (K::Binary(o, a1, a2), K::Binary(p, b1, b2)) => o == p && same_expr(a1, b1) && same_expr(a2, b2),
        _ => false,
    }
}
