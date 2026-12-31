//! The self-hosted IDE (selfhost/ide.lz80n) for the Agon on the built-in
//! Agon (agon_emu), driven by ide.key scripts: what it shows (the VDP's text
//! screen) and the files it writes.

#![allow(dead_code)]

use crate::agon_emu::{Agon, Mos};
use std::path::PathBuf;

/// The IDE's screen: 80 x 30, the status line at the bottom.
const STATUS: usize = 29;
/// The text rows (1..=TROWS).
const TROWS: usize = 28;

fn ide_bin() -> &'static [u8] {
    static BIN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let src = include_str!("../../selfhost/ide.lz80n");
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
        let asm = crate::compile_for(src, Some(&dir.join("ide.lz80n")), true, &dir).unwrap();
        crate::asm::assemble(&asm, &dir).unwrap().bin.unwrap()
    })
}

/// The IDE with these files (the support files of the SD card too).
fn ide_cpu(files: &[(&str, &[u8])]) -> Agon {
    let mut mos = Mos::with_files(files);
    for (n, d) in crate::selfhost_support_files_agon() {
        mos.files.entry(n).or_insert(d);
    }
    Agon::new(ide_bin(), mos)
}

fn ide_row(cpu: &Agon, r: usize) -> String {
    cpu.vdp.row(r).trim_end().to_string()
}

/// The IDE's colour pairs (20..46) as the Agon shows them: (ink, paper),
/// from ag_fg / ag_bg in ide.lz80n.
fn ide_pairs() -> Vec<(u8, u8)> {
    let src = include_str!("../../selfhost/ide.lz80n");
    let table = |name: &str| -> Vec<u8> {
        let l = src.lines().find(|l| l.starts_with(&format!("byte {name}["))).unwrap();
        let body = &l[l.find('{').unwrap() + 1..l.find('}').unwrap()];
        body.split(',').map(|v| v.trim().parse().unwrap()).collect()
    };
    table("ag_fg").into_iter().zip(table("ag_bg")).collect()
}

/// The colour pair at (r, c) (the first pair with these colours): the
/// pair number.
fn ide_attr(cpu: &Agon, r: usize, c: usize) -> u8 {
    let i = r * cpu.vdp.cols + c;
    let (fg, bg) = (cpu.vdp.fg_at[i], cpu.vdp.bg_at[i]);
    match ide_pairs().iter().position(|&p| p == (fg, bg)) {
        Some(k) => 20 + k as u8,
        None => 0,
    }
}

fn ide_run(files: &[(&str, &[u8])], keys: &[u8]) -> Agon {
    let mut fs = files.to_vec();
    fs.push(("ide.key", keys));
    let mut cpu = ide_cpu(&fs);
    if let Err(e) = cpu.run(20_000_000_000) {
        panic!("the IDE: {e}\nstatus: {}", ide_row(&cpu, STATUS));
    }
    cpu
}

/// The IDE with these files (ide.key among them) to its end.
fn ide_run_files(files: &[(&str, &[u8])]) -> Agon {
    let mut cpu = ide_cpu(files);
    if let Err(e) = cpu.run(20_000_000_000) {
        panic!("the IDE: {e}\nstatus: {}", ide_row(&cpu, STATUS));
    }
    cpu
}

fn ide_file(cpu: &Agon, name: &str) -> String {
    match cpu.mos.files.get(name) {
        Some(d) => String::from_utf8_lossy(d).to_string(),
        None => panic!("no {name}; status: {}", ide_row(cpu, STATUS)),
    }
}

const XK: u8 = 0x80; // EXTEND + the key
const K_LEFT: u8 = 3;
const K_RIGHT: u8 = 4;
const K_UP: u8 = 1;
const K_DOWN: u8 = 2;
const K_BS: u8 = 8;
const K_DEL: u8 = 9;
const K_BRK: u8 = 10;


/// Selections from the keyboard: EXT M (mark) and the cursor keys, EXT A,
/// copy, cut and paste of characters and of lines.
#[test]
fn selfhost_ide_selection() {
    let ext = |c: u8| 0x80 | c;
    let (left, right, up, down) = (3u8, 4u8, 1u8, 2u8);
    let mut k = b"abc\rdef".to_vec();
    // "ab" to the end of "def"
    k.extend([ext(up), ext(b'm'), right, right, ext(b'c'), ext(down), ext(right), ext(b'v')]);
    // everything, pasted on a new last line
    k.extend([ext(b'a'), ext(b'c'), ext(down), ext(right), 13, ext(b'v')]);
    // abc / defab / abc / defab: cut "fab\n" (line 2 col 3 .. line 3 col 1),
    // paste it at the end of the last line
    k.extend([ext(up), down, ext(left), right, right, ext(b'm'), down, left, left, ext(b'x')]);
    k.extend([ext(down), ext(right), ext(b'v')]);
    // copy a whole line (no selection) and paste it above the first one
    k.extend([ext(up), ext(b'c'), ext(b'v')]);
    k.extend([ext(b's')]);
    k.extend(b"t.txt\r");
    let cpu = ide_run_files(&[("ide.key", &k)]);
    let fs = &cpu.mos;
    let got = String::from_utf8_lossy(&fs.files["t.txt"]).to_string();
    assert_eq!(got, "abc\nabc\ndeabc\ndefabfab\n\n", "status: {}", ide_row(&cpu, STATUS));
}


/// The splash screen at the start (the logo, the version from
/// version.txt), closed by a key.
/// The VDP reports the mouse in its current coordinates: the IDE wants pixels.
#[test]
fn selfhost_ide_mouse_in_pixels() {
    assert_eq!(ide_run(&[], &[b'a']).vdp.logical, 0);
}

#[test]
fn selfhost_ide_splash() {
    let mut cpu = ide_cpu(&[("lib/version.txt", b"9.8.7\n")]);
    cpu.run_frames(30).unwrap();
    let screen = cpu.vdp.text();
    assert!(screen.contains("IDE 2.1.1 - LZ80N 9.8.7"), "{screen}");
    // a box over the editor: the menu bar and the status line around it
    assert!(ide_row(&cpu, 0).contains("LZ80N IDE"), "{}", ide_row(&cpu, 0));

    // a key: the editor
    cpu.key(b'h', 0, 0);
    cpu.run_frames(10).unwrap();
    assert!(!cpu.vdp.text().contains("LZ80N 9.8.7"), "the splash screen is still there");
    assert!(ide_row(&cpu, 0).contains("LZ80N IDE"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 1), "   1", "the key closing the splash is not typed");

    // the menu (EDIT), down twice, up: only the highlight moves
    let cpu = ide_run_files(&[("ide.key", &[7, 2, 2, 1])]);
    assert!(ide_row(&cpu, 2).contains("Open"), "{}", ide_row(&cpu, 2));
    let hi: Vec<u8> = (1..6).map(|r| ide_attr(&cpu, r, 2)).collect();
    assert_eq!(hi, [33, 29, 33, 33, 33], "item 2 highlighted");
}

/// Menus, Help -> Keys and messages name the keys of a PC keyboard, not the Next's.
#[test]
fn selfhost_ide_names_its_keys() {
    let src = include_str!("../../selfhost/ide.lz80n").to_string() + include_str!("../../selfhost/project.lz80n");
    for l in src.lines().filter(|l| !l.trim_start().starts_with("--")) {
        for s in l.split('"').skip(1).step_by(2) {
            assert!(!["EXT", "BREAK", "CAPS+", "SYM+"].iter().any(|w| s.contains(w) && s != "EXT"), "{l}");
        }
    }
    // the Edit menu: Unindent is the longest item and must fit its box
    let cpu = ide_run_files(&[("ide.key", &[7, 4])]);
    let text = cpu.vdp.text();
    assert!(text.contains("Unindent      Ctrl+Shift+T"), "{text}");
    assert!(text.contains("Finish name   Tab"), "{text}");
    let (row, line) = text.lines().enumerate().find(|(_, l)| l.contains("Unindent")).unwrap();
    let end = line.chars().position(|c| c == 'U').unwrap() + 25;
    assert_eq!(ide_attr(&cpu, row, end), ide_attr(&cpu, row, end - 20), "{text}");
}

