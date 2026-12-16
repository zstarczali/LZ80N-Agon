//! AC, the Agon Commander (tools/ac/ac.lz80n), on the built-in Agon: what it
//! shows and what it does to the files.

use crate::agon_emu::{Agon, Mos};
use std::path::PathBuf;

type Key = (u8, u8, u8);
const ENTER: Key = (13, 0, 143);
const ESC: Key = (27, 0, 125);
const TAB: Key = (9, 0, 142);
const DOWN: Key = (0, 0, 152);
const UP: Key = (0, 0, 150);
const HOME: Key = (0, 0, 133);
const END: Key = (0, 0, 135);
const INS: Key = (0, 0, 128);
const BS: Key = (8, 0, 132);
const fn f(n: u8) -> Key {
    (0, 0, 158 + n)
}
const fn c(ch: u8) -> Key {
    (ch, 0, 0)
}

fn bin() -> &'static [u8] {
    static BIN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/ac/ac.lz80n");
        let dir = p.parent().unwrap();
        let asm = crate::compile_for(&std::fs::read_to_string(&p).unwrap(), Some(&p), true, dir).unwrap();
        crate::asm::assemble(&asm, dir).unwrap().bin.unwrap()
    })
}

struct Ac(Agon);

impl Ac {
    fn new(files: &[(&str, &[u8])]) -> Ac {
        let mut m = Agon::new(bin(), Mos::with_files(files));
        m.run_frames(60).unwrap();
        Ac(m)
    }
    fn keys(&mut self, ks: &[Key]) -> &mut Self {
        for &(a, mods, vk) in ks {
            self.0.key(a, mods, vk);
            self.0.run_frames(25).unwrap();
        }
        self
    }
    fn typed(&mut self, s: &str) -> &mut Self {
        for b in s.bytes() {
            self.0.key(b, 0, 0);
            self.0.run_frames(6).unwrap();
        }
        self
    }
    fn text(&self) -> String {
        self.0.vdp.text().chars().map(|c| if c as u32 > 126 { '#' } else { c }).collect()
    }
    fn has(&self, s: &str) {
        assert!(self.text().contains(s), "no {s:?} in\n{}", self.text());
    }
    /// The names in a panel, from the top.
    fn list(&self, p: usize) -> Vec<String> {
        let names = (2..25).map(|r| self.0.vdp.row(r).chars().skip(p * 40 + 1).take(18).collect::<String>().trim().to_string());
        names.filter(|s| !s.is_empty()).collect()
    }
    /// The row under the active (left) panel: the name at its cursor.
    fn current(&self) -> String {
        self.0.vdp.row(26).chars().skip(1).take(38).collect::<String>().trim().to_string()
    }
    fn file(&self, n: &str) -> Option<&Vec<u8>> {
        self.0.mos.files.get(n)
    }
}

#[test]
fn ac_panels_and_order() {
    let mut a = Ac::new(&[
        ("b.txt", b"12345"),
        ("A.bin", b"1"),
        ("c.asm", &[0; 70]),
        ("zdir/in.txt", b"x"),
        ("zdir/deep/er.txt", b"y"),
    ]);
    assert_eq!((a.0.vdp.mode, a.0.vdp.cols), (4, 80));
    assert_eq!(a.list(0), ["zdir", "A.bin", "b.txt", "c.asm"]);
    assert_eq!(a.list(1), a.list(0));
    // into a folder and back: the cursor stays on it
    a.keys(&[ENTER]);
    assert_eq!(a.list(0), ["..", "deep", "in.txt"]);
    a.has(" /zdir ");
    a.keys(&[ENTER]);
    assert_eq!(a.current(), "zdir");
    // by size, then back to names
    a.keys(&[f(2), f(2)]);
    assert_eq!(a.list(0), ["zdir", "c.asm", "b.txt", "A.bin"]);
    a.keys(&[f(2), f(2)]);
    // marks
    a.keys(&[c(b'+')]);
    a.has("76 bytes, 3 marked");
    a.keys(&[c(b'-'), HOME, DOWN, INS, INS]);
    a.has("6 bytes, 2 marked");
    // a cancelled copy keeps them
    a.keys(&[f(5), ESC]);
    a.has("6 bytes, 2 marked");
    // the end: MOS's mode, its folder is the panel's
    a.keys(&[c(b'-'), HOME, ENTER, f(10)]);
    a.0.key(b'y', 0, 0);
    a.0.run(a.0.cycles + 100_000_000).unwrap();
    assert_eq!((a.0.vdp.mode, a.0.mos.cwd.as_str()), (0, "zdir"));
    assert_eq!(a.0.mos.open_handles(), 0);
}

