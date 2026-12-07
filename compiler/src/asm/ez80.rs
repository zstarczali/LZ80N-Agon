//! eZ80 ADL encoding for the Agon target (`DEVICE AGON`).
//!
//! The code runs in ADL (24-bit) mode, so it can be anywhere in the 512K
//! RAM, while the data (variables, strings, the runtime's tables and the
//! stack) live in one 64K segment, `MB`:0000..FFFF. The generated Z80
//! assembly computes with 16-bit values, so every instruction that reaches
//! memory or a 16-bit register gets the `.SIS` prefix ($40): it then works
//! exactly as on a Z80 (16-bit results and flags, addresses in the segment),
//! with 16-bit immediates. The rest is native ADL:
//! * control flow (`jp`, `call`, `jr`, `djnz`, `ret`, `rst`), with 24-bit targets;
//! * the stack (`push`, `pop`, `ex (sp),hl`, `ld sp,hl`, `add hl,sp`, `inc sp`):
//!   3 bytes an entry, so 16-bit values keep working, `SPL` is in the segment;
//! * 8-bit register-only instructions, which have no 16/24-bit form.
//!
//! An explicit suffix (`ld.lil hl,label`, `rst.lil $08`, `ld.sis ...`) sets the
//! mode of one instruction. Extended mnemonics with a short eZ80 equivalent
//! are expanded (`mul d,e` -> `mlt de`, `add hl,a`, barrel shifts, ...); other
//! instructions the eZ80 lacks are errors.

use super::encode::{encode, Ctx};
use super::expr::Scope;

/// The 64K data segment: `MB` while the program runs (MOS loads it at $040000).
pub const DATA_MB: u8 = 0x04;
/// RAM of an Agon: $040000..$0BFFFF (512K).
pub const RAM_START: i64 = 0x040000;
pub const RAM_END: i64 = 0x0C0000;

const SIS: u8 = 0x40;
const LIS: u8 = 0x49;
const SIL: u8 = 0x52;
const LIL: u8 = 0x5B;

fn is_reg16(op: &str) -> bool {
    matches!(op, "bc" | "de" | "hl" | "sp" | "ix" | "iy")
}

/// Does an operand read or write memory, or a 16-bit register?
fn wide(op: &str) -> bool {
    let o = op.trim().to_ascii_lowercase();
    is_reg16(&o) || o.starts_with('(')
}

fn unsupported(mn: &str) -> String {
    format!("`{mn}` is not an eZ80 instruction")
}

/// Encode one instruction (`mn` lower case, maybe with a `.sis`/`.lil`...
/// suffix) in ADL mode at `pc`.
pub fn encode_adl(mn: &str, ops: &[String], pc: i64, scope: &dyn Scope, strict: bool) -> Result<Vec<u8>, String> {
    let (base, suffix) = match mn.split_once('.') {
        Some((b, s)) => (b, Some(s)),
        None => (mn, None),
    };
    let ctx = |long: bool, short_data: bool| Ctx { scope, strict, long, mb: if short_data { Some(DATA_MB) } else { None } };
    if let Some(s) = suffix {
        // explicit: S/L = 16/24-bit data, then IS/IL = 16/24-bit immediates
        let (prefix, long_imm, short_data) = match s {
            "sis" => (SIS, false, true),
            "lis" => (LIS, false, false),
            "sil" | "s" => (SIL, true, true),
            "lil" | "l" => (LIL, true, false),
            _ => return Err(format!("unknown eZ80 suffix `.{s}`")),
        };
        let body = ez80_only(base, ops, &ctx(long_imm, short_data))
            .unwrap_or_else(|| encode(base, ops, pc + 1, &ctx(long_imm, short_data)))?;
        return Ok([vec![prefix], body].concat());
    }
    if let Some(r) = ez80_only(base, ops, &ctx(true, false)) {
        return r;
    }
    if let Some(r) = extended_mnemonic(base, ops, pc, scope, strict) {
        return r;
    }
    let lo: Vec<String> = ops.iter().map(|o| o.trim().to_ascii_lowercase()).collect();
    let lo: Vec<&str> = lo.iter().map(|s| s.as_str()).collect();
    let native = match base {
        "jp" | "call" | "jr" | "djnz" | "ret" | "reti" | "retn" | "rst" | "push" | "pop" | "halt" | "di" | "ei" | "im"
        | "nop" | "exx" | "in" | "out" => true,
        "ex" => true, // de,hl / af,af' / (sp),hl: all three swap whole registers
        // SPL: the stack is 3 bytes an entry
        "inc" | "dec" if lo == ["sp"] => true,
        "add" if lo == ["hl", "sp"] => true,
        "ld" if lo.first() == Some(&"sp") || lo.get(1) == Some(&"sp") => true,
        // block instructions use (HL), (DE) and BC
        "ldi" | "ldir" | "ldd" | "lddr" | "cpi" | "cpir" | "cpd" | "cpdr" | "rld" | "rrd" | "ini" | "inir" | "ind"
        | "indr" | "outi" | "otir" | "outd" | "otdr" => false,
        _ => !lo.iter().any(|o| wide(o)),
    };
    if native {
        encode(base, ops, pc, &ctx(true, false))
    } else {
        let body = encode(base, ops, pc + 1, &ctx(false, true))?;
        Ok([vec![SIS], body].concat())
    }
}