/// Edit -> Format code (EXT I): the blocks indented, the line ends trimmed,
/// `asm` lines left as they are.
#[test]
fn selfhost_ide_format() {
    let text = [
        "function f(word x) -> word   ",
        "if x > 2 then",
        "  return x -- a comment (with a bracket",
        "      elseif x == 1 then",
        "return 1",
        "        else",
        "while x < 9 do x += 1 end",
        "end",
        "   return 0",
        " end",
        "",
        "byte t[3] = {",
        "1, 2,",
        "3 }",
        "   asm",
        "label:  ld a, 1",
        "        ret ; end",
        "      end",
        "print(\"do (\", 'x')",
    ]
    .join("\n")
        + "\n";
    let want = [
        "function f(word x) -> word",
        "    if x > 2 then",
        "        return x -- a comment (with a bracket",
        "    elseif x == 1 then",
        "        return 1",
        "    else",
        "        while x < 9 do x += 1 end",
        "    end",
        "    return 0",
        "end",
        "",
        "byte t[3] = {",
        "    1, 2,",
        "    3 }",
        "asm",
        "label:  ld a, 1",
        "        ret ; end",
        "end",
        "print(\"do (\", 'x')",
    ]
    .join("\n")
        + "\n";
    let keys = [0x80 | b'i', 0x80 | b's'];
    let cpu = ide_run_files(&[("p.lz80n", text.as_bytes()), ("ide.ses", b"p.lz80n\n0\n0\n0\n0\n"), ("ide.key", &keys)]);
    let got = String::from_utf8(cpu.mos.files["p.lz80n"].clone()).unwrap();
    assert_eq!(got, want, "status: {}", ide_row(&cpu, STATUS));
}

/// Scrolling: the screen rows move and only the new rows are drawn; the
/// screen must be the same as drawn from scratch.
#[test]
fn selfhost_ide_scroll() {
    let text: String = (1..=200).map(|i| format!("word v{i} = {i} -- line {i}\n")).collect();
    let mut keys = vec![2u8; 45];             // down: the text scrolls up
    keys.extend([1u8; 20]);                   // up, 5 of them scroll
    keys.extend([6u8, 6, 5]);                 // page down twice, page up
    let cpu = ide_run_files(&[("p.lz80n", text.as_bytes()), ("ide.ses", b"p.lz80n\n0\n0\n0\n0\n"), ("ide.key", &keys)]);
    eprintln!("{} keys: {:.2} s at 18.432 MHz", keys.len(), cpu.cycles as f64 / 18.432e6);
    // the cursor: 45 down, 20 up: 25; page down twice, up: one page further
    let status = ide_row(&cpu, STATUS);
    assert!(status.contains(&format!("Ln {:>5}", 26 + TROWS)), "{status}");
    let top = (1..=TROWS).map(|r| ide_row(&cpu, r)).collect::<Vec<_>>();
    let first: usize = top[0].split_whitespace().next().unwrap().parse().unwrap();
    for (i, row) in top.iter().enumerate() {
        let n = first + i;
        assert_eq!(row, &format!("{n:>4} word v{n} = {n} -- line {n}"), "row {}", i + 1);
    }
    // the scroll bar's thumb: rows of the same colour, one block
    let thumb: Vec<u8> = (1..=TROWS).map(|r| ide_attr(&cpu, r, 79)).collect();
    let blocks = thumb.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(blocks <= 2 && thumb.contains(&38), "{thumb:?}");
}

/// EXT 5: 28 or 58 lines of text; the choice is kept in ide.cfg and the
/// cursor stays on the screen.
#[test]
fn selfhost_ide_rows() {
    let text: String = (1..=100).map(|i| format!("word v{i}\n")).collect();
    let ses = ("ide.ses", &b"p.lz80n\n0\n0\n0\n0\n"[..]);
    let file = ("p.lz80n", text.as_bytes());
    let cpu = ide_run_files(&[file, ses, ("ide.key", &[XK | b'5'])]);
    assert_eq!((cpu.vdp.mode, cpu.vdp.rows), (0, 60));
    assert_eq!(ide_file(&cpu, "ide.cfg"), "60\n");
    assert_eq!(ide_row(&cpu, 58), "  58 word v58");
    assert!(ide_row(&cpu, 59).contains("Ln     1"), "{}", ide_row(&cpu, 59));

    // started with 60 rows; 50 down, back to 30 rows: line 51 is the last
    let mut keys = vec![K_DOWN; 50];
    keys.push(XK | b'5');
    let cpu = ide_run_files(&[file, ses, ("ide.cfg", b"60\n"), ("ide.key", &keys)]);
    assert_eq!((cpu.vdp.mode, cpu.vdp.rows), (4, 30));
    assert_eq!(ide_file(&cpu, "ide.cfg"), "30\n");
    assert_eq!(ide_row(&cpu, TROWS), "  51 word v51");
    assert!(ide_row(&cpu, STATUS).contains("Ln    51"), "{}", ide_row(&cpu, STATUS));
}

/// The scroll bar of a text a little longer than the screen: a thumb
/// shorter than the bar.
#[test]
fn selfhost_ide_thumb_short_text() {
    for n in [29, 31, 33] {
        let text = "x\n".repeat(n);
        let cpu = ide_run_files(&[("p.lz80n", text.as_bytes()), ("ide.ses", b"p.lz80n\n0\n0\n0\n0\n"), ("ide.key", &[XK | K_DOWN])]);
        let thumb: Vec<u8> = (1..=TROWS).map(|r| ide_attr(&cpu, r, 79)).collect();
        let first = thumb.iter().position(|&a| a == 38).unwrap();
        assert!(first > 0 && thumb[first..].iter().all(|&a| a == 38), "{n} lines: {thumb:?}");
    }
}

/// File -> Open: the file browser (folders first, then the program files,
/// sorted; the other files left out); into a folder and open a file there.
#[test]
fn selfhost_ide_browser() {
    let files: [(&str, &[u8]); 5] = [
        ("zz.txt", b"notes\n"),
        ("a.lz80n", b"print(1)\n"),
        ("x.bin", b"BIN"),
        ("sub/b.lz80n", b"print(\"b\")\n"),
        ("sub/deep/c.lz80n", b"print(3)\n"),
    ];
    let run = |keys: &[u8]| {
        let mut fs: Vec<(&str, &[u8])> = files.to_vec();
        fs.push(("ide.key", keys));
        // (only these files: no lib/ folder)
        let mut cpu = Agon::new(ide_bin(), Mos::with_files(&fs));
        cpu.run(20_000_000_000).unwrap();
        cpu
    };
    let cpu = run(&[0x80 | b'o']);
    // the box: columns 14..65
    let box_rows: Vec<String> = (2..8)
        .map(|r| cpu.vdp.row(r).chars().skip(14).take(52).collect::<String>().trim().to_string())
        .collect();
    assert_eq!(box_rows[0], "Open: ./");
    assert_eq!(box_rows[1], "<type a name>");
    assert_eq!(box_rows[2], "sub/");
    assert!(box_rows[3].starts_with("a.lz80n") && box_rows[3].ends_with(" 9"), "{:?}", box_rows[3]);
    assert!(box_rows[4].starts_with("zz.txt"), "{:?}", box_rows[4]);
    assert_eq!(box_rows[5], "", "x.bin is left out");
    assert_eq!(ide_attr(&cpu, 4, 20), 29, "sub/ selected");
    // into sub/, down to b.lz80n (past ../ and deep/), open it
    let cpu = run(&[0x80 | b'o', 13, 2, 2, 13]);
    assert!(ide_row(&cpu, 0).contains("sub/b.lz80n"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 1), "   1 print(\"b\")");
    // a letter jumps: z
    let cpu = run(&[0x80 | b'o', b'z', 13]);
    assert!(ide_row(&cpu, 0).contains("zz.txt"), "{}", ide_row(&cpu, 0));
}