#[test]
fn ac_many_entries_scroll() {
    let names: Vec<String> = (0..520).map(|i| format!("f{:03}", (i * 7) % 520)).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    let mut a = Ac::new(&files);
    a.0.run_frames(400).unwrap();
    a.has("Only the first 500");
    a.keys(&[END]);
    assert_eq!(a.list(0)[22], "f499");
    a.keys(&[UP; 24]);
    assert_eq!((a.list(0)[0].as_str(), a.list(0)[22].as_str()), ("f475", "f497"));
    a.keys(&[HOME]).keys(&[DOWN; 23]);
    assert_eq!((a.list(0)[0].as_str(), a.list(0)[22].as_str()), ("f001", "f023"));
}

#[test]
fn ac_copy_move_delete() {
    let big: Vec<u8> = (0..40_000u32).map(|i| (i * 7 >> 3) as u8).collect();
    let mut a = Ac::new(&[
        ("src/a.txt", b"one"),
        ("src/big.dat", &big),
        ("src/sub/x.txt", b"x"),
        ("src/sub/low/y.txt", b"y"),
        ("dst/a.txt", b"old"),
    ]);
    // left /src, right /dst
    a.keys(&[DOWN, ENTER, TAB, ENTER, TAB]);
    a.has(" /src ");
    a.has(" /dst ");
    // all (the folder too) to the other panel; a.txt: skipped
    a.keys(&[DOWN, INS, INS, INS, f(5), ENTER]);
    a.has("This file exists");
    a.keys(&[c(b'n')]);
    a.0.run_frames(60).unwrap();
    assert_eq!(a.file("dst/a.txt").unwrap(), b"old");
    assert_eq!(a.file("dst/big.dat").unwrap(), &big);
    assert_eq!(a.file("dst/sub/low/y.txt").unwrap(), b"y");
    assert_eq!(a.list(1), ["..", "sub", "a.txt", "big.dat"]);
    // written over
    a.keys(&[HOME, DOWN, DOWN, f(5), ENTER, c(b'y')]);
    assert_eq!(a.file("dst/a.txt").unwrap(), b"one");
    // renamed in its folder, moved, a file not onto itself, a folder not into itself
    a.keys(&[f(6)]).typed("b.txt").keys(&[ENTER]);
    assert!(a.file("src/a.txt").is_none());
    assert_eq!(a.file("src/b.txt").unwrap(), b"one");
    a.keys(&[f(5)]).typed("b.txt").keys(&[ENTER]);
    a.has("cannot be copied to itself");
    a.keys(&[ENTER]);
    assert_eq!(a.file("src/b.txt").unwrap(), b"one");
    for k in [f(5), f(6)] {
        a.keys(&[HOME, DOWN, k]).typed("sub/low").keys(&[ENTER]);
        a.has("cannot go into itself");
        a.keys(&[ENTER]);
    }
    assert_eq!(a.file("src/sub/low/y.txt").unwrap(), b"y");
    // F7, and the folder moved into the new one
    a.keys(&[f(7)]).typed("new").keys(&[ENTER]);
    assert_eq!(a.current(), "new");
    a.keys(&[HOME, DOWN, DOWN, f(6)]).typed("new").keys(&[ENTER]);
    assert_eq!(a.file("src/new/sub/low/y.txt").unwrap(), b"y");
    // F8: no, then yes
    a.keys(&[HOME, DOWN, f(8), c(b'n')]);
    assert!(a.file("src/new/sub/low/y.txt").is_some());
    a.keys(&[f(8), c(b'y')]);
    a.0.run_frames(60).unwrap();
    assert_eq!(a.list(0), ["..", "b.txt", "big.dat"]);
    assert!(!a.0.mos.files.keys().any(|k| k.starts_with("src/new")));
    // the folder only changes its case
    a.keys(&[BS, f(6)]).typed("SRC").keys(&[ENTER]);
    assert!(a.file("SRC/b.txt").is_some(), "{:?}\n{}", a.0.mos.files.keys(), a.text());
    assert_eq!(a.0.mos.open_handles(), 0);
}

