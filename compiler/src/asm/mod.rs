//! Built-in assembler: turns the generated eZ80 ADL assembly (the usual Z80 assembler
//! syntax, the subset `codegen`/`runtime` and inline `asm` blocks use)
//! straight into a MOS executable.
//!
//! Supported: the eZ80 instructions in ADL mode with the `.SIS`/`.LIS`/
//! `.SIL`/`.LIL` suffixes (see `ez80`); labels (`name:`, `name`, local
//! `.name` belonging to the last global label); `equ`; `OPT`, `DEVICE AGON`;
//! `ORG`; `DB`/`DEFB`/`DM`/`DZ` (numbers and strings), `DW`/`DEFW`, `DL`,
//! `DD`/`DWORD`, `DS`/`DEFS`/`BLOCK`; `ALIGN`; `ASSERT expr[, "message"]`;
//! `INCBIN "file"[, offset[, length]]`.
//!
//! Instruction sizes never depend on operand values, so the assembler repeats
//! the layout pass until the symbol values stop changing, then runs a final,
//! strict pass that writes the memory image and reports errors.

pub mod encode;
pub mod expr;
pub mod ez80;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use encode::split_operands;
use expr::{is_ident_char, is_ident_start, Scope, Value};

const MAX_PASSES: usize = 12;

#[derive(Debug, Clone)]
pub struct AsmError {
    /// 1-based line in the assembly source
    pub line: usize,
    pub msg: String,
    pub text: String,
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: error: {}\n    {}", self.line, self.msg, self.text.trim())
    }
}

pub struct Assembled {
    /// The memory image from $040000 to the last byte written (a MOS
    /// executable when the program starts with its header)
    pub bin: Option<Vec<u8>>,
    pub symbols: HashMap<String, i64>,
}

impl Assembled {

    /// A symbol file (`--sym`): `label: EQU value` lines.
    pub fn sym_file(&self) -> String {
        let mut v: Vec<_> = self.symbols.iter().collect();
        v.sort();
        v.iter().map(|(k, val)| format!("{k}: EQU 0x{:08X}\n", **val as u32)).collect()
    }
}

/// Assemble `src`. `base_dir` resolves `INCBIN` paths.
pub fn assemble(src: &str, base_dir: &Path) -> Result<Assembled, Vec<AsmError>> {
    let lines: Vec<Line> = src.lines().enumerate().map(|(i, t)| Line::parse(i + 1, t)).collect();
    let mut syms: HashMap<String, i64> = HashMap::new();
    let mut prev: Option<HashMap<String, i64>> = None;
    for _ in 0..MAX_PASSES {
        let mut p = Pass::new(&mut syms, false, base_dir);
        p.run(&lines);
        if prev.as_ref() == Some(&*p.syms) {
            break;
        }
        prev = Some(p.syms.clone());
    }
    let mut p = Pass::new(&mut syms, true, base_dir);
    p.run(&lines);
    if !p.errors.is_empty() {
        return Err(p.errors);
    }
    let bin = p.agon_image();
    Ok(Assembled { bin, symbols: syms })
}

// ---------------------------------------------------------------- lines

struct Line {
    no: usize,
    text: String,
    label: Option<String>,
    /// lower-case mnemonic / directive
    op: String,
    args: String,
}

/// Assembly names outside comments and quoted data, for dependency selection.
/// This uses the assembler's own identifier/comment rules, including AF'.
pub(crate) fn identifiers(src: &str) -> Vec<&str> {
    let mut names = Vec::new();
    for line in src.lines() {
        let line = strip_comment(line);
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' && quote == b'"' { i += 1; }
                    i += 1;
                }
                i += usize::from(i < bytes.len());
            } else if is_ident_start(bytes[i]) {
                let start = i;
                i += 1;
                while i < bytes.len() && is_ident_char(bytes[i]) { i += 1; }
                let name = &line[start..i];
                names.push(name);
                if name.eq_ignore_ascii_case("af") && bytes.get(i) == Some(&b'\'') { i += 1; }
            } else {
                i += 1;
            }
        }
    }
    names
}

/// Strip a `;` comment (outside quotes).
fn strip_comment(s: &str) -> &str {
    let b = s.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == b'\\' && q == b'"' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
        } else if c == b';' {
            return &s[..i];
        } else if c == b'"' {
            quote = Some(c);
        } else if c == b'\'' {
            // `af'` is a register name, not a quote
            let af = i >= 2 && b[i - 2..i].eq_ignore_ascii_case(b"af") && (i < 3 || !is_ident_char(b[i - 3]));
            if !af {
                quote = Some(c);
            }
        }
        i += 1;
    }
    s
}