/// Instructions only the eZ80 has.
fn ez80_only(mn: &str, ops: &[String], c: &Ctx) -> Option<Result<Vec<u8>, String>> {
    let lo: Vec<String> = ops.iter().map(|o| o.trim().to_ascii_lowercase()).collect();
    let lo: Vec<&str> = lo.iter().map(|s| s.as_str()).collect();
    let rr = |r: &str| match r {
        "bc" => Some(0u8),
        "de" => Some(1),
        "hl" => Some(2),
        "sp" => Some(3),
        _ => None,
    };
    Some(match (mn, lo.as_slice()) {
        ("mlt", [r]) => match rr(r) {
            Some(n) => Ok(vec![0xED, 0x4C | (n << 4)]),
            None => Err(format!("invalid instruction `mlt {r}`")),
        },
        ("ld", ["mb", "a"]) => Ok(vec![0xED, 0x6D]),
        ("ld", ["a", "mb"]) => Ok(vec![0xED, 0x6E]),
        ("tst", ["a", n]) | ("tst", [n]) if !n.starts_with('(') && *n != "a" => c.byte(n).map(|b| vec![0xED, 0x64, b]),
        ("stmix", []) => Ok(vec![0xED, 0x7D]),
        ("rsmix", []) => Ok(vec![0xED, 0x7E]),
        ("slp", []) => Ok(vec![0xED, 0x76]),
        _ => return None,
    })
}