#[test]
fn ac_view_and_edit() {
    let long = (1..=100).map(|i| format!("row {i}")).collect::<Vec<_>>().join("\n");
    let wide = "w".repeat(200);
    let mut a = Ac::new(&[("a.txt", b"hello\r\nworld"), ("b.txt", long.as_bytes()), ("c.txt", wide.as_bytes()), ("d.dat", &[0, 1, 0xAB])]);
    a.keys(&[DOWN, f(3)]);
    a.has("row 28");
    a.keys(&[END]);
    a.has("row 100");
    a.has("row 73");
    a.keys(&[UP]);
    assert!(a.text().contains("row 72") && !a.text().contains("row 100"));
    a.keys(&[f(4)]);
    a.has("000000  72 6F 77 20 31 0A");
    a.keys(&[ESC, DOWN, DOWN, f(3)]);
    a.has("000000  00 01 AB");
    // a line that is too long: not edited
    a.keys(&[ESC, UP, f(4)]);
    a.has("does not fit in the editor");
    a.keys(&[ENTER]);
    // edited: CR LF is kept
    a.keys(&[HOME, f(4)]).typed("Oh ").keys(&[f(2), ESC]);
    assert_eq!(a.file("a.txt").unwrap(), b"Oh hello\r\nworld");
    // not saved, then saved at the question
    a.keys(&[f(4)]).typed("No ").keys(&[ESC, c(b'n')]);
    assert_eq!(a.file("a.txt").unwrap(), b"Oh hello\r\nworld");
    a.keys(&[f(4)]).typed("Yes ").keys(&[ESC, c(b'y')]);
    assert_eq!(a.file("a.txt").unwrap(), b"Yes Oh hello\r\nworld");
    // a new file
    a.keys(&[(0, 2, 162)]).typed("new.txt").keys(&[ENTER]).typed("fresh").keys(&[f(2), ESC]);
    assert_eq!(a.file("new.txt").unwrap(), b"fresh");
    assert!(a.list(0).contains(&"new.txt".to_string()));
    assert_eq!(a.0.mos.open_handles(), 0);
}

#[test]
fn ac_commands_and_programs() {
    let asm = crate::compile_for("print(\"HELLO THERE\")\n", None, true, &PathBuf::from(".")).unwrap();
    let hello = crate::asm::assemble(&asm, &PathBuf::from(".")).unwrap().bin.unwrap();
    let mut a = Ac::new(&[("bin/ac.bin", bin()), ("prog/hello.bin", &hello), ("prog/z.bin", b"not a program")]);
    a.typed("cd prog").keys(&[ENTER]);
    assert_eq!(a.list(0), ["..", "hello.bin", "z.bin"]);
    a.typed("echo hi").keys(&[ENTER]);
    a.has("Press a key");
    assert_eq!(a.0.mos.commands, ["echo hi"]);
    a.keys(&[ENTER]);
    a.typed("load x").keys(&[ENTER]);
    a.has("AC cannot do this");
    a.keys(&[ENTER, END, ENTER]);
    a.has("not a program for MOS");
    a.keys(&[ENTER, HOME, DOWN, ENTER]);
    a.0.run_frames(120).unwrap();
    a.has("HELLO THERE");
    // its end: back in AC with the same folders
    a.keys(&[c(b' ')]);
    a.0.run_frames(120).unwrap();
    a.has("10Quit");
    assert_eq!(a.list(0), ["..", "hello.bin", "z.bin"]);
    assert_eq!(a.list(1), ["bin", "prog"]);
}