impl Line {
    fn parse(no: usize, text: &str) -> Line {
        let body = strip_comment(text);
        let mut label = None;
        let mut rest = body;
        let b = body.as_bytes();
        if !b.is_empty() && is_ident_start(b[0]) {
            // label in column 0 (with or without a colon)
            let mut i = 0;
            while i < b.len() && is_ident_char(b[i]) {
                i += 1;
            }
            label = Some(body[..i].to_string());
            rest = &body[i..];
            rest = rest.strip_prefix(':').unwrap_or(rest);
        } else {
            // an indented `name:` is a label too
            let t = body.trim_start();
            let tb = t.as_bytes();
            if !tb.is_empty() && is_ident_start(tb[0]) {
                let mut i = 0;
                while i < tb.len() && is_ident_char(tb[i]) {
                    i += 1;
                }
                if tb.get(i) == Some(&b':') {
                    label = Some(t[..i].to_string());
                    rest = &t[i + 1..];
                }
            }
        }
        let rest = rest.trim();
        let (op, args) = match rest.find(|c: char| c.is_whitespace()) {
            Some(i) => (&rest[..i], rest[i..].trim()),
            None => (rest, ""),
        };
        Line { no, text: text.to_string(), label, op: op.to_ascii_lowercase(), args: args.to_string() }
    }
}

// ---------------------------------------------------------------- passes

struct Pass<'a> {
    syms: &'a mut HashMap<String, i64>,
    defined: HashSet<String>,
    strict: bool,
    base_dir: &'a Path,
    pc: i64,
    line_pc: i64,
    last_global: String,
    /// Agon RAM image ($040000..) and the end of what has been written
    amem: Vec<u8>,
    aend: i64,
    errors: Vec<AsmError>,
    cur_line: usize,
    cur_text: String,
}

struct View<'a> {
    syms: &'a HashMap<String, i64>,
    here: i64,
    last_global: &'a str,
}

impl Scope for View<'_> {
    fn symbol(&self, name: &str) -> Option<i64> {
        self.syms.get(name).copied()
    }
    fn here(&self) -> i64 {
        self.here
    }
    fn qualify(&self, name: &str) -> String {
        qualify(self.last_global, name)
    }
}

fn qualify(last_global: &str, name: &str) -> String {
    if name.starts_with('.') {
        format!("{last_global}{name}")
    } else {
        name.trim_start_matches('@').to_string()
    }
}