/// The language manual in the IDE: EXT H at a word opens it there; F finds
/// a text, ENTER on a line of the contents opens the chapter.
#[test]
fn selfhost_ide_manual() {
    let help: Vec<(String, String)> = crate::ide_help().into_iter().map(|(n, t)| (format!("lib/help/{n}"), t)).collect();
    let run = |keys: &[u8]| {
        let files: Vec<(&str, &[u8])> = help.iter().map(|(n, t)| (n.as_str(), t.as_bytes())).collect();
        ide_run(&files, keys)
    };
    const LAST: usize = TROWS;
    // the cursor line: its row and text
    let cursor = |cpu: &Agon| {
        let r = (1..=LAST).find(|&r| ide_attr(cpu, r, 0) == 36).expect("no cursor line");
        (r, ide_row(cpu, r))
    };
    // `upper` under the cursor, EXT H
    let mut k = b"s = upper".to_vec();
    k.push(0x80 | b'h');
    let cpu = run(&k);
    let (at, text) = cursor(&cpu);
    assert!(text.contains("upper(s)"), "{text}");
    assert!(ide_row(&cpu, LAST + 1).contains("Manual"), "{}", ide_row(&cpu, LAST + 1));
    // See also: ENTER on `asc` opens it, DELETE comes back
    let rows: Vec<String> = (1..=LAST).map(|r| ide_row(&cpu, r)).collect();
    let asc = (at..rows.len()).find(|&r| rows[r].trim_start().starts_with("asc(s, i)")).expect("no See also line");
    k.extend(vec![2u8; asc + 1 - at]);
    k.push(13);
    let (_, text) = cursor(&run(&k));
    assert!(text.trim_start().starts_with("asc(s, i)") && text.contains("byte"), "{text}");
    k.push(8);
    let (_, text) = cursor(&run(&k));
    assert_eq!(text, rows[asc]);
    // a word the help does not have
    let mut k = b"nothing".to_vec();
    k.push(0x80 | b'h');
    let cpu = run(&k);
    assert!(ide_row(&cpu, LAST + 1).contains("no help for nothing"), "{}", ide_row(&cpu, LAST + 1));
    assert!(ide_row(&cpu, 1).contains("nothing"), "the text stays: {}", ide_row(&cpu, 1));
    // Help -> Language manual, find the contents line "9. Strings", ENTER
    let menu = [7u8, 4, 4, 4, 4, 2, 13];
    let cpu = run(&menu);
    assert!(ide_row(&cpu, 1).contains("LANGUAGE HELP"), "{}", ide_row(&cpu, 1));
    assert!(ide_row(&cpu, 0).contains("Back"), "{}", ide_row(&cpu, 0));
    let mut k = menu.to_vec();
    k.push(b'f');
    k.extend(b"9. Strings\r");
    k.push(13);
    let cpu = run(&k);
    assert!(ide_row(&cpu, 1).starts_with(" 9. Strings"), "{}", ide_row(&cpu, 1));
    assert_eq!(ide_attr(&cpu, 1, 40), 36, "the cursor line");
    assert!(!(1..=LAST).any(|r| ide_row(&cpu, r).contains("**") || ide_row(&cpu, r).contains('`')), "Markdown marks on the screen");
    // right: the next chapter; BREAK: back to the text
    let mut k2 = k.clone();
    k2.extend([4u8]);
    let cpu = run(&k2);
    assert!(ide_row(&cpu, 1).starts_with(" 10."), "{}", ide_row(&cpu, 1));
    assert_eq!(ide_attr(&cpu, 1, 60), 36);
    k2.push(10);
    let cpu = run(&k2);
    assert_eq!(ide_row(&cpu, 1), "   1");
    // closed and opened again: at the same place
    let mut k3 = k.clone();
    k3.extend([2u8, 2, 2]);
    let (_, place) = cursor(&run(&k3));
    k3.push(10);
    k3.extend(menu);
    let (_, text) = cursor(&run(&k3));
    assert_eq!(text, place);
    // I: the index; find in it looks through the other topics too
    let mut k3 = menu.to_vec();
    k3.push(b'i');
    assert!(ide_row(&run(&k3), 1).contains("INDEX"));
    let mut k3 = menu.to_vec();
    k3.push(b'f');
    k3.extend(b"a ball that bounces\r");
    let (_, text) = cursor(&run(&k3));
    assert!(text.contains("A ball that bounces"), "{text}");
    // not anywhere
    let mut k3 = menu.to_vec();
    k3.push(b'f');
    k3.extend(b"qqqq\r");
    let cpu = run(&k3);
    assert!(ide_row(&cpu, LAST + 1).contains("not found: qqqq"), "{}", ide_row(&cpu, LAST + 1));
    // down past the bottom: the rows move up 5 (shift_rows), the cursor on
    // the last row; up again: they move down
    let cpu = run(&k);
    let at9: Vec<String> = (1..=TROWS).map(|r| ide_row(&cpu, r)).collect();
    let mut k3 = k.clone();
    k3.extend(vec![2u8; TROWS - 1 + 5]);
    let cpu = run(&k3);
    for r in 1..=TROWS - 5 {
        assert_eq!(ide_row(&cpu, r), at9[r + 4], "row {r} after the downs");
    }
    assert_eq!(ide_attr(&cpu, TROWS, 40), 36, "the cursor line at the bottom");
    assert_ne!(ide_attr(&cpu, TROWS - 1, 40), 36);
    k3.extend(vec![1u8; TROWS - 1 + 5]);
    let cpu = run(&k3);
    for r in 1..=TROWS {
        assert_eq!(ide_row(&cpu, r), at9[r - 1], "row {r} after the ups");
    }
    assert_eq!(ide_attr(&cpu, 1, 40), 36, "the cursor line at the top");
}

/// Projects: EXT CAPS+P asks for the file's name and writes it, EXT CAPS+M sets the main
/// program; opening the .prj brings the files back; EXT CAPS+F finds in the files that are not
/// open too; EXT CAPS+O opens the file a line names.
#[test]
fn selfhost_ide_projects() {
    let main: &[u8] = b"include \"part.lz80n\"\nprint(hit())\n";
    let part: &[u8] = b"-- a part\nfunction hit() -> byte\n    return 7\nend\n";
    let files: Vec<(&str, &[u8])> = vec![("game/main.lz80n", main), ("game/part.lz80n", part), ("other.txt", b"other\n"), ("ide.ses", b"game/main.lz80n\n0\n0\n0\n0\n")];
    let named = [XK | b'P', 13];
    let cpu = ide_run(&files, &named);
    assert_eq!(ide_file(&cpu, "game/main.prj"), "LZ80N project\nmain=main.lz80n\ntext=main.lz80n\nline=1\nfront=0\n");
    assert!(ide_row(&cpu, STATUS).contains("project game/main.prj"), "{}", ide_row(&cpu, STATUS));
    // the include opened from its line, a file outside the project, all saved again
    let mut k = named.to_vec();
    k.extend([XK | b'O', K_DOWN, K_DOWN, XK | b'o', K_UP, 13]);
    k.extend(b"other.txt\r");
    k.push(XK | b'2');
    k.push(XK | b'P');
    let cpu = ide_run(&files, &k);
    let prj = ide_file(&cpu, "game/main.prj");
    assert_eq!(prj, "LZ80N project\nmain=main.lz80n\ntext=main.lz80n\nline=1\ntext=part.lz80n\nline=3\ntext=:other.txt\nline=1\nfront=1\n");
    assert_eq!(ide_row(&cpu, 3), "   3     return 7");
    assert!(ide_row(&cpu, 0).contains("[game/main.l"), "{}", ide_row(&cpu, 0));
    // closed (File, the tenth item): an empty file
    k.push(7);
    k.extend([K_DOWN; 9]);
    k.push(13);
    let cpu = ide_run(&files, &k);
    assert!(ide_row(&cpu, STATUS).contains("the project is closed"), "{}", ide_row(&cpu, STATUS));
    assert_eq!(ide_row(&cpu, 1), "   1");
    // opened by its name: the three files, the second one in front, on its line
    let mut fs = files[..3].to_vec();
    fs.push(("game/main.prj", prj.as_bytes()));
    let mut k = vec![XK | b'o', K_UP, 13];
    k.extend(b"game/main.prj\r");
    let cpu = ide_run(&fs, &k);
    assert_eq!(ide_row(&cpu, 3), "   3     return 7");
    assert!(ide_row(&cpu, STATUS).contains("Ln     3") && ide_row(&cpu, STATUS).contains("project game/main.prj"), "{}", ide_row(&cpu, STATUS));
    let ses = ide_file(&cpu, "ide.ses");
    assert!(ses.contains("\n3 1\n") && ses.ends_with("game/main.prj\n"), "{ses}");
    // the session knows the project
    fs.push(("ide.ses", ses.as_bytes()));
    let cpu = ide_run(&fs, &[]);
    assert!(ide_row(&cpu, STATUS).contains("Project game/main.prj"), "{}", ide_row(&cpu, STATUS));
    // not a project
    let bad: Vec<(&str, &[u8])> = vec![("bad.prj", b"hello\n")];
    let mut k = vec![XK | b'o', K_UP, 13];
    k.extend(b"bad.prj\r");
    let cpu = ide_run(&bad, &k);
    assert!(ide_row(&cpu, STATUS).contains("is not a project"), "{}", ide_row(&cpu, STATUS));

    // find in all files: the list, then to the place in the file that was not open
    let mut k = vec![XK | b'F'];
    k.extend(b"HIT\r");
    let cpu = ide_run(&files, &k);
    let rows: Vec<String> = (2..6).map(|r| ide_row(&cpu, r)).collect();
    assert!(rows[0].contains("Found: HIT"), "{rows:?}");
    assert!(rows[1].contains("main.lz80n  print(hit())") && rows[2].contains("part.lz80n  function hit() -> byte"), "{rows:?}");
    k.extend([K_DOWN, 13]);
    let cpu = ide_run(&files, &k);
    assert!(ide_row(&cpu, 0).ends_with("game/part.lz80n"), "{}", ide_row(&cpu, 0));
    assert!(ide_row(&cpu, STATUS).contains("Ln     2"), "{}", ide_row(&cpu, STATUS));
    let cpu = ide_run(&files, &[XK | b'F', b'q', b'q', b'q', 13]);
    assert!(ide_row(&cpu, STATUS).contains("not found in 2 files: qqq"), "{}", ide_row(&cpu, STATUS));
    let cpu = ide_run(&files, &[K_DOWN, XK | b'O']);
    assert!(ide_row(&cpu, STATUS).contains("no file name in this line"), "{}", ide_row(&cpu, STATUS));
}