#[test]
fn ac_clipboard_and_rename() {
    let ctrl = |ch: u8| (ch - b'a' + 1, 1, 22 + ch - b'a');
    let mut a = Ac::new(&[("a/one", b"1"), ("a/two", b"2"), ("a/sub/z", b"z"), ("b/x", b"x")]);
    // copied: both places; cut: only the new one
    a.keys(&[ENTER, DOWN, DOWN, ctrl(b'c')]);
    a.has("1 copied");
    a.keys(&[BS, DOWN, ENTER, ctrl(b'v')]);
    a.0.run_frames(60).unwrap();
    assert_eq!((a.file("a/one").is_some(), a.file("b/one").unwrap()), (true, &b"1".to_vec()));
    a.keys(&[BS, HOME, ENTER, DOWN, INS, DOWN, INS, ctrl(b'x')]);
    a.has("2 cut");
    a.keys(&[BS, DOWN, ENTER, ctrl(b'v')]);
    a.0.run_frames(60).unwrap();
    assert_eq!(a.list(0), ["..", "sub", "one", "two", "x"]);
    let mut names: Vec<_> = a.0.mos.files.keys().cloned().collect();
    names.sort();
    assert_eq!(names, ["a/one", "b/one", "b/sub/z", "b/two", "b/x"]);
    // a second paste does nothing
    a.keys(&[ctrl(b'v')]);
    assert_eq!(a.list(0), ["..", "sub", "one", "two", "x"]);
    // rename: the old name is there to change; an existing one asks
    a.keys(&[END, (0, 2, 164)]).typed("2.txt").keys(&[ENTER]);
    assert_eq!(a.list(0)[4], "x2.txt");
    assert_eq!(a.current(), "x2.txt");
    a.keys(&[(0, 2, 164), BS, BS, BS, BS, BS, BS]).typed("one").keys(&[ENTER]);
    a.has("This file exists");
    a.keys(&[c(b'n')]);
    assert_eq!((a.file("b/one").unwrap(), a.file("b/x2.txt").unwrap()), (&b"1".to_vec(), &b"x".to_vec()));
}

#[test]
fn ac_find() {
    let mut deep = vec![b'.'; 9000];
    deep.extend(b"a NEEDLE here");
    deep[8190..8196].copy_from_slice(b"needle"); // (over the edge of a part)
    let mut a = Ac::new(&[
        ("one.txt", b"hay\nneedle\nhay"),
        ("d/two.txt", b"hay"),
        ("d/e/three.txt", &deep),
        ("d/e/four.dat", b"needle"),
        ("d/texts/z", b""),
    ]);
    let rows = |a: &Ac| -> Vec<String> {
        (2..27).map(|r| a.0.vdp.row(r).chars().skip(1).take(78).collect::<String>().trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let sorted = |a: &Ac| {
        let mut v = rows(a);
        v.sort();
        v
    };
    a.keys(&[f(9)]).typed("*.t?t").keys(&[ENTER, ENTER]);
    a.has("3 found");
    assert_eq!(sorted(&a), ["/d/e/three.txt", "/d/two.txt", "/one.txt"]);
    a.keys(&[ESC, f(9)]).typed("t").keys(&[ENTER, ENTER]);
    assert_eq!(sorted(&a), ["/d/e/four.dat", "/d/e/three.txt", "/d/texts", "/d/two.txt", "/one.txt"]);
    // with a text inside; F3 and N show where
    a.keys(&[ESC, f(9)]).typed("*.txt").keys(&[ENTER]).typed("Needle").keys(&[ENTER]);
    a.has("2 found");
    assert_eq!(sorted(&a), ["/d/e/three.txt", "/one.txt"]);
    let at = rows(&a).iter().position(|s| s == "/d/e/three.txt").unwrap();
    a.keys(&vec![DOWN; at]).keys(&[f(3), c(b'n')]);
    a.0.run_frames(60).unwrap();
    let shown = |a: &Ac, s: &str| (1..29).any(|r| {
        let i = r * 80;
        a.0.vdp.row(r).contains(s) && a.0.vdp.fg_at[i] == 4
    });
    assert!(shown(&a, "needle") || shown(&a, "need"), "{}", a.text());
    a.keys(&[c(b'n')]);
    a.0.run_frames(60).unwrap();
    assert!(shown(&a, "NEEDLE"), "{}", a.text());
    a.keys(&[c(b'n')]);
    a.has("Not found from here on");
    // Enter goes to the file
    a.keys(&[ESC, ESC, ENTER]);
    a.has(" /d/e ");
    assert_eq!(a.current(), "three.txt");
    assert_eq!(a.0.mos.open_handles(), 0);
}