/// A whole-item string literal of a `db`: `"text"` or `'text'` (2+ chars).
fn string_lit(item: &str) -> Option<Vec<u8>> {
    let b = item.as_bytes();
    if b.len() < 2 {
        return None;
    }
    let q = b[0];
    if (q != b'"' && q != b'\'') || b[b.len() - 1] != q {
        return None;
    }
    let inner = &b[1..b.len() - 1];
    let mut out = vec![];
    let mut i = 0;
    while i < inner.len() {
        let c = inner[i];
        if c == q {
            return None; // `"a" + "b"`: not one literal
        }
        if c == b'\\' && q == b'"' && i + 1 < inner.len() {
            out.push(expr::unescape(inner[i + 1]));
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    if q == b'\'' && out.len() < 2 {
        return None; // 'c' is a number
    }
    Some(out)
}

fn unquote(s: &str) -> Option<&str> {
    let s = s.trim();
    (s.len() >= 2 && s.starts_with('"') && s.ends_with('"')).then(|| &s[1..s.len() - 1])
}

impl<'a> Pass<'a> {
    fn new(syms: &'a mut HashMap<String, i64>, strict: bool, base_dir: &'a Path) -> Self {
        Pass {
            syms,
            defined: HashSet::new(),
            strict,
            base_dir,
            pc: ez80::RAM_START,
            line_pc: ez80::RAM_START,
            last_global: String::new(),
            amem: if strict { vec![0; (ez80::RAM_END - ez80::RAM_START) as usize] } else { vec![] },
            aend: ez80::RAM_START,
            errors: vec![],
            cur_line: 0,
            cur_text: String::new(),
        }
    }

    fn error(&mut self, msg: impl Into<String>) {
        if self.strict {
            self.errors.push(AsmError { line: self.cur_line, msg: msg.into(), text: self.cur_text.clone() });
        }
    }

    fn view(&self) -> View<'_> {
        View { syms: self.syms, here: self.line_pc, last_global: &self.last_global }
    }

    /// Evaluate; undefined symbols are 0 outside the final pass.
    fn eval(&mut self, e: &str) -> Option<i64> {
        let r = expr::eval(e, &self.view());
        match r {
            Ok(Value::Known(v)) => Some(v),
            Ok(Value::Undefined(n)) => {
                if self.strict {
                    self.error(format!("undefined symbol `{n}`"));
                    None
                } else {
                    Some(0)
                }
            }
            Err(m) => {
                self.error(m);
                None
            }
        }
    }

    fn run(&mut self, lines: &[Line]) {
        for l in lines {
            self.cur_line = l.no;
            if self.strict {
                self.cur_text = l.text.clone();
            }
            self.line_pc = self.pc;
            self.line(l);
            if !self.errors.is_empty() && self.errors.len() > 50 {
                return;
            }
        }
    }

    fn define(&mut self, name: &str, value: i64) {
        let full = qualify(&self.last_global, name);
        if !name.starts_with('.') {
            self.last_global = full.clone();
        }
        if !self.defined.insert(full.clone()) {
            self.error(format!("label `{full}` defined twice"));
        }
        self.syms.insert(full, value);
    }

    fn line(&mut self, l: &Line) {
        if let Some(label) = &l.label {
            if matches!(l.op.as_str(), "equ" | "=" | "defl") {
                let v = self.eval(&l.args).unwrap_or(0);
                self.define(label, v);
                return;
            }
            self.define(label, self.pc);
        }
        if l.op.is_empty() {
            return;
        }
        match l.op.as_str() {
            "opt" | "output" | "display" | "end" => {}
            "device" => {
                if !l.args.trim().eq_ignore_ascii_case("agon") {
                    self.error(format!("only DEVICE AGON is supported, not `{}`", l.args));
                }
            }
            "org" => {
                let a = split_operands(&l.args);
                if let Some(v) = a.first().and_then(|e| self.eval(e)) {
                    self.pc = v;
                }
            }
            "mmu" => self.error("MMU: the Agon has no memory paging"),
            "savenex" => self.error("SAVENEX: an Agon program is written as a MOS executable"),
            "db" | "defb" | "byte" | "dm" | "defm" | "dz" => {
                for item in split_operands(&l.args) {
                    if let Some(bytes) = string_lit(&item) {
                        for b in bytes {
                            self.emit(b);
                        }
                    } else {
                        let v = self.eval(&item).unwrap_or(0);
                        if self.strict && !(-128..=255).contains(&v) {
                            self.error(format!("value {v} does not fit in a byte"));
                        }
                        self.emit(v as u8);
                    }
                }
                if l.op == "dz" {
                    self.emit(0);
                }
            }
            "dl" | "d24" | "dw24" => {
                for item in split_operands(&l.args) {
                    let v = self.eval(&item).unwrap_or(0);
                    if self.strict && !(-(1i64 << 23)..(1i64 << 24)).contains(&v) {
                        self.error(format!("value {v} does not fit in 24 bits"));
                    }
                    for b in &(v as u32).to_le_bytes()[..3] {
                        self.emit(*b);
                    }
                }
            }
            "dw" | "defw" | "word" => {
                for item in split_operands(&l.args) {
                    let mut v = self.eval(&item).unwrap_or(0);
                    // Agon: an address in the data segment is stored as its 16-bit offset
                    if v >> 16 == ez80::DATA_MB as i64 {
                        v &= 0xFFFF;
                    }
                    if self.strict && !(-32768..=65535).contains(&v) {
                        self.error(format!("value {v} does not fit in a word"));
                    }
                    for b in (v as u16).to_le_bytes() {
                        self.emit(b);
                    }
                }
            }
            "dd" | "defd" | "dword" => {
                for item in split_operands(&l.args) {
                    let v = self.eval(&item).unwrap_or(0);
                    if self.strict && !(-(1i64 << 31)..(1i64 << 32)).contains(&v) {
                        self.error(format!("value {v} does not fit in 32 bits"));
                    }
                    for b in (v as u32).to_le_bytes() {
                        self.emit(b);
                    }
                }
            }
            "ds" | "defs" | "block" => {
                let a = split_operands(&l.args);
                let n = a.first().and_then(|e| self.eval(e)).unwrap_or(0);
                let fill = a.get(1).and_then(|e| self.eval(e)).unwrap_or(0) as u8;
                if !(0..=0x10000).contains(&n) {
                    self.error(format!("bad DS size {n}"));
                    return;
                }
                for _ in 0..n {
                    self.emit(fill);
                }
            }
            "align" => {
                let a = split_operands(&l.args);
                let n = a.first().and_then(|e| self.eval(e)).unwrap_or(1).max(1);
                let fill = a.get(1).and_then(|e| self.eval(e)).unwrap_or(0) as u8;
                while self.pc % n != 0 {
                    self.emit(fill);
                }
            }
            "assert" => {
                if self.strict {
                    let a = split_operands(&l.args);
                    if let Some(v) = a.first().and_then(|e| self.eval(e)) {
                        if v == 0 {
                            let msg = a.get(1).and_then(|m| unquote(m)).unwrap_or("assertion failed");
                            self.error(msg.to_string());
                        }
                    }
                }
            }
            "incbin" => self.incbin(&l.args),
            mn => {
                let ops = split_operands(&l.args);
                let ctx_view = self.view();
                let r = ez80::encode_adl(mn, &ops, self.line_pc, &ctx_view, self.strict);
                match r {
                    Ok(bytes) => {
                        for b in bytes {
                            self.emit(b);
                        }
                    }
                    Err(e) => {
                        self.error(e);
                    }
                }
            }
        }
    }

    /// Write one byte at `pc`.
    fn emit(&mut self, b: u8) {
        if !(ez80::RAM_START..ez80::RAM_END).contains(&self.pc) {
            self.error(format!("address ${:06X} outside the Agon's RAM ($040000-$0BFFFF)", self.pc));
            self.pc = ez80::RAM_START;
        }
        if self.strict {
            self.amem[(self.pc - ez80::RAM_START) as usize] = b;
        }
        self.pc += 1;
        self.aend = self.aend.max(self.pc);
    }

    fn incbin(&mut self, args: &str) {
        let a = split_operands(args);
        let Some(name) = a.first().and_then(|n| unquote(n)) else {
            self.error("INCBIN needs a quoted file name");
            return;
        };
        let path: PathBuf = self.base_dir.join(name);
        // (tests: the support files of the self-hosted compiler)
        #[cfg(test)]
        let path = if path.exists() { path } else { crate::tests_selfhost::sh_support_dir().join(name) };
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) => {
                // the size must be known in every pass
                self.errors.push(AsmError { line: self.cur_line, msg: format!("{}: {e}", path.display()), text: self.cur_text.clone() });
                return;
            }
        };
        let off = a.get(1).and_then(|e| self.eval(e)).unwrap_or(0).max(0) as usize;
        let len = a.get(2).and_then(|e| self.eval(e)).map(|l| l as usize).unwrap_or(data.len().saturating_sub(off));
        let Some(slice) = data.get(off..off + len) else {
            self.error("INCBIN offset/length outside the file");
            return;
        };
        for &b in slice {
            self.emit(b);
        }
    }

    /// The bytes from $040000 to the last one written.
    fn agon_image(&self) -> Option<Vec<u8>> {
        (!self.amem.is_empty()).then(|| self.amem[..(self.aend - ez80::RAM_START) as usize].to_vec())
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn asm(src: &str) -> Assembled {
        match assemble(src, Path::new(".")) {
            Ok(a) => a,
            Err(e) => panic!("{}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")),
        }
    }

    #[test]
    fn forward_labels_and_locals() {
        let a = asm(r#"
    DEVICE AGON
    ORG $040000
start:
    jr .fwd
    nop
.fwd:
    ld hl,data + 1
    jp other.fwd
other:
    nop
.fwd: ret
LEN equ end - data
data: db "ab",0,'c'
    dw $1234, LEN
end:
    ASSERT LEN == 8, "len"
"#);
        assert_eq!(a.symbols["start.fwd"], 0x040003);
        assert_eq!(a.symbols["other.fwd"], 0x04000C);
        assert_eq!(a.symbols["LEN"], 8);
        let bin = a.bin.unwrap();
        assert_eq!(&bin[0..3], &[0x18, 0x01, 0x00]);
        assert_eq!(&bin[3..7], &[0x40, 0x21, 0x0E, 0x00], "ld.sis: the data segment");
        assert_eq!(&bin[0x0D..0x13], &[b'a', b'b', 0, b'c', 0x34, 0x12]);
    }

    #[test]
    fn errors() {
        let e = assemble("    ld a,nosuch\n", Path::new(".")).err().unwrap();
        assert!(e[0].msg.contains("undefined symbol `nosuch`"));
        let e = assemble("x: nop\nx: nop\n", Path::new(".")).err().unwrap();
        assert!(e[0].msg.contains("twice"));
        let e = assemble("    jr far\n    ds 200\nfar: nop\n", Path::new(".")).err().unwrap();
        assert!(e[0].msg.contains("out of range"));
        let e = assemble("    ASSERT 1 > 2, \"too big\"\n", Path::new(".")).err().unwrap();
        assert_eq!(e[0].msg, "too big");
        let e = assemble("    MMU 1 e, 28\n", Path::new(".")).err().unwrap();
        assert!(e[0].msg.contains("no memory paging"));
        let e = assemble("    DEVICE ZXSPECTRUMNEXT\n", Path::new(".")).err().unwrap();
        assert!(e[0].msg.contains("only DEVICE AGON"));
    }
}
