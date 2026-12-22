//! Peephole optimizer over the generated assembly text.
//!
//! Works on compiler-generated code only (the runtime is hand-written).
//! Inline `asm` blocks are never touched: they are bracketed by
//! `; asm begin` / `; asm end` comments and act as barriers.

use std::collections::{HashMap, HashSet};

pub fn optimize(code: &str) -> String {
    let mut lines: Vec<String> = code.lines().map(str::to_string).collect();
    loop {
        let before = lines.len();
        let mut changed = false;
        lines = pass(lines, &mut changed);
        lines = reg_cache(lines, &mut changed);
        lines = thread_jumps(lines, &mut changed);
        lines = drop_unused_labels(lines, &mut changed);
        if !changed && lines.len() == before {
            break;
        }
    }
    let mut out = native16(lines).join("\n");
    out.push('\n');
    out
}

/// The last pass: `inc`/`dec` of a register pair and `add hl,rr` without the
/// `.SIS` prefix, one byte and one cycle less. The 24-bit instruction gives
/// the same low 16 bits, and the generated code never relies on the upper
/// byte (a 24-bit address is made with `.lil` loads). `add` sets its carry
/// from bit 23, so it is only changed where the carry is dead. The assembler
/// adds the prefix to the plain mnemonic: the opcode is written as `db`.
fn native16(lines: Vec<String>) -> Vec<String> {
    let mut in_asm = false;
    let mut out = Vec::with_capacity(lines.len());
    for (i, l) in lines.iter().enumerate() {
        match l.trim() {
            "; asm begin" => in_asm = true,
            "; asm end" => in_asm = false,
            _ => {}
        }
        let op = match ins(l) {
            Some(c) if !in_asm => match c {
                "inc bc" => Some(0x03),
                "inc de" => Some(0x13),
                "inc hl" => Some(0x23),
                "dec bc" => Some(0x0B),
                "dec de" => Some(0x1B),
                "dec hl" => Some(0x2B),
                "add hl,bc" if carry_dead(&lines[i + 1..]) => Some(0x09),
                "add hl,de" if carry_dead(&lines[i + 1..]) => Some(0x19),
                "add hl,hl" if carry_dead(&lines[i + 1..]) => Some(0x29),
                _ => None,
            },
            _ => None,
        };
        out.push(match op {
            Some(b) => format!("    db ${b:02X}                  ; {} (24-bit)", ins(l).unwrap()),
            None => l.clone(),
        });
    }
    out
}

/// Is the carry set again before anything can read it? Only what surely
/// leaves it alone is passed over; a label, a jump or inline asm: no.
fn carry_dead(rest: &[String]) -> bool {
    for l in rest {
        if l.trim() == "; asm begin" {
            return false;
        }
        if is_comment(l) || l.trim().is_empty() {
            continue;
        }
        let Some(c) = ins(l) else { return false };
        let (mn, ops) = c.split_once(' ').unwrap_or((c, ""));
        match mn {
            "ld" | "inc" | "dec" => {}
            "ex" if ops == "de,hl" => {}
            "push" | "pop" if ops != "af" => {}
            // (no function or runtime routine takes the carry)
            "call" => return !ops.contains(','),
            "ret" => return ops.is_empty(),
            "or" | "and" | "xor" | "cp" | "sub" | "add" | "srl" | "sra" | "sla" => return true,
            _ => return false,
        }
    }
    false
}

/// Remove compiler-generated `__Lnn:` labels that nothing refers to.
fn drop_unused_labels(lines: Vec<String>, changed: &mut bool) -> Vec<String> {
    use std::collections::HashSet;
    let mut used = HashSet::new();
    for l in &lines {
        if is_label(l) {
            continue;
        }
        let code = l.split(';').next().unwrap_or("");
        for tok in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if tok.starts_with("__L") {
                used.insert(tok.to_string());
            }
        }
    }
    let before = lines.len();
    let out: Vec<String> = lines
        .into_iter()
        .filter(|l| {
            let name = l.trim_end().trim_end_matches(':');
            !(is_label(l) && name.starts_with("__L") && !used.contains(name))
        })
        .collect();
    if out.len() != before {
        *changed = true;
    }
    out
}