/// Extended mnemonics (`mul d,e`, `add hl,a`, `test n`, barrel shifts, ...) as
/// eZ80 sequences (flags may differ).
fn extended_mnemonic(mn: &str, ops: &[String], pc: i64, scope: &dyn Scope, strict: bool) -> Option<Result<Vec<u8>, String>> {
    let lo: Vec<String> = ops.iter().map(|o| o.trim().to_ascii_lowercase()).collect();
    let lo: Vec<&str> = lo.iter().map(|s| s.as_str()).collect();
    // a sequence of simple instructions (no labels, no immediates beyond `imm`)
    let seq = |lines: &[&str]| -> Result<Vec<u8>, String> {
        let mut out = vec![];
        for l in lines {
            let (m, rest) = l.split_once(' ').unwrap_or((l, ""));
            let ops = super::encode::split_operands(rest);
            out.extend(encode_adl(m, &ops, pc + out.len() as i64, scope, strict)?);
        }
        Ok(out)
    };
    Some(match (mn, lo.as_slice()) {
        ("mul", []) | ("mul", ["d", "e"]) => Ok(vec![0xED, 0x5C]), // mlt de
        ("swapnib", []) => Ok(vec![0x07, 0x07, 0x07, 0x07]),       // 4 x rlca
        // push bc / ld c,a / ld b,8 / .l: rr c / rla / djnz .l / pop bc
        ("mirror", []) | ("mirror", ["a"]) => Ok(vec![0xC5, 0x4F, 0x06, 0x08, 0xCB, 0x19, 0x17, 0x10, 0xFB, 0xC1]),
        ("test", [n]) => {
            let c = Ctx { scope, strict, long: false, mb: None };
            let n = n.trim_start_matches('(').trim_end_matches(')');
            c.byte(n).map(|b| vec![0xED, 0x64, b])
        }
        ("add", ["hl", "a"]) => seq(&["push de", "ld e,a", "ld d,0", "add hl,de", "pop de"]),
        ("add", ["de", "a"]) => seq(&["push hl", "ld l,a", "ld h,0", "add hl,de", "ex de,hl", "pop hl"]),
        ("add", ["bc", "a"]) => seq(&["push hl", "ld l,a", "ld h,0", "add hl,bc", "ld b,h", "ld c,l", "pop hl"]),
        ("add", ["hl", n]) if !is_reg16(n) && !n.starts_with('(') => {
            let ld = format!("ld de,{}", ops[1].trim());
            seq(&["push de", &ld, "add hl,de", "pop de"])
        }
        ("add", [r @ ("de" | "bc"), n]) if !is_reg16(n) && !n.starts_with('(') => {
            let ld = format!("ld hl,{}", ops[1].trim());
            let back: &[&str] = if *r == "de" { &["ex de,hl"] } else { &["ld b,h", "ld c,l"] };
            let add = format!("add hl,{r}");
            let mut lines = vec!["push hl", ld.as_str(), add.as_str()];
            lines.extend_from_slice(back);
            lines.push("pop hl");
            seq(&lines)
        }
        // barrel shifts of DE by B & 31: push af / push bc / ld a,b / and 31 /
        // jr z,.d / ld b,a / .l: <shift> / djnz .l / .d: pop bc / pop af
        ("bsla" | "bsra" | "bsrl", ["de", "b"]) => {
            let shift: [u8; 4] = match mn {
                "bsla" => [0xCB, 0x23, 0xCB, 0x12], // sla e / rl d
                "bsra" => [0xCB, 0x2A, 0xCB, 0x1B], // sra d / rr e
                _ => [0xCB, 0x3A, 0xCB, 0x1B],      // srl d / rr e
            };
            Ok([&[0xF5, 0xC5, 0x78, 0xE6, 0x1F, 0x28, 0x07, 0x47][..], &shift, &[0x10, 0xFA, 0xC1, 0xF1]].concat())
        }
        ("nextreg" | "ldirx" | "ldix" | "lddx" | "lddrx" | "ldpirx" | "ldws" | "pixeldn" | "pixelad" | "setae"
        | "outinb" | "bsrf" | "brlc", _) => Err(unsupported(mn)),
        ("push", [n]) if !is_reg16(n) && *n != "af" => Err(unsupported("push nn")),
        ("jp", ["(c)"]) => Err(unsupported("jp (c)")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct S(HashMap<String, i64>);
    impl Scope for S {
        fn symbol(&self, n: &str) -> Option<i64> {
            self.0.get(n).copied()
        }
        fn here(&self) -> i64 {
            0x040100
        }
        fn qualify(&self, n: &str) -> String {
            n.to_string()
        }
    }

    fn enc(line: &str) -> Result<Vec<u8>, String> {
        let s = S(HashMap::from([
            ("data".to_string(), 0x041234i64),
            ("code".to_string(), 0x052345),
            ("near".to_string(), 0x040110),
        ]));
        let line = line.trim();
        let (mn, rest) = line.split_once(' ').unwrap_or((line, ""));
        encode_adl(&mn.to_ascii_lowercase(), &super::super::encode::split_operands(rest), 0x040100, &s, true)
    }

    #[test]
    fn adl_encodings() {
        let cases: &[(&str, &[u8])] = &[
            // control flow: native, 24-bit targets
            ("jp code", &[0xC3, 0x45, 0x23, 0x05]),
            ("call nz,code", &[0xC4, 0x45, 0x23, 0x05]),
            ("jr near", &[0x18, 0x0E]),
            ("ret", &[0xC9]),
            ("rst $10", &[0xD7]),
            ("push hl", &[0xE5]),
            ("pop af", &[0xF1]),
            ("ex (sp),hl", &[0xE3]),
            ("ex de,hl", &[0xEB]),
            ("ld sp,hl", &[0xF9]),
            ("add hl,sp", &[0x39]),
            ("jp (hl)", &[0xE9]),
            // 8-bit registers: native
            ("ld a,b", &[0x78]),
            ("add a,5", &[0xC6, 0x05]),
            ("srl a", &[0xCB, 0x3F]),
            ("ld ixh,a", &[0xDD, 0x67]),
            // data: .SIS, 16-bit, addresses in the segment
            ("ld a,(data)", &[0x40, 0x3A, 0x34, 0x12]),
            ("ld (data),hl", &[0x40, 0x22, 0x34, 0x12]),
            ("ld hl,data", &[0x40, 0x21, 0x34, 0x12]),
            ("ld de,-1", &[0x40, 0x11, 0xFF, 0xFF]),
            ("ld a,(hl)", &[0x40, 0x7E]),
            ("ld (ix+3),a", &[0x40, 0xDD, 0x77, 0x03]),
            ("add hl,de", &[0x40, 0x19]),
            ("sbc hl,bc", &[0x40, 0xED, 0x42]),
            ("inc hl", &[0x40, 0x23]),
            ("ldir", &[0x40, 0xED, 0xB0]),
            ("bit 7,(hl)", &[0x40, 0xCB, 0x7E]),
            // explicit suffixes
            ("ld.lil hl,code", &[0x5B, 0x21, 0x45, 0x23, 0x05]),
            ("rst.lil $08", &[0x5B, 0xCF]),
            ("ld.sis hl,(data)", &[0x40, 0x2A, 0x34, 0x12]),
            // eZ80
            ("mlt de", &[0xED, 0x5C]),
            ("ld mb,a", &[0xED, 0x6D]),
            ("tst a,$80", &[0xED, 0x64, 0x80]),
            // extended mnemonics
            ("mul d,e", &[0xED, 0x5C]),
            ("test $0F", &[0xED, 0x64, 0x0F]),
            ("add hl,a", &[0xD5, 0x5F, 0x16, 0x00, 0x40, 0x19, 0xD1]),
            ("swapnib", &[0x07, 0x07, 0x07, 0x07]),
        ];
        for (src, want) in cases {
            assert_eq!(enc(src).unwrap_or_else(|e| panic!("{src}: {e}")), *want, "{src}");
        }
    }

    #[test]
    fn adl_errors() {
        // 16-bit data access to code beyond the segment
        assert!(enc("ld hl,code").unwrap_err().contains("outside the data segment"));
        assert!(enc("nextreg $07,3").unwrap_err().contains("not an eZ80 instruction"));
        assert!(enc("ldirx").unwrap_err().contains("not an eZ80 instruction"));
    }
}