/// Undo (EXT Z) and redo (EXT Y): typing is undone a word at a time, a run
/// of DELETEs at once; cut, paste, select all + delete, format; the
/// modified mark comes back to the saved state.
#[test]
fn selfhost_ide_undo() {
    let save = |k: &mut Vec<u8>, name: &str| {
        k.push(XK | b's');
        k.extend(name.as_bytes());
        k.push(13);
    };
    // words, then the line break and x
    let mut k = b"abc def\rx".to_vec();
    k.extend([XK | b'z', XK | b'z']);
    save(&mut k, "u.txt");
    let cpu = ide_run(&[], &k);
    assert_eq!(ide_file(&cpu, "u.txt"), "abc def\n");
    let mut k = b"abc def\rx".to_vec();
    k.extend([XK | b'z', XK | b'z', XK | b'z']);
    save(&mut k, "u.txt");
    assert_eq!(ide_file(&ide_run(&[], &k), "u.txt"), "abc\n");
    // all undone, two of them done again; a new change drops the rest
    let mut k = b"abc def\rx".to_vec();
    k.extend([XK | b'z'; 4]);
    k.extend([XK | b'y', XK | b'y']);
    save(&mut k, "u.txt");
    assert_eq!(ide_file(&ide_run(&[], &k), "u.txt"), "abc def\n");
    let mut k = b"abc def\rx".to_vec();
    k.extend([XK | b'z', XK | b'z', b'!', XK | b'y']);
    save(&mut k, "u.txt");
    let cpu = ide_run(&[], &k);
    assert_eq!(ide_file(&cpu, "u.txt"), "abc def!\n");
    // DELETE three times: one step; delete forward too
    let mut k = b"hello".to_vec();
    k.extend([K_BS, K_BS, K_BS, XK | b'z']);
    k.extend([XK | K_LEFT, K_DEL, K_DEL, XK | b'z', XK | b'y']);
    save(&mut k, "u.txt");
    assert_eq!(ide_file(&ide_run(&[], &k), "u.txt"), "llo\n");

    // a file: select all, delete, undo; cut lines, paste them, undo both
    let text = b"one\n  two\nthree\n";
    let files: [(&str, &[u8]); 2] = [("p.txt", text), ("ide.ses", b"p.txt\n0\n0\n0\n0\n")];
    let mut k = vec![XK | b'a', K_BS, XK | b'z'];
    k.extend([K_DOWN, XK | b'x', XK | b'x', K_DOWN, XK | b'v', XK | b'z', XK | b'z', XK | b'z']);
    k.push(XK | b's');
    let cpu = ide_run(&files, &k);
    assert_eq!(ide_file(&cpu, "p.txt"), "one\n  two\nthree\n", "status: {}", ide_row(&cpu, STATUS));
    let mut k = vec![K_DOWN, XK | b'x', XK | b'x', K_DOWN, XK | b'v', XK | b'z', XK | b'y'];
    k.push(XK | b's');
    assert_eq!(ide_file(&ide_run(&files, &k), "p.txt"), "three\none\n");
    // format, undo
    let cpu = ide_run(&files, &[XK | b'i', XK | b'z', XK | b's']);
    assert_eq!(ide_file(&cpu, "p.txt"), "one\n  two\nthree\n");
    let cpu = ide_run(&files, &[XK | b'i', XK | b'z', XK | b'y', XK | b's']);
    assert_eq!(ide_file(&cpu, "p.txt"), "one\ntwo\nthree\n");
    // the modified mark: a change, then undone: none; saved, changed, undone
    let cpu = ide_run(&files, b"x\x08");
    assert!(ide_row(&cpu, 0).contains("p.txt*"), "{}", ide_row(&cpu, 0));
    let cpu = ide_run(&files, &[b'x', XK | b'z']);
    assert!(ide_row(&cpu, 0).ends_with("p.txt"), "{}", ide_row(&cpu, 0));
    let cpu = ide_run(&files, &[b'x', XK | b's', b'y', XK | b'z']);
    assert!(ide_row(&cpu, 0).ends_with("p.txt"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_file(&cpu, "p.txt"), "xone\n  two\nthree\n");
    let cpu = ide_run(&files, &[b'x', XK | b's', XK | b'z']);
    assert!(ide_row(&cpu, 0).contains("p.txt*"), "{}", ide_row(&cpu, 0));
    // nothing more to undo
    let cpu = ide_run(&files, &[b'x', XK | b'z', XK | b'z']);
    assert!(ide_row(&cpu, STATUS).contains("nothing to undo"), "{}", ide_row(&cpu, STATUS));
    // the first save keeps the old file as p.txt.bak
    let cpu = ide_run(&files, &[b'x', XK | b's', b'y', XK | b's']);
    assert_eq!(ide_file(&cpu, "p.txt.bak"), "one\n  two\nthree\n");
    assert_eq!(ide_file(&cpu, "p.txt"), "xyone\n  two\nthree\n");
}

/// Several files open: tabs in the menu bar, EXT N / O open new tabs, EXT 1-4
/// and EXT W switch; EXT Q closes, asking about the changes first (Y saves,
/// a new file through Save as; N drops them; BREAK cancels); the session
/// keeps the open files, a new file's text too.
#[test]
fn selfhost_ide_files() {
    let files: [(&str, &[u8]); 3] = [("a.txt", b"aaa\n"), ("b.txt", b"bbb\n"), ("ide.ses", b"a.txt\n0\n0\n0\n0\n")];
    // a new tab with text, b.txt opened by its name
    let open_b = [XK | b'o', K_UP, 13, b'b', b'.', b't', b'x', b't', 13];
    let mut k = vec![XK | b'n'];
    k.extend(b"new");
    k.extend(open_b);
    let cpu = ide_run(&files, &k);
    assert!(ide_row(&cpu, 0).ends_with("a.txt (new)* b.txt"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 1), "   1 bbb");
    let at = ide_row(&cpu, 0).find("b.txt").unwrap();
    assert_eq!(ide_attr(&cpu, 0, at), 29, "the open tab");
    // EXT 2: the new file; EXT W: the next one (b.txt), again: a.txt
    let mut k2 = k.clone();
    k2.extend([XK | b'2']);
    assert_eq!(ide_row(&ide_run(&files, &k2), 1), "   1 new");
    let mut k2 = k.clone();
    k2.extend([XK | b'2', XK | b'w', XK | b'w']);
    assert_eq!(ide_row(&ide_run(&files, &k2), 1), "   1 aaa");
    // the session: the three files, the new one's text in ide.t1
    let cpu = ide_run(&files, &k);
    let ses = ide_file(&cpu, "ide.ses");
    let lines: Vec<&str> = ses.lines().collect();
    assert_eq!(&lines[6..], ["3 2", "a.txt", "0", "0", "0", "0", "", "0", "3", "0", "2", "b.txt", "0", "0", "0", "0"], "{ses}");
    assert_eq!(ide_file(&cpu, "ide.t1"), "new\n");
    // ... and back: the same tabs, the new file with its text and changed
    let fs = &cpu.mos;
    let ses_b = fs.files["ide.ses"].clone();
    let t1 = fs.files["ide.t1"].clone();
    let files2: [(&str, &[u8]); 4] = [("a.txt", b"aaa\n"), ("b.txt", b"bbb\n"), ("ide.ses", &ses_b), ("ide.t1", &t1)];
    let cpu = ide_run(&files2, &[XK | b'2']);
    assert!(ide_row(&cpu, 0).ends_with("a.txt (new)* b.txt"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 1), "   1 new");
    // (the session at the end of the script keeps it again)
    assert_eq!(ide_file(&cpu, "ide.t1"), "new\n");

    // EXT Q on the new file: the question
    let mut k2 = k.clone();
    k2.extend([XK | b'2', XK | b'q']);
    let cpu = ide_run(&files, &k2);
    assert!(ide_row(&cpu, 13).contains("Save the changes to (new)?"), "{}", ide_row(&cpu, 13));
    assert!(ide_row(&cpu, 15).contains("[Y] Yes   [N] No   [Esc] Cancel"), "{}", ide_row(&cpu, 15));
    // N: dropped (b.txt opens, the next one)
    let mut k3 = k2.clone();
    k3.push(b'n');
    let cpu = ide_run(&files, &k3);
    assert!(ide_row(&cpu, 0).ends_with("a.txt b.txt"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 1), "   1 bbb");
    // BREAK: nothing happens
    let mut k3 = k2.clone();
    k3.push(K_BRK);
    let cpu = ide_run(&files, &k3);
    assert!(ide_row(&cpu, 0).ends_with("a.txt (new)* b.txt"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 13), "~", "the question closed");
    // Y: Save as, then closed
    let mut k3 = k2.clone();
    k3.push(b'y');
    k3.extend(b"c.txt\r");
    let cpu = ide_run(&files, &k3);
    assert_eq!(ide_file(&cpu, "c.txt"), "new\n");
    assert!(ide_row(&cpu, 0).ends_with("a.txt b.txt"), "{}", ide_row(&cpu, 0));
    // a changed file with a name: Y saves it; no changes: closed at once
    let mut k3 = vec![b'X', XK | b'q', b'y'];
    k3.extend([XK | b'q']);
    let cpu = ide_run(&files, &k3);
    assert_eq!(ide_file(&cpu, "a.txt"), "Xaaa\n");
    assert!(ide_row(&cpu, 0).contains("(new)"), "{}", ide_row(&cpu, 0));
    // a file open already: its tab
    let mut k3 = k.clone();
    k3.extend([XK | b'o', K_UP, 13, b'a', b'.', b't', b'x', b't', 13]);
    let cpu = ide_run(&files, &k3);
    assert!(ide_row(&cpu, 0).ends_with("a.txt (new)* b.txt"), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_row(&cpu, 1), "   1 aaa");
    // four open: EXT N replaces this one, asking first
    let mut k3 = k.clone();
    k3.extend([XK | b'n', b'4', XK | b'n']);
    let cpu = ide_run(&files, &k3);
    assert!(ide_row(&cpu, 13).contains("Save the changes to (new)?"), "{}", ide_row(&cpu, 13));
    k3.push(b'n');
    let cpu = ide_run(&files, &k3);
    assert!(ide_row(&cpu, 0).ends_with("a.txt (new)* b.txt (new)"), "{}", ide_row(&cpu, 0));
    // Save all; the recent files (File -> Recent files)
    let mut k3 = vec![b'1', XK | b'o', K_UP, 13, b'b', b'.', b't', b'x', b't', 13, b'2'];
    k3.push(XK | b'n');
    k3.extend([7, 2, 2, 2, 2, 2, 13]);
    let cpu = ide_run(&files, &k3);
    assert_eq!(ide_file(&cpu, "a.txt"), "1aaa\n");
    assert_eq!(ide_file(&cpu, "b.txt"), "2bbb\n");
    assert_eq!(ide_file(&cpu, "ide.rec"), "b.txt\n");
    let files3: [(&str, &[u8]); 3] = [("a.txt", b"aaa\n"), ("b.txt", b"bbb\n"), ("ide.rec", b"b.txt\nsub/z.txt\n")];
    let cpu = ide_run(&files3, &[7, 2, 2, 13]);
    assert!(ide_row(&cpu, 2).contains("Recent files"), "{}", ide_row(&cpu, 2));
    assert!(ide_row(&cpu, 3).contains("b.txt") && ide_row(&cpu, 4).contains("sub/z.txt"), "{}", ide_row(&cpu, 4));
    let cpu = ide_run(&files3, &[7, 2, 2, 13, 13]);
    assert_eq!(ide_row(&cpu, 1), "   1 bbb");
}

/// File -> Exit (EXT CAPS+Q): back to MOS on an empty screen; every file with
/// changes asks first (Y saves, N drops them, BREAK stays).
#[test]
fn selfhost_ide_exit() {
    let files: [(&str, &[u8]); 3] = [("a.txt", b"aaa
"), ("b.txt", b"bbb
"), ("ide.ses", b"a.txt
0
0
0
0
")];
    // (the keys after the exit must not be typed)
    let left = |cpu: &Agon| (0..cpu.vdp.rows).all(|r| ide_row(cpu, r).is_empty());
    let cpu = ide_run(&files, &[XK | b'Q', b'z']);
    assert!(left(&cpu), "{}", ide_row(&cpu, 0));
    assert_eq!(ide_file(&cpu, "a.txt"), "aaa
");
    // the menu: File, its last item
    let cpu = ide_run(&files, &[7, K_UP, 13]);
    assert!(left(&cpu), "{}", ide_row(&cpu, 0));
    // changes in two files
    let k = [b'1', XK | b'o', K_UP, 13, b'b', b'.', b't', b'x', b't', 13, b'2', XK | b'Q'];
    let cpu = ide_run(&files, &k);
    assert!(ide_row(&cpu, 13).contains("Save the changes to b.txt?"), "{}", ide_row(&cpu, 13));
    let with = |more: &[u8]| ide_run(&files, &[&k[..], more].concat());
    let cpu = with(&[b'y']);
    assert!(ide_row(&cpu, 13).contains("Save the changes to a.txt?"), "{}", ide_row(&cpu, 13));
    let cpu = with(&[b'y', K_BRK]);
    assert!(!left(&cpu), "BREAK stays");
    let cpu = with(&[b'y', b'n']);
    assert!(left(&cpu));
    assert_eq!(ide_file(&cpu, "b.txt"), "2bbb
");
    assert_eq!(ide_file(&cpu, "a.txt"), "aaa
", "dropped");
    let cpu = with(&[b'n', b'y']);
    assert!(left(&cpu));
    assert_eq!(ide_file(&cpu, "b.txt"), "bbb
", "dropped");
    assert_eq!(ide_file(&cpu, "a.txt"), "1aaa
");
}

/// Find (any case unless Search -> Match case), the match selected; EXT J /
/// EXT P next and previous; Replace (EXT E) one at a time or all.
#[test]
fn selfhost_ide_find() {
    let text = b"Alpha beta\nalpha BETA\ngamma alpha\n";
    let files: [(&str, &[u8]); 2] = [("p.txt", text), ("ide.ses", b"p.txt\n0\n0\n0\n0\n")];
    let status = |keys: &[u8]| ide_row(&ide_run(&files, keys), STATUS);
    let mut k = vec![XK | b'f'];
    k.extend(b"alpha\r");
    assert!(status(&k).contains("Ln     1 Col   6"), "{}", status(&k));
    let cpu = ide_run(&files, &k);
    assert_eq!((ide_attr(&cpu, 1, 5), ide_attr(&cpu, 1, 9), ide_attr(&cpu, 1, 10), ide_attr(&cpu, 1, 11)), (36, 36, 31, 20), "the match selected");
    let mut k2 = k.clone();
    k2.extend([XK | b'j', XK | b'j']);
    assert!(status(&k2).contains("Ln     3 Col  12"), "{}", status(&k2));
    k2.push(XK | b'p');
    assert!(status(&k2).contains("Ln     2 Col   6"), "{}", status(&k2));
    k2.extend([XK | b'j', XK | b'j']);
    assert!(status(&k2).contains("Ln     1 Col   6"), "around the end: {}", status(&k2));
    // match case: Search -> Match case
    let mut k2 = vec![7, K_RIGHT, K_RIGHT, K_DOWN, K_DOWN, K_DOWN, K_DOWN, 13, XK | b'f'];
    k2.extend(b"alpha\r");
    assert!(status(&k2).contains("Ln     2 Col   6"), "{}", status(&k2));
    // typing replaces the match
    let mut k2 = vec![XK | b'f'];
    k2.extend(b"BETA\rX");
    k2.push(XK | b's');
    assert_eq!(ide_file(&ide_run(&files, &k2), "p.txt"), "Alpha X\nalpha BETA\ngamma alpha\n");
    // replace: yes, no, yes, stop
    let mut k2 = vec![XK | b'e'];
    k2.extend(b"alpha\rZ\r");
    k2.extend([b'y', b'n', b'y', K_BRK, XK | b's']);
    let cpu = ide_run(&files, &k2);
    assert_eq!(ide_file(&cpu, "p.txt"), "Z beta\nalpha BETA\ngamma Z\n", "status: {}", ide_row(&cpu, STATUS));
    // all: a -> aa (the text gets longer, every one once)
    let mut k2 = vec![XK | b'e'];
    k2.extend(b"a\raa\ra");
    k2.push(XK | b's');
    let cpu = ide_run(&files, &k2);
    assert_eq!(ide_file(&cpu, "p.txt"), "aalphaa betaa\naalphaa BETaa\ngaammaa aalphaa\n");
    k2.pop();
    let cpu = ide_run(&files, &k2);
    assert!(ide_row(&cpu, STATUS).contains("replaced: 10"), "{}", ide_row(&cpu, STATUS));
    // ... one undo step
    let mut k2 = vec![XK | b'e'];
    k2.extend(b"a\raa\ra");
    k2.extend([XK | b'z', XK | b's']);
    assert_eq!(ide_file(&ide_run(&files, &k2), "p.txt"), "Alpha beta\nalpha BETA\ngamma alpha\n");
}

/// ENTER indents after the first line of a block, `end` / `else` / a closing
/// bracket go back by themselves; EXT T / EXT CAPS+T indent and unindent
/// the lines, EXT - comments them.
#[test]
fn selfhost_ide_lines() {
    let typed = |text: &[u8]| {
        let mut k = text.to_vec();
        k.push(XK | b's');
        k.extend(b"t.lz80n\r");
        ide_file(&ide_run(&[], &k), "t.lz80n")
    };
    assert_eq!(
        typed(b"function f(byte a)\rif a > 1 then\rprint(1)\relse\rprint(2)\rend\rend"),
        "function f(byte a)\n    if a > 1 then\n        print(1)\n    else\n        print(2)\n    end\nend\n"
    );
    assert_eq!(typed(b"byte t[2] = {\r1, 2\r}\rwhile true do\rbreak\rend"), "byte t[2] = {\n    1, 2\n}\nwhile true do\n    break\nend\n");
    // `endx` is not `end`; a block closed on its line: no indentation
    assert_eq!(typed(b"if a then\rendx = 1\rif b then c() end\rd()"), "if a then\n    endx = 1\n    if b then c() end\n    d()\n");

    let text = b"a\n  b\n\nc\n";
    let files: [(&str, &[u8]); 2] = [("p.txt", text), ("ide.ses", b"p.txt\n0\n0\n0\n0\n")];
    let run = |keys: &[u8]| {
        let mut k = keys.to_vec();
        k.push(XK | b's');
        ide_file(&ide_run(&files, &k), "p.txt")
    };
    assert_eq!(run(&[XK | b'a', XK | b't']), "    a\n      b\n\n    c\n");
    assert_eq!(run(&[XK | b'a', XK | b't', XK | b'T', XK | b'T']), "a\nb\n\nc\n");
    assert_eq!(run(&[XK | b't', XK | b't', b'x']), "        xa\n  b\n\nc\n");
    assert_eq!(run(&[XK | b'a', XK | b't', XK | b'z']), "a\n  b\n\nc\n");
    assert_eq!(run(&[XK | b'a', XK | b'-']), "-- a\n--   b\n\n-- c\n");
    assert_eq!(run(&[XK | b'a', XK | b'-', XK | b'-']), "a\n  b\n\nc\n");
    assert_eq!(run(&[K_DOWN, XK | b'-']), "a\n  -- b\n\nc\n");
}

/// Go to the definition (EXT D: this file, an included file opened in a
/// tab), the function list (EXT U), bookmarks (EXT 9, EXT 0), the bracket
/// pair at the cursor.
#[test]
fn selfhost_ide_navigate() {
    let main = b"include \"lib/m.lz80n\"\nfunction sq(word x) -> word\n    return x * x\nend\nprint(sq(two()))\n";
    let files: [(&str, &[u8]); 3] = [("p.lz80n", main), ("lib/m.lz80n", b"-- m\nfunction two() -> byte\n    return 2\nend\n"), ("ide.ses", b"p.lz80n\n0\n0\n0\n0\n")];
    let st = |cpu: &Agon| ide_row(cpu, STATUS);
    // `sq` in the last line
    let to_sq = [XK | K_DOWN, K_RIGHT, K_RIGHT, K_RIGHT, K_RIGHT, K_RIGHT, K_RIGHT, K_RIGHT];
    let mut k = to_sq.to_vec();
    k.push(XK | b'd');
    let cpu = ide_run(&files, &k);
    assert!(st(&cpu).contains("Ln     2 Col  10"), "{}", st(&cpu));
    // `two`: in lib/m.lz80n, opened in a tab
    let mut k = to_sq.to_vec();
    k.extend([K_RIGHT, K_RIGHT, K_RIGHT, XK | b'd']);
    let cpu = ide_run(&files, &k);
    assert!(ide_row(&cpu, 0).ends_with("p.lz80n lib/m.lz80n"), "{}", ide_row(&cpu, 0));
    assert!(st(&cpu).contains("Ln     2 Col  10"), "{}", st(&cpu));
    // the function list: sq selected (the one above the cursor), ENTER
    let cpu = ide_run(&files, &[XK | K_DOWN, XK | b'u']);
    assert!(ide_row(&cpu, 3).contains("function sq(word x) -> word") && ide_row(&cpu, 3).ends_with("2"), "{}", ide_row(&cpu, 3));
    assert_eq!(ide_attr(&cpu, 3, 20), 29);
    let cpu = ide_run(&files, &[XK | K_DOWN, XK | b'u', 13]);
    assert!(st(&cpu).contains("Ln     2 Col  10"), "{}", st(&cpu));
    // bookmarks: line 3 and 5; from the top: 3, then 5, then 3 again
    let bm = [K_DOWN, K_DOWN, XK | b'9', K_DOWN, K_DOWN, XK | b'9', XK | K_UP];
    let mut k = bm.to_vec();
    k.push(XK | b'0');
    let cpu = ide_run(&files, &k);
    assert!(st(&cpu).contains("Ln     3"), "{}", st(&cpu));
    assert_eq!((ide_row(&cpu, 3).as_bytes()[4], ide_attr(&cpu, 3, 4)), (b'>', 46));
    k.extend([XK | b'0', XK | b'0']);
    assert!(st(&ide_run(&files, &k)).contains("Ln     3"));
    // a line inserted above: the marks move with their lines
    let mut k = bm.to_vec();
    k.extend([13, XK | b'0']);
    assert!(st(&ide_run(&files, &k)).contains("Ln     4"));
    // the pair at the cursor: after `print(sq(two()))`, the brackets of
    // print; on `function`, its `end`
    let cpu = ide_run(&files, &[XK | K_DOWN, XK | K_RIGHT]);
    assert_eq!((ide_attr(&cpu, 5, 5 + 5), ide_attr(&cpu, 5, 5 + 15), ide_attr(&cpu, 5, 5 + 8)), (45, 45, 20));
    let cpu = ide_run(&files, &[K_DOWN]);
    assert_eq!((ide_attr(&cpu, 2, 6), ide_attr(&cpu, 4, 5), ide_attr(&cpu, 4, 7)), (45, 45, 45));
}


/// EXT SPACE finishes names: from the library, the program, an included file, the fields behind
/// a point; the status line shows what a function wants.
#[test]
fn selfhost_ide_completion() {
    let main = "include \"part.lz80n\"\nstruct Player\n    fixed xpos, ypos\n    byte lives\nend\nclass Ship extends Player\n    Player partner\n    function shoot(byte how)\n        self.lives = how\n    end\nend\nfunction fly_away(byte speed, string why) -> bool\n    return true\nend\nPlayer hero\nShip ship[3]\n-- fly_in_comment\n\n";
    let part = "const FLY_HIGH = 5\nfunction flying(byte a)\nend\nstruct Rock\n    byte weight\nend\n";
    let help: Vec<(String, String)> = crate::ide_help().into_iter().map(|(n, t)| (format!("lib/help/{n}"), t)).collect();
    let names = &help.iter().find(|h| h.0.ends_with("names.txt")).unwrap().1;
    let ses: &[u8] = b"p.lz80n\n0\n0\n0\n0\n";
    let files = [("p.lz80n", main.as_bytes()), ("part.lz80n", part.as_bytes()), ("lib/help/names.txt", names.as_bytes()), ("ide.ses", ses), ("ide.hint", b"1")];
    let run = |text: &str, keys: &[u8]| {
        let mut k = vec![XK | K_DOWN];
        k.extend(text.bytes());
        k.extend(keys);
        ide_run(&files, &k)
    };
    let line = |text: &str, keys: &[u8]| {
        let mut k = keys.to_vec();
        k.push(XK | b's');
        let cpu = run(text, &k);
        ide_file(&cpu, "p.lz80n").trim_end().lines().last().unwrap().to_string()
    };
    let sp = XK | b' ';
    // one name only; with ( and, when the function wants nothing, )
    assert_eq!(line("layer2_cle", &[sp]), "layer2_clear(");
    assert_eq!(line("vsy", &[sp]), "vsync()");
    assert_eq!(line("key_spa", &[sp]), "KEY_SPACE");
    // a list: fly_away, FLY_HIGH, flying
    assert_eq!(line("fly", &[sp, 13]), "fly_away(");
    assert_eq!(line("fly", &[sp, K_DOWN, 13]), "FLY_HIGH");
    assert_eq!(line("fly", &[sp, K_UP, sp]), "flying(");
    assert_eq!(line("fl", &[sp, b'y', b'i', 13]), "flying(");
    assert_eq!(line("fly", &[sp, K_BRK, b'x']), "flyx");
    assert_eq!(line("flyi", &[sp, XK | b'z']), "flyi");
    // behind a point
    assert_eq!(line("hero.x", &[sp]), "hero.xpos");
    assert_eq!(line("hero.", &[sp, K_DOWN, 13]), "hero.xpos");
    assert_eq!(line("ship[1].pa", &[sp]), "ship[1].partner");
    assert_eq!(line("ship[1].partner.y", &[sp]), "ship[1].partner.ypos");
    assert_eq!(line("ship[2].sh", &[sp]), "ship[2].shoot(");
    assert_eq!(line("sprite[0].mirror_x = sprite[1].overl", &[sp]), "sprite[0].mirror_x = sprite[1].overlaps(");
    assert_eq!(line("--layer2_cle", &[sp]), "--layer2_cle");
    // TAB: the same, but where no name begins it indents the line
    assert_eq!(line("vsy", &[11]), "vsync()");
    assert_eq!(line("fly", &[11, 11]), "fly_away(");
    assert_eq!(line("x = 5", &[11]), "    x = 5");
    // the list on the screen
    let cpu = run("fly", &[sp]);
    let r = (0..30).find(|&r| ide_row(&cpu, r).ends_with(" fly")).expect("no line");
    let rows: Vec<String> = (1..4).map(|i| ide_row(&cpu, r + i)).collect();
    assert!(rows[0].contains(" fly_away(byte speed, string why) -> bool"), "{rows:?}");
    assert!(rows[1].contains(" FLY_HIGH"), "{rows:?}");
    assert!(rows[2].contains(" flying(byte a)"), "{rows:?}");
    // gone again, it leaves nothing behind; the same screen as after typing the name
    let screen = |text: &str, keys: &[u8]| {
        let cpu = run(text, keys);
        (0..30).map(|r| ide_row(&cpu, r) + "\n").collect::<String>()
    };
    let up = [XK | K_UP, 13, K_UP];
    for start in [&[][..], &up[..]] {
        let typed = |t: &[u8]| [start, t].concat();
        assert_eq!(screen("", &typed(&[b'f', b'l', sp, b'y', K_BS, b'y', b'i', 13])), screen("", &typed(b"flying(")));
    }
    // the status line: what a function wants, the next part marked; names of the library
    let st = |text: &str| run(text, &[]);
    let cpu = st("plot(1, ");
    let s = ide_row(&cpu, STATUS);
    println!("{s}");
    assert!(s.starts_with(" plot("), "{s}");
    let c = s.find(',').unwrap() + 2;
    assert_eq!((ide_attr(&cpu, STATUS, c - 3), ide_attr(&cpu, STATUS, c)), (30, 29));
    let s = ide_row(&st("if fly_away(3, "), STATUS);
    assert!(s.starts_with(" fly_away(byte speed, string why) -> bool"), "{s}");
    let s = ide_row(&st("flying("), STATUS);
    assert!(s.starts_with(" flying(byte a)"), "{s}");
    let s = ide_row(&st("layer2_"), STATUS);
    println!("{s}");
    assert!(s.contains(":  layer2_"), "{s}");
}

/// The keyboard through MOS's key events (the handler set with
/// mos_setkbvector): letters, symbols, shifted letters, the cursor keys,
/// BACKSPACE and ENTER.
#[test]
fn selfhost_ide_keyboard() {
    // (ide.on: as after a compile, no splash screen)
    let mut cpu = ide_cpu(&[("ide.on", b"")]);
    cpu.run_frames(20).unwrap();
    let (left, right, up, down, bs, enter) = (154u8, 156u8, 150u8, 152u8, 132u8, 143u8);
    let keys: &[(u8, u8, u8)] = &[
        (b'h', 0, 0),
        (b'i', 0, 0),
        (b'=', 0, 0),
        (b'T', 2, 0),     // (shift)
        (b'9', 0, 0),
        (127, 0, bs),     // BACKSPACE: the 9
        (b'a', 0, 0),
        (0, 0, left),
        (0, 0, left),
        (b's', 0, 0),
        (127, 0, bs),
        (b'k', 0, 0),
        (0, 0, right),
        (b'j', 0, 0),
        (13, 0, enter),
        (b'l', 0, 0),
        (0, 0, up),
        (b'j', 0, 0),
        (0, 0, down),
        (b'k', 0, 0),
        (0, 0, left),
        (b'j', 0, 0),
    ];
    for &(a, m, v) in keys {
        cpu.key(a, m, v);
        cpu.run_frames(3).unwrap();
    }
    cpu.run_frames(10).unwrap();
    // hi=Ta, left twice, s, BACKSPACE (the s), k: hi=kTa; right, j: hi=kTja;
    // ENTER (splits: a), l: la; up (column 1), j: hji=kTj; down, k, left, j: lajk
    assert_eq!(ide_row(&cpu, 1), "   1 hji=kTj");
    assert_eq!(ide_row(&cpu, 2), "   2 lajk");
}

/// The whole chain on the SD card --export-selfhost writes: the editor
/// types a program, saves it, Build -> Compile; ide.bin runs lexer.bin,
/// codegen.bin and asm.bin (each loads the next one), which comes back to
/// the editor; it shows the result. prog.bin (named after prog.lz80n)
/// prints what it should.
#[test]
fn selfhost_ide_chain() {
    let ext = |c: u8| 0x80 | c;
    let mut script = b"function sq(word x) -> word\rreturn x * x\rend\rprint(\"sq\", sq(1))".to_vec();
    script.extend([K_LEFT, K_LEFT, b'2']);
    script.extend([ext(b's')]);
    script.extend(b"prog.lz80n\r");
    script.push(ext(b'b'));
    let mut mos = Mos::default();
    for (n, d) in crate::tests_ez80::selfhost_sd() {
        mos.files.insert(n, d);
    }
    mos.files.insert("ide.key".into(), script);
    mos.files.insert("ide.once".into(), vec![]);
    let bin = mos.files["ide.bin"].clone();
    let mut cpu = Agon::new(&bin, mos);
    let t = std::time::Instant::now();
    // (ide.once: the editor the chain comes back to reads the keyboard; it
    // is back when its status line says how the compile went)
    let mut back = false;
    for _ in 0..400 {
        cpu.run_frames(50).unwrap_or_else(|e| panic!("{e}\n{}", cpu.vdp.text()));
        if cpu.mos.files.contains_key("prog.bin") && ide_row(&cpu, STATUS).contains("compiled") {
            back = true;
            break;
        }
    }
    assert!(back, "the editor did not come back: {}\n{}", ide_row(&cpu, STATUS), cpu.vdp.text());
    eprintln!("the chain: {:.1} s emulated ({:.1} s here)", cpu.cycles as f64 / 18.432e6, t.elapsed().as_secs_f64());
    let fs = &cpu.mos.files;
    for e in ["codegen.err", "asm.err", "assets.err"] {
        assert!(!fs.contains_key(e), "{}", String::from_utf8_lossy(&fs[e]));
    }
    let prog = "function sq(word x) -> word\n    return x * x\nend\nprint(\"sq\", sq(12))\n";
    assert_eq!(String::from_utf8_lossy(&fs["prog.lz80n"]), prog);
    let log = String::from_utf8_lossy(&fs["build.log"]).to_string();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines[0], "LZ80N: compiling prog.lz80n", "{log}");
    for (i, stage) in ["lexer: ", "codegen: ", "asm: "].iter().enumerate() {
        assert!(lines[i + 1].starts_with(stage), "{log}");
    }
    assert!(!fs.contains_key("ide.on"), "ide.on left behind");
    let status = ide_row(&cpu, STATUS);
    assert!(status.contains("compiled"), "status: {status}\n{}", cpu.vdp.text());
    // prog.bin: the program, named after prog.lz80n
    assert!(!fs.contains_key("out.bin"));
    assert!(status.contains("prog.bin"), "status: {status}");
    let mut m = Agon::new(&fs["prog.bin"], Mos::default());
    m.run(2_000_000_000).unwrap();
    assert!(m.vdp.text().contains("sq 144"), "{}", m.vdp.text());
}

/// Build -> Compile & run (EXT R): the program runs, and at its end the
/// runtime waits for a key and starts the IDE again.
#[test]
fn selfhost_ide_run_returns() {
    let ext = |c: u8| 0x80 | c;
    let mut script = b"print(\"hi\", 6 * 7)".to_vec();
    script.extend([ext(b's')]);
    script.extend(b"prog.lz80n\r");
    script.push(ext(b'r'));
    let mut mos = Mos::default();
    for (n, d) in crate::tests_ez80::selfhost_sd() {
        mos.files.insert(n, d);
    }
    mos.files.insert("ide.key".into(), script);
    mos.files.insert("ide.once".into(), vec![]);
    let bin = mos.files["ide.bin"].clone();
    let mut cpu = Agon::new(&bin, mos);
    // the program has run and waits for a key
    let mut waiting = false;
    for _ in 0..400 {
        cpu.run_frames(50).unwrap_or_else(|e| panic!("{e}\n{}", cpu.vdp.text()));
        if cpu.vdp.text().contains("Press a key to go back") {
            waiting = true;
            break;
        }
    }
    assert!(waiting, "the program did not end: {}", cpu.vdp.text());
    assert!(cpu.vdp.text().contains("hi 42"), "{}", cpu.vdp.text());
    assert!(!cpu.exited, "back to MOS");
    // still waiting a while later; then a key
    cpu.run_frames(20).unwrap();
    assert!(!cpu.exited && cpu.mos.files.contains_key("ide.ret"));
    cpu.key(b' ', 0, 0);
    let mut back = false;
    for _ in 0..100 {
        cpu.run_frames(50).unwrap_or_else(|e| panic!("{e}\n{}", cpu.vdp.text()));
        if !cpu.mos.files.contains_key("ide.ret") && ide_row(&cpu, STATUS).contains("compiled") {
            back = true;
            break;
        }
    }
    assert!(back, "the IDE did not come back: {}\n{}", ide_row(&cpu, STATUS), cpu.vdp.text());
    assert!(!cpu.exited, "back to MOS");
    // the IDE's own end goes to MOS, not to itself again
    assert_ne!(cpu.peek(0x0AF100), 0xA5, "the return marker is still set");
    // started from MOS, a marker left behind (a reset) does not count
    let mut m = Agon::new(&cpu.mos.files["prog.bin"], Mos::default());
    m.poke(0x0AF100, 0xA5);
    m.run(2_000_000_000).unwrap();
    assert!(m.vdp.text().contains("hi 42") && !m.vdp.text().contains("Press a key"), "{}", m.vdp.text());
}

/// Build -> Export: the program and the folder data beside its source go into export/;
/// EXT CAPS+O in the line of a picture shows it and comes back.
#[test]
fn selfhost_ide_export_and_view() {
    let png = std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/assets/badge.png")).unwrap();
    let big: Vec<u8> = (0..3000u32).map(|i| (i * 7) as u8).collect();
    let start = |ses: &[u8], key: u8, main: &str, extra: (&str, Vec<u8>)| {
        let mut mos = Mos::default();
        for (n, d) in crate::tests_ez80::selfhost_sd() {
            mos.files.insert(n, d);
        }
        let game: [(&str, &[u8]); 8] = [
            ("game/main.lz80n", main.as_bytes()),
            ("game/part.lz80n", b"function hit() -> byte\n    return 7\nend\n"),
            ("game/p.png", &png),
            ("game/data/one.lev", &big),
            ("game/data/more/two.lev", b"two"),
            ("ide.ses", ses),
            ("ide.once", b""),
            ("ide.key", &[key]),
        ];
        for (n, d) in game {
            mos.files.insert(n.into(), d.to_vec());
        }
        mos.files.insert(extra.0.into(), extra.1);
        let bin = mos.files["ide.bin"].clone();
        Agon::new(&bin, mos)
    };
    let wait = |cpu: &mut Agon, f: &dyn Fn(&Agon) -> bool| {
        for _ in 0..600 {
            cpu.run_frames(50).unwrap_or_else(|e| panic!("{e}\n{}", cpu.vdp.text()));
            if f(cpu) {
                return;
            }
        }
        panic!("too long: {}\n{:?}", cpu.vdp.text(), cpu.mos.files.keys());
    };
    let mut cpu = start(b"game/part.lz80n\n0\n0\n0\n0\ngame/main.lz80n\n", XK | b'E', "include \"part.lz80n\"\nprint(hit())\nasset p = image(\"p.png\")\n", ("x", vec![]));
    wait(&mut cpu, &|c| ide_row(c, STATUS).contains("exported"));
    assert!(ide_row(&cpu, STATUS).contains("exported: game/export/main.bin and 2 files"), "{}", ide_row(&cpu, STATUS));
    let fs = &cpu.mos.files;
    assert!(fs["game/export/main.bin"] == fs["game/main.bin"]);
    assert!(fs["game/export/data/one.lev"] == big && fs["game/export/data/more/two.lev"] == b"two");

    let asset = |n: &str| std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/assets").join(n)).unwrap();
    for (line, name, data) in [
        ("asset p = image(\"p.png\")", "game/p.png", png.clone()),
        ("asset p = \"b.wav\"", "game/b.wav", asset("boom.wav")),
        ("asset p = \"s.spr\"", "game/s.spr", (0..768u32).map(|i| i as u8).collect()),
    ] {
    let mut cpu = start(b"game/main.lz80n\n2\n0\n0\n0\ngame/main.lz80n\n", XK | b'O', &format!("print(1)\n\n{line}\n"), (name, data));
    wait(&mut cpu, &|c| c.mos.files.contains_key("ide.ret"));
    cpu.run_frames(100).unwrap();
    assert!(cpu.vdp.text().contains("Press a key to go back"), "{}", cpu.vdp.text());
    cpu.key(b' ', 0, 0);
    wait(&mut cpu, &|c| !c.mos.files.contains_key("ide.ret") && ide_row(c, STATUS).starts_with(" Ln"));
    assert_eq!(ide_row(&cpu, 3), format!("   3 {line}"));
    assert!(!cpu.mos.files.contains_key("ide.view") && !cpu.vdp.text().contains("Build output"), "{}", cpu.vdp.text());
    }
}

/// Four open files of 775 lines together (more than the 640 line slots of
/// 1.4.0): all of them are loaded, and saving one writes it whole.
#[test]
fn selfhost_ide_many_lines() {
    let ex = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let read = |n: &str| std::fs::read(ex.join(n)).unwrap();
    let (hires, shooter, christmas) = (read("hires.lz80n"), read("shooter.lz80n"), read("christmas.lz80n"));
    let ses = b"c.lz80n\n0\n0\n0\n0\nc.lz80n\n4 3\nh.lz80n\n0\n0\n0\n0\ns.lz80n\n0\n0\n0\n0\nt.txt\n0\n0\n0\n0\nc.lz80n\n0\n0\n0\n0\n";
    let keys = [b'x', XK | b's'];
    let cpu = ide_run_files(&[
        ("h.lz80n", &hires),
        ("s.lz80n", &shooter),
        ("t.txt", b"one\ntwo\n"),
        ("c.lz80n", &christmas),
        ("ide.ses", ses),
        ("ide.key", &keys),
    ]);
    let status = ide_row(&cpu, STATUS);
    assert!(!status.contains("too many") && !status.contains("not loaded"), "status: {status}");
    let mut want = b"x".to_vec();
    want.extend(&christmas);
    assert_eq!(ide_file(&cpu, "c.lz80n"), String::from_utf8_lossy(&want), "status: {status}");
}

/// A file with more lines than the IDE takes is loaded in part, and then
/// neither saved (it would lose the rest) nor compiled.
#[test]
fn selfhost_ide_cut_file_not_saved() {
    let mut text = String::new();
    for i in 0..2100 {
        text.push_str(&format!("-- line {i}\n"));
    }
    let keys = [b'x', XK | b's'];
    let cpu = ide_run_files(&[("big.lz80n", text.as_bytes()), ("ide.ses", b"big.lz80n\n0\n0\n0\n0\n"), ("ide.key", &keys)]);
    assert_eq!(ide_file(&cpu, "big.lz80n"), text, "the file was overwritten");
    let status = ide_row(&cpu, STATUS);
    assert!(status.contains("not loaded whole"), "status: {status}");
    let keys = [XK | b'b'];
    let cpu = ide_run_files(&[("big.lz80n", text.as_bytes()), ("ide.ses", b"big.lz80n\n0\n0\n0\n0\n"), ("ide.key", &keys)]);
    assert!(!cpu.mos.files.contains_key("in.lz80n"), "compiled");
    assert!(ide_row(&cpu, STATUS).contains("not loaded whole"), "status: {}", ide_row(&cpu, STATUS));
}

/// Lines that grow over the 64-byte chunks and shrink again (backspace).
#[test]
fn selfhost_ide_long_lines_chunks() {
    let mut keys: Vec<u8> = vec![];
    for i in 0..200u32 {
        keys.push(b'a' + (i % 26) as u8);
    }
    keys.extend([K_BS; 70]);
    keys.push(K_DOWN);
    for _ in 0..130 {
        keys.push(b'z');
    }
    keys.extend([XK | b's']);
    let cpu = ide_run_files(&[("p.txt", b"one\ntwo\nthree\n"), ("ide.ses", b"p.txt\n0\n0\n0\n0\n"), ("ide.key", &keys)]);
    let first: String = (0..130u32).map(|i| (b'a' + (i % 26) as u8) as char).collect();
    let want = format!("{first}one\ntwo{}\nthree\n", "z".repeat(130));
    assert_eq!(ide_file(&cpu, "p.txt"), want, "status: {}", ide_row(&cpu, STATUS));
}

#[test]
#[ignore]
fn speed_of_completion() {
    let help: Vec<(String, String)> = crate::ide_help().into_iter().map(|(n, t)| (format!("lib/help/{n}"), t)).collect();
    let names = &help.iter().find(|h| h.0.ends_with("names.txt")).unwrap().1;
    for (n, times) in [("shooter", 1usize), ("shooter x 3", 3)] {
        let src = include_str!("../../examples/shooter.lz80n").replace('\r', "").repeat(times) + "\n\n";
        let files = [("p.lz80n", src.as_bytes()), ("lib/help/names.txt", names.as_bytes()), ("ide.ses", b"p.lz80n\n0\n0\n0\n0\n" as &[u8])];
        let t = |keys: &[u8]| ide_run(&files, keys).cycles as f64 / 18_432_000.0;
        let (a, b, c) = (t(&[XK | K_DOWN, b's']), t(&[XK | K_DOWN, b's', XK | b' ']), t(&[XK | K_DOWN, b's', XK | b' ', K_BRK, XK | b' ']));
        println!("{n}: {} lines, first {:.2} s, then {:.2} s", src.lines().count(), b - a, c - b);
    }
}