/// A jump to a compiler label whose first instruction is an unconditional
/// `jp X` goes straight to X.
fn thread_jumps(mut lines: Vec<String>, changed: &mut bool) -> Vec<String> {
    use std::collections::HashMap;
    let mut first: HashMap<String, String> = HashMap::new();
    let mut in_asm = false;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t == "; asm begin" {
            in_asm = true;
        } else if t == "; asm end" {
            in_asm = false;
        }
        if in_asm || !is_label(l) {
            continue;
        }
        let name = l.trim_end().trim_end_matches(':');
        if !name.starts_with("__L") {
            continue;
        }
        let next = lines[i + 1..].iter().find(|n| !is_label(n) && !is_comment(n));
        if let Some(target) = next.and_then(|n| ins(n)).and_then(|n| n.strip_prefix("jp ")) {
            if target.starts_with("__L") && !target.contains(',') && target != name {
                first.insert(name.to_string(), target.to_string());
            }
        }
    }
    let resolve = |t: &str| {
        let mut t = t.to_string();
        for _ in 0..8 {
            match first.get(&t) {
                Some(n) => t = n.clone(),
                None => break,
            }
        }
        t
    };
    in_asm = false;
    for l in lines.iter_mut() {
        let t = l.trim();
        if t == "; asm begin" {
            in_asm = true;
        } else if t == "; asm end" {
            in_asm = false;
        }
        let Some(cur) = (if in_asm { None } else { ins(l) }) else { continue };
        let Some(rest) = cur.strip_prefix("jp ") else { continue };
        let (cc, target) = match rest.split_once(',') {
            Some((c, t)) => (Some(c), t),
            None => (None, rest),
        };
        if !first.contains_key(target) {
            continue;
        }
        let new = resolve(target);
        if new != target {
            *l = match cc {
                Some(c) => format!("    jp {c},{new}"),
                None => format!("    jp {new}"),
            };
            *changed = true;
        }
    }
    lines
}

fn invert(cc: &str) -> Option<&'static str> {
    Some(match cc {
        "z" => "nz",
        "nz" => "z",
        "c" => "nc",
        "nc" => "c",
        "p" => "m",
        "m" => "p",
        "pe" => "po",
        "po" => "pe",
        _ => return None,
    })
}

/// What a register is known to hold: a constant (or an address) or the
/// contents of a labelled memory cell.
#[derive(Clone, PartialEq, Debug)]
enum Known {
    Imm(String),
    Mem(String),
}

/// The register cache: inside a basic block, follows what A, HL and DE hold
/// and drops a load that would not change the register (`ld hl,(g_x)` when
/// HL already holds g_x) and a store of a value that is already there. Only
/// `ld` instructions are dropped, so the flags never change. Labels, calls,
/// inline asm and any instruction it does not know forget everything; a
/// store to memory forgets every register's memory cell.
fn reg_cache(lines: Vec<String>, changed: &mut bool) -> Vec<String> {
    // 0: A, 1: HL, 2: DE
    let mut st: [Option<Known>; 3] = [None, None, None];
    let mut out = Vec::with_capacity(lines.len());
    let mut in_asm = false;
    // a label reached only by jumps (`jp`/`jr`, maybe conditional) keeps what
    // all the ways in agree on, once every jump to it has been seen (forward
    // jumps); any other use of its name (an address, a backward jump) forgets
    let mut jumps_to: HashMap<String, usize> = HashMap::new();
    let mut other_use: HashSet<String> = HashSet::new();
    {
        let mut asm_block = false;
        for l in &lines {
            let t = l.trim();
            if t == "; asm begin" {
                asm_block = true;
            } else if t == "; asm end" {
                asm_block = false;
            }
            let Some(c) = ins(l) else { continue };
            let (mn, ops) = c.split_once(' ').map(|(m, o)| (m, o.trim())).unwrap_or((c, ""));
            let target = if !asm_block && matches!(mn, "jp" | "jr") {
                Some(ops.rsplit(',').next().unwrap_or("").trim())
            } else {
                None
            };
            for w in ops.split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '.')) {
                if w.is_empty() {
                    continue;
                }
                if Some(w) == target {
                    *jumps_to.entry(w.to_string()).or_default() += 1;
                } else {
                    other_use.insert(w.to_string());
                }
            }
        }
    }
    // what the jumps seen so far bring to each label: (count, state)
    let mut arriving: HashMap<String, (usize, [Option<Known>; 3])> = HashMap::new();
    // can the previous instruction fall through to the next line?
    let mut falls = true;
    let meet = |a: &[Option<Known>; 3], b: &[Option<Known>; 3]| -> [Option<Known>; 3] {
        let mut r: [Option<Known>; 3] = [None, None, None];
        for k in 0..3 {
            if a[k] == b[k] {
                r[k] = a[k].clone();
            }
        }
        r
    };
    let reg = |r: &str| match r {
        "a" => Some(0),
        "hl" => Some(1),
        "de" => Some(2),
        _ => None,
    };
    // the pair an 8-bit register belongs to (None: not tracked)
    let pair8 = |r: &str| match r {
        "a" => Some(0),
        "h" | "l" => Some(1),
        "d" | "e" => Some(2),
        _ => None,
    };
    let is_regname = |r: &str| {
        matches!(
            r,
            "a" | "b" | "c" | "d" | "e" | "h" | "l" | "i" | "r" | "bc" | "de" | "hl" | "ix" | "iy" | "sp" | "af"
                | "ixh" | "ixl" | "iyh" | "iyl" | "mb"
        )
    };
    // (X) with X a register (+ offset): through a pointer
    let is_ptr = |x: &str| {
        let x = x.trim();
        ["hl", "de", "bc", "ix", "iy", "sp"].iter().any(|r| x == *r || x.starts_with(&format!("{r}+")) || x.starts_with(&format!("{r}-")))
    };
    for l in lines {
        let t = l.trim();
        if in_asm {
            if t == "; asm end" {
                in_asm = false;
            }
            out.push(l);
            continue;
        }
        if t == "; asm begin" {
            in_asm = true;
            st = [None, None, None];
            out.push(l);
            continue;
        }
        if is_comment(&l) || t.is_empty() {
            out.push(l);
            continue;
        }
        let Some(cur) = ins(&l) else {
            let name = t.strip_suffix(':').unwrap_or("");
            // only the compiler's own labels: others may be entered from
            // the runtime (`__main`, functions, interrupt handlers)
            let all_seen = is_label(&l)
                && name.starts_with("__L")
                && !other_use.contains(name)
                && arriving.get(name).map_or(0, |x| x.0) == jumps_to.get(name).copied().unwrap_or(0);
            st = match (all_seen, arriving.remove(name)) {
                (true, Some((_, js))) if falls => meet(&st, &js),
                (true, Some((_, js))) => js,
                (true, None) if falls => st,
                _ => [None, None, None],
            };
            falls = true;
            out.push(l);
            continue;
        };
        let (mn, ops) = cur.split_once(' ').map(|(m, o)| (m, o.trim())).unwrap_or((cur, ""));
        // a jump: what it brings to its label
        if matches!(mn, "jp" | "jr") {
            let target = ops.rsplit(',').next().unwrap_or("").trim().to_string();
            let e = arriving.entry(target).or_insert_with(|| (0, st.clone()));
            if e.0 > 0 {
                e.1 = meet(&e.1, &st);
            }
            e.0 += 1;
        }
        falls = !(matches!(mn, "jp" | "jr") && !ops.contains(',') || mn == "ret" && ops.is_empty());
        let (o1, o2) = ops.split_once(',').map(|(a, b)| (a.trim(), b.trim())).unwrap_or((ops, ""));
        let forget_mem = |st: &mut [Option<Known>; 3]| {
            for k in st.iter_mut() {
                if matches!(k, Some(Known::Mem(_))) {
                    *k = None;
                }
            }
        };
        let mut drop = false;
        match mn {
            "ld" => {
                if let Some(d) = reg(o1) {
                    let v = if let Some(x) = o2.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
                        if is_ptr(x) { None } else { Some(Known::Mem(x.to_string())) }
                    } else if is_regname(o2) || o2.is_empty() {
                        None
                    } else {
                        Some(Known::Imm(o2.to_string()))
                    };
                    if v.is_some() && st[d] == v {
                        drop = true;
                    } else {
                        st[d] = v;
                    }
                } else if let Some(x) = o1.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
                    if is_ptr(x) {
                        forget_mem(&mut st);
                    } else if let Some(s) = reg(o2) {
                        let m = Some(Known::Mem(x.to_string()));
                        if st[s] == m {
                            drop = true;
                        } else {
                            forget_mem(&mut st);
                            st[s] = m;
                        }
                    } else {
                        forget_mem(&mut st);
                    }
                } else if let Some(p) = pair8(o1) {
                    st[p] = None;
                } else if !matches!(o1, "b" | "c" | "bc") {
                    st = [None, None, None];
                }
            }
            "ex" if ops == "de,hl" => st.swap(1, 2),
            "push" | "nop" | "scf" | "ccf" | "djnz" | "cp" | "bit" => {}
            "or" | "and" if ops == "a" => {}
            "pop" => match ops {
                "hl" => st[1] = None,
                "de" => st[2] = None,
                "af" => st[0] = None,
                "bc" => {}
                _ => st = [None, None, None],
            },
            "jp" | "jr" | "ret" if ops.contains(',') || (mn == "ret" && !ops.is_empty()) => {}
            // unconditional: nothing follows but a label, which sets the state
            "jp" | "jr" if ops != "(hl)" && ops != "(ix)" && ops != "(iy)" => {}
            "add" | "adc" | "sub" | "sbc" | "and" | "or" | "xor" | "inc" | "dec" | "neg" | "cpl" | "rla" | "rra"
            | "rlca" | "rrca" | "mlt" | "srl" | "sra" | "sla" | "rl" | "rr" | "rlc" | "rrc" => {
                // the register written: the first operand of the two-operand
                // forms, the operand of inc/dec/shifts, A for the rest
                let w = match mn {
                    "neg" | "cpl" | "rla" | "rra" | "rlca" | "rrca" => "a",
                    "add" | "adc" | "sbc" if !o2.is_empty() => o1,
                    "sub" | "and" | "or" | "xor" => "a",
                    _ => o1,
                };
                if let Some(r) = reg(w).or_else(|| pair8(w)) {
                    st[r] = None;
                } else if w.starts_with('(') {
                    forget_mem(&mut st);
                } else if !matches!(w, "b" | "c" | "bc") {
                    st = [None, None, None];
                }
            }
            _ => st = [None, None, None],
        }
        if drop {
            *changed = true;
        } else {
            out.push(l);
        }
    }
    out
}

fn ins(l: &str) -> Option<&str> {
    // an instruction line: indented, not a comment
    let t = l.trim();
    if l.starts_with(' ') && !t.is_empty() && !t.starts_with(';') {
        Some(t)
    } else {
        None
    }
}

fn is_label(l: &str) -> bool {
    !l.starts_with(' ') && l.trim_end().ends_with(':')
}

fn is_comment(l: &str) -> bool {
    l.trim().starts_with(';')
}

fn pass(lines: Vec<String>, changed: &mut bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut in_asm = false;
    let mut dead = false;
    let mut i = 0;
    'outer: while i < lines.len() {
        let l = &lines[i];
        let t = l.trim();
        if t == "; asm begin" {
            in_asm = true;
            dead = false;
        }
        if in_asm {
            if t == "; asm end" {
                in_asm = false;
            }
            out.push(l.clone());
            i += 1;
            continue;
        }
        if is_label(l) {
            dead = false;
        }
        if dead {
            if ins(l).is_some() {
                *changed = true;
                i += 1;
                continue;
            }
        }
        let Some(cur) = ins(l) else {
            out.push(l.clone());
            i += 1;
            continue;
        };
        // next instruction (skipping comments only)
        let mut j = i + 1;
        while j < lines.len() && is_comment(&lines[j]) && lines[j].trim() != "; asm begin" {
            j += 1;
        }
        let next = lines.get(j).map(|s| s.as_str()).unwrap_or("");
        let next_ins = ins(next);

        // jp L ; L:   -> drop the jump
        if let Some(target) = cur.strip_prefix("jp ") {
            // the target among the labels that follow
            let mut k = j;
            let mut hit = false;
            while k < lines.len() && (is_label(&lines[k]) || is_comment(&lines[k])) {
                hit |= lines[k].trim_end() == format!("{target}:");
                k += 1;
            }
            if !target.contains(',') && hit {
                *changed = true;
                i += 1;
                continue;
            }
        }
        // jp cc,L1 ; jp L2 ; L1:  ->  jp !cc,L2 ; L1:
        if let (Some((cc, l1)), Some(n)) = (cur.strip_prefix("jp ").and_then(|r| r.split_once(',')), next_ins) {
            if let (Some(inv), Some(l2)) = (invert(cc), n.strip_prefix("jp ")) {
                let mut k = j + 1;
                let mut hit = false;
                while k < lines.len() && (is_label(&lines[k]) || is_comment(&lines[k])) {
                    hit |= lines[k].trim_end() == format!("{l1}:");
                    k += 1;
                }
                if hit && !l2.contains(',') && !l2.starts_with('(') {
                    out.push(format!("    jp {inv},{l2}"));
                    *changed = true;
                    i = j + 1;
                    continue;
                }
            }
        }
        // ld (X),a ; ld a,(X)  /  ld (X),hl ; ld hl,(X)  -> drop the reload
        if let (Some(dst), Some(n)) = (cur.strip_prefix("ld ("), next_ins) {
            for (suffix, reload) in [("),a", "ld a,("), ("),hl", "ld hl,(")] {
                if let Some(x) = dst.strip_suffix(suffix) {
                    if n == format!("{reload}{x})") {
                        out.push(l.clone());
                        out.extend(lines[i + 1..j].iter().cloned());
                        *changed = true;
                        i = j + 1;
                        continue 'outer;
                    }
                }
            }
        }
        // ld a,(X) ; ld r,a ; ld a,(X)  -> drop the second load
        if let (Some(src), Some(n)) = (cur.strip_prefix("ld a,("), next_ins) {
            if matches!(n, "ld b,a" | "ld c,a" | "ld d,a" | "ld e,a" | "ld l,a" | "ld h,a") {
                if let Some(n2) = lines.get(j + 1).and_then(|s| ins(s)) {
                    if n2 == format!("ld a,({src}") {
                        out.push(l.clone());
                        out.push(lines[j].clone());
                        *changed = true;
                        i = j + 2;
                        continue;
                    }
                }
            }
        }
        // ex de,hl ; ex de,hl  -> nothing
        if cur == "ex de,hl" && next_ins == Some("ex de,hl") {
            *changed = true;
            i = j + 1;
            continue;
        }
        // cheaper equivalents (flags after these are never consumed)
        let repl = match cur {
            "add a,1" => Some("inc a"),
            "sub 1" => Some("dec a"),
            "add a,255" => Some("dec a"),
            "ld hl,0\n" => None,
            _ => None,
        };
        if let Some(r) = repl {
            out.push(format!("    {r}"));
            *changed = true;
            i += 1;
            continue;
        }
        if cur.starts_with("jp ") && !cur.contains(',') || cur == "ret" {
            dead = true;
        }
        out.push(l.clone());
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::optimize;

    #[test]
    fn register_cache() {
        // a reload after other work, a constant loaded again, a store of what is there
        let src = "    ld hl,(g_x)\n    ld de,5\n    ld (g_y),de\n    ld de,5\n    ld (g_x),hl\n    push hl\n    ld a,3\n    pop bc\n    ld a,3\n    ld hl,(g_x)\n    ret\n";
        // DE then holds (g_y), not 5; after `ld (g_x),hl` HL holds (g_x)
        assert_eq!(optimize(src), "    ld hl,(g_x)\n    ld de,5\n    ld (g_y),de\n    ld de,5\n    ld (g_x),hl\n    push hl\n    ld a,3\n    pop bc\n    ret\n");
        // labels, calls and stores through pointers forget
        let src = "    ld a,(g_n)\n__L1:\n    ld a,(g_n)\n    call f\n    ld a,(g_n)\n    ld (hl),a\n    ld a,(g_n)\n    ld hl,1\n    jp z,__L1\n    ld hl,1\n    ret\n";
        assert_eq!(optimize(src), "    ld a,(g_n)\n__L1:\n    ld a,(g_n)\n    call f\n    ld a,(g_n)\n    ld (hl),a\n    ld a,(g_n)\n    ld hl,1\n    jp z,__L1\n    ret\n");
        // ex de,hl swaps; an ALU op forgets its register; inline asm is left alone
        let src = "    ld hl,(g_a)\n    ex de,hl\n    ld de,(g_a)\n    add hl,de\n    ld de,(g_a)\n    ; asm begin\n    ld de,(g_a)\n    ; asm end\n    ld de,(g_a)\n    ret\n";
        assert_eq!(optimize(src), "    ld hl,(g_a)\n    ex de,hl\n    add hl,de\n    ; asm begin\n    ld de,(g_a)\n    ; asm end\n    ld de,(g_a)\n    ret\n");
    }

    #[test]
    fn register_cache_labels() {
        // if/else: both ways agree that HL holds (g_x), A differs
        let src = "    ld hl,(g_x)\n    ld a,1\n    jp z,__L1\n    ld a,2\n__L1:\n    ld hl,(g_x)\n    ld a,2\n    ret\n";
        assert_eq!(optimize(src), "    ld hl,(g_x)\n    ld a,1\n    jp z,__L1\n    ld a,2\n__L1:\n    ld a,2\n    ret\n");
        // a backward jump (a loop): the label forgets
        let src = "    ld hl,(g_x)\n__L1:\n    ld hl,(g_x)\n    ld (g_x),hl\n    jp nz,__L1\n    ret\n";
        assert_eq!(optimize(src), "    ld hl,(g_x)\n__L1:\n    ld hl,(g_x)\n    jp nz,__L1\n    ret\n");
        // a label whose address is taken, and one that is not the compiler's
        let src = "    ld hl,(g_x)\n    jp z,__L1\n    ld de,__L1\n__L1:\n    ld hl,(g_x)\n    jp z,f_a\nf_a:\n    ld hl,(g_x)\n    ret\n";
        assert_eq!(optimize(src), src);
        // after an unconditional jump only the jumps count
        let src = "    ld a,(g_n)\n    jp z,__L2\n    ld a,5\n    jp __L3\n__L2:\n    ld a,(g_n)\n__L3:\n    ld a,(g_n)\n    ret\n";
        // (then `jp __L3` to the next line goes, and the labels with it)
        assert_eq!(optimize(src), "    ld a,(g_n)\n    jp z,__L2\n    ld a,5\n__L2:\n    ld a,(g_n)\n    ret\n");
    }

    #[test]
    fn rules() {
        let src = "    ld (g_x),a\n    ; c\n    ld a,(g_x)\n    jp __L1\n    xor a\n__L1:\n    add a,1\n    ret\n    ret\n";
        assert_eq!(optimize(src), "    ld (g_x),a\n    ; c\n    inc a\n    ret\n");
    }

    #[test]
    fn jumps() {
        let src = "    jp nz,__L1
    jp __L2
__L1:
    inc a
__L2:
    jp __L3
__L4:
    jp z,__L2
__L3:
    ret
";
        assert_eq!(optimize(src), "    jp z,__L3\n    inc a\n__L3:\n    ret\n");
    }

    #[test]
    fn asm_untouched() {
        let src = "    ret\n    ; asm begin\n    ld a,(1)\n    ld (1),a\n    ld a,(1)\n    ; asm end\n";
        assert_eq!(optimize(src), src);
    }

    /// `add hl,rr` loses its prefix only where nothing can read its carry.
    #[test]
    fn native_adds() {
        let is_native = |src: &str| optimize(src).contains("db $19");
        assert!(is_native("    add hl,de\n    ld a,(hl)\n    or a\n    ret\n"));
        assert!(is_native("    add hl,de\n    ld (g_x),hl\n    ret\n"));
        assert!(is_native("    add hl,de\n    call f_x\n"));
        for reader in ["jr c,__L1", "adc hl,bc", "sbc hl,bc", "rla", "rr h", "push af", "ret c", "call c,f_x", "ccf"] {
            assert!(!is_native(&format!("    add hl,de\n    inc de\n    {reader}\n    or a\n__L1:\n    ret\n")), "{reader}");
        }
        // a label, inline asm: not known
        assert!(!is_native("    add hl,de\nf_y:\n    or a\n    ret\n"));
        assert!(!is_native("    add hl,de\n    ; asm begin\n    or a\n    ; asm end\n    ret\n"));
        assert!(!is_native("    ; asm begin\n    add hl,de\n    or a\n    ; asm end\n"));
    }
}
