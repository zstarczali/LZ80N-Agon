//! The IDE's language help as files of one topic each (`lib/help/` of the
//! export), so that the IDE has only the topic on the screen in memory.
//!
//! * `00.txt` the contents: a line `\x17NN title` opens the topic NN.
//! * `01.txt` ... the language reference (`docs/help/*.md`), then the manual,
//!   a file for each chapter, with consecutive numbers.
//! * `99.txt` every word of the reference with what it does, A to Z.
//! * `names.txt` every name with its signature, for the IDE's code completion
//!   (see selfhost/complete.lz80n).
//! * `words.txt` a line `word NN LLLL` for each word: the topic and the line
//!   (from 0) that describe it, for the help of the word under the cursor.
//!
//! In the reference a `### ` heading names the words it describes in code
//! spans, and so do the constants in the first column of the tables.
//! `See also:` lines become one line for each word.

use crate::helptext::{ascii, help_text, inline, CHAPTER, CODE_OFF, CODE_ON, SECTION, TABLE_HEAD, TABLE_ROW, WIDTH};

/// The IDE's limits for a topic (HT_N, HL_N and the 8-bit length of a line
/// in ide.lz80n).
pub const MAX_TEXT: usize = 24576;
pub const MAX_LINES: usize = 600;
#[cfg(test)]
pub const MAX_LINE: usize = 250;

/// A contents line: the number of a topic, then the text.
const LINK: char = '\x17';
/// The place of a `See also:` line until all words are known.
const SEE: char = '\x18';

const REFERENCE: [&str; 23] = [
    include_str!("../../docs/help/01-source.md"),
    include_str!("../../docs/help/02-types.md"),
    include_str!("../../docs/help/03-variables.md"),
    include_str!("../../docs/help/04-operators.md"),
    include_str!("../../docs/help/05-control.md"),
    include_str!("../../docs/help/06-functions.md"),
    include_str!("../../docs/help/07-structs.md"),
    include_str!("../../docs/help/08-strings.md"),
    include_str!("../../docs/help/09-math.md"),
    include_str!("../../docs/help/10-text.md"),
    include_str!("../../docs/help/11-input.md"),
    include_str!("../../docs/help/12-time.md"),
    include_str!("../../docs/help/13-drawing.md"),
    include_str!("../../docs/help/14-pictures.md"),
    include_str!("../../docs/help/15-sprites.md"),
    include_str!("../../docs/help/16-palettes.md"),
    include_str!("../../docs/help/17-sound.md"),
    include_str!("../../docs/help/18-music.md"),
    include_str!("../../docs/help/19-interrupts.md"),
    include_str!("../../docs/help/20-memory.md"),
    include_str!("../../docs/help/21-files.md"),
    include_str!("../../docs/help/22-errors.md"),
    include_str!("../../docs/help/23-recipes.md"),
];

/// A word of the reference.
struct Word {
    name: String,
    /// how it is written: `at(row, col)`
    signature: String,
    summary: String,
    topic: usize,
    line: usize,
}

struct Topic {
    title: String,
    lines: Vec<String>,
}

/// The parts of a text that start with a line `mark...` (and what is before
/// the first one); lines in code blocks do not count.
fn split_at(md: &str, mark: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut code = false;
    for l in md.lines() {
        if l.trim_start().starts_with("```") {
            code = !code;
        }
        if !code && l.starts_with(mark) {
            parts.push(String::new());
        }
        let p = parts.last_mut().unwrap();
        p.push_str(l);
        p.push('\n');
    }
    parts
}

/// The code spans of a line.
fn spans(l: &str) -> Vec<&str> {
    l.split('`').skip(1).step_by(2).collect()
}

/// The name a code span starts with.
fn name_of(span: &str) -> &str {
    let n = span.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(span.len());
    if span.starts_with(|c: char| c.is_ascii_digit()) { "" } else { &span[..n] }
}

/// Plain text, without the marks of code.
fn plain(md: &str) -> String {
    inline(&ascii(md)).replace([CODE_ON, CODE_OFF], "")
}

/// The first sentence of the first paragraph after the heading.
fn summary(part: &str) -> String {
    let para: Vec<&str> = part.lines().skip(1).skip_while(|l| l.trim().is_empty()).take_while(|l| !l.trim().is_empty()).collect();
    let text = plain(&para.join(" "));
    match text.find(". ") {
        Some(i) => text[..i].to_string(),
        None => text.trim_end_matches(['.', ':']).to_string(),
    }
}

/// `text` in at most `w` columns.
fn cut(text: &str, w: usize) -> String {
    if text.len() <= w {
        return text.to_string();
    }
    let t = &text[..w.saturating_sub(3)];
    format!("{}...", &t[..t.rfind(' ').unwrap_or(t.len())])
}

/// The line that shows a word: ENTER on it opens its help.
fn word_line(w: &Word, indent: &str) -> String {
    let used = indent.len() + w.signature.len() + 2;
    if used + 12 > WIDTH {
        return format!("{indent}{CODE_ON}{}{CODE_OFF}", w.signature);
    }
    format!("{indent}{CODE_ON}{}{CODE_OFF}  {}", w.signature, cut(&w.summary, WIDTH - used))
}

/// A page of the reference: its text, its words into `words`.
fn reference_topic(md: &str, number: usize, words: &mut Vec<Word>) -> Topic {
    let title = plain(md.lines().next().unwrap().trim_start_matches("## "));
    let mut lines: Vec<String> = vec![];
    for part in split_at(md, "### ") {
        let src: String = part
            .lines()
            .map(|l| match l.strip_prefix("See also: ") {
                Some(list) => format!("{SEE}{}\n", spans(list).join(",")),
                None => format!("{l}\n"),
            })
            .collect();
        let start = lines.len();
        lines.extend(help_text(&src).lines().map(String::from));
        let mut add = |name: &str, signature: String, summary: String, line: usize| {
            if !name.is_empty() && !words.iter().any(|w| w.name == name) {
                words.push(Word { name: name.into(), signature, summary, topic: number, line });
            }
        };
        let head = part.lines().next().unwrap_or("");
        if head.starts_with("### ") {
            for s in spans(head) {
                add(name_of(s), s.to_string(), summary(&part), start);
            }
        }
        // constants: in the first cell of a table's row
        for row in part.lines().filter(|l| l.starts_with("| `")) {
            let cells: Vec<&str> = row.split('|').collect();
            for s in spans(cells[1]) {
                let name = name_of(s);
                if name.len() > 2 && name == s && name.starts_with(|c: char| c.is_ascii_uppercase()) && name == name.to_uppercase() {
                    let mark = format!("{CODE_ON}{name}{CODE_OFF}");
                    let at = (start..lines.len()).find(|&i| lines[i].starts_with([TABLE_HEAD, TABLE_ROW]) && lines[i].contains(&mark));
                    let line = at.unwrap_or_else(|| panic!("{name} is not in the table"));
                    add(name, name.to_string(), plain(cells[2].trim()), line);
                }
            }
        }
        if lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(String::new());
        }
    }
    Topic { title, lines }
}

/// The chapters of the manual; one that is too long for the IDE is divided
/// at its sections.
fn manual_topics(md: &str) -> Vec<Topic> {
    let size = |l: &[String]| l.iter().map(|l| l.len()).sum::<usize>();
    let mut out: Vec<Topic> = vec![];
    for chapter in split_at(md, "## ").iter().skip(1) {
        let title = plain(chapter.lines().next().unwrap().trim_start_matches("## "));
        if title == "Contents" {
            continue;
        }
        let mut topic = Topic { title, lines: vec![] };
        for part in split_at(chapter, "### ") {
            let lines: Vec<String> = help_text(&part).lines().map(String::from).collect();
            if !topic.lines.is_empty() && (topic.lines.len() + lines.len() > MAX_LINES || size(&topic.lines) + size(&lines) > MAX_TEXT) {
                out.push(topic);
                topic = Topic { title: plain(part.lines().next().unwrap().trim_start_matches("### ")), lines: vec![] };
            }
            topic.lines.extend(lines);
        }
        out.push(topic);
    }
    out
}

/// The names the IDE finishes: `f` and the signature of a function, `c` a
/// constant, `k` another word; then what a hardware sprite has, as a struct
/// (lines with `x`).
fn names_file(words: &[Word]) -> String {
    let mut list: Vec<String> = words
        .iter()
        // (what stands behind the point of a sprite is no name of its own)
        .filter(|w| w.name.len() > 1 && !SPRITE.contains(&format!("function {}(", w.name)))
        .map(|w| {
            let sig = ascii(&w.signature);
            if sig[w.name.len()..].starts_with('(') {
                format!("f{sig}")
            } else if w.name == w.name.to_uppercase() {
                format!("c{}", w.name)
            } else {
                format!("k{}", w.name)
            }
        })
        .collect();
    list.sort_by_key(|l| l[1..].to_lowercase());
    list.extend(SPRITE.lines().map(|l| format!("x{l}")));
    list.join("\n") + "\n"
}

const SPRITE: &str = "struct Sprite
    word x, y
    byte pattern, palette, scale, id, cols, rows
    bool mirror_x, mirror_y, rotate, visible
    function position(x, y)
    function show(pattern)
    function hide()
    function update()
    function compose(cols, rows)
    function attach(dx, dy, pattern)
    function overlaps(other) -> bool
end";

/// The files of `lib/help/`: (name, text). `manual` is the manual without
/// what is about the PC.
pub fn help_files(manual: &str) -> Vec<(String, String)> {
    let mut words: Vec<Word> = vec![];
    let mut topics: Vec<Topic> = vec![];
    for md in REFERENCE {
        let t = reference_topic(md, topics.len() + 1, &mut words);
        topics.push(t);
    }
    let nref = topics.len();
    topics.extend(manual_topics(manual));
    assert!(topics.len() < 99, "too many topics");

    // the See also lines (they grow: the words below them move down)
    for (t, topic) in topics.iter_mut().enumerate().take(nref) {
        let mut i = 0;
        while i < topic.lines.len() {
            let Some(list) = topic.lines[i].strip_prefix(SEE).map(str::to_string) else {
                i += 1;
                continue;
            };
            let mut new = vec![format!("{SECTION}See also")];
            for s in list.split(',') {
                let w = words.iter().find(|w| w.name == s).unwrap_or_else(|| panic!("See also {s} in \"{}\"", topic.title));
                new.push(word_line(w, "  "));
            }
            let grown = new.len() - 1;
            topic.lines.splice(i..=i, new);
            for w in words.iter_mut().filter(|w| w.topic == t + 1 && w.line > i) {
                w.line += grown;
            }
            i += grown + 1;
        }
    }

    let mut contents = vec![
        format!("{CHAPTER}LZ80N LANGUAGE HELP"),
        String::new(),
        "Move with the cursor keys; ENTER opens the topic under the cursor.".to_string(),
        "F finds a text in all topics, I shows the index of all words.".to_string(),
        String::new(),
        format!("{LINK}99Index: every function, keyword and constant, A to Z"),
        String::new(),
        format!("{SECTION}Language reference"),
    ];
    for (i, t) in topics.iter().enumerate() {
        if i == nref {
            contents.push(String::new());
            contents.push(format!("{SECTION}The manual"));
        }
        contents.push(format!("{LINK}{:02}{}", i + 1, t.title));
    }

    let mut list: Vec<String> = words.iter().map(|w| format!("{} {:02} {:04}", w.name, w.topic, w.line)).collect();
    list.push(String::new());
    let names = names_file(&words);
    // the keys have a table of their own
    words.retain(|w| !w.name.starts_with("KEY_"));
    words.sort_by_key(|w| (w.name.to_lowercase(), w.name.clone()));
    let mut index = vec![format!("{CHAPTER}INDEX"), String::new()];
    index.extend(words.iter().map(|w| word_line(w, "")));

    let text = |lines: &[String]| format!("{}\n", lines.join("\n").trim_end());
    let mut out = vec![("00.txt".to_string(), text(&contents))];
    for (i, t) in topics.iter().enumerate() {
        out.push((format!("{:02}.txt", i + 1), text(&t.lines)));
    }
    out.push(("99.txt".to_string(), text(&index)));
    out.push(("names.txt".to_string(), names));
    out.push(("words.txt".to_string(), list.join("\n")));
    out
}

/// The code blocks of the reference: (page, number of the block, program).
#[cfg(test)]
pub fn examples() -> Vec<(String, usize, String)> {
    let mut out = vec![];
    for md in REFERENCE {
        let title = md.lines().next().unwrap().to_string();
        let mut n = 0;
        let mut code: Option<String> = None;
        for l in md.lines() {
            match &mut code {
                None if l == "```lua" => code = Some(String::new()),
                Some(c) if l == "```" => {
                    n += 1;
                    out.push((title.clone(), n, std::mem::take(c)));
                    code = None;
                }
                Some(c) => {
                    c.push_str(l);
                    c.push('\n');
                }
                _ => {}
            }
        }
    }
    out
}

/// What an example says it prints (`--> text`), a line for each.
#[cfg(test)]
pub fn example_output(src: &str) -> Option<String> {
    let want: Vec<&str> = src.lines().filter_map(|l| l.split_once("--> ")).map(|(_, w)| w.trim()).collect();
    if want.is_empty() { None } else { Some(want.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every topic fits into the IDE, and has only characters it can show.
    pub fn check(files: &[(String, String)]) {
        for (name, text) in files {
            assert!(text.is_ascii(), "{name}");
            if name == "words.txt" || name == "names.txt" {
                continue;
            }
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines.len() <= MAX_LINES, "{name}: {} lines", lines.len());
            assert!(text.len() <= MAX_TEXT, "{name}: {} bytes", text.len());
            for l in lines {
                assert!(l.len() <= MAX_LINE, "{name}: {l}");
                let l = l.strip_prefix(|c: char| ('\x11'..='\x17').contains(&c)).unwrap_or(l);
                assert!(crate::helptext::width(l) <= WIDTH + 2, "{name}: {l}");
                assert!(!l.contains(|c: char| c < ' ' && c != CODE_ON && c != CODE_OFF), "{name}: {l:?}");
            }
        }
    }

    #[test]
    fn help_files_for_the_ide() {
        let files = crate::ide_help();
        check(&files);
        let text = |n: &str| &files.iter().find(|f| f.0 == n).unwrap_or_else(|| panic!("no {n}")).1;
        // the numbers have no gaps
        for i in 0..files.len() - 3 {
            text(&format!("{i:02}.txt"));
        }
        // the contents name every topic
        assert_eq!(text("00.txt").lines().filter(|l| l.starts_with(LINK)).count(), files.len() - 3);
        assert!(text("00.txt").contains("9. Strings"));
        // every word's line describes it
        for l in text("words.txt").lines() {
            let f: Vec<&str> = l.split(' ').collect();
            let line = text(&format!("{}.txt", f[1])).lines().nth(f[2].parse().unwrap()).unwrap();
            assert!(line.starts_with([SECTION, TABLE_HEAD, TABLE_ROW]), "{l}: {line}");
            assert!(line.contains(&format!("{CODE_ON}{}", f[0])), "{l}: {line}");
        }
        assert!(text("99.txt").contains("\x01at(row, col)\x02  Sets where"), "{}", text("99.txt"));
    }

    /// All the names the VS Code extension knows are in the help.
    #[test]
    fn help_has_every_word() {
        let files = crate::ide_help();
        let words: Vec<&str> = files.last().unwrap().1.lines().map(|l| l.split(' ').next().unwrap()).collect();
        let js = include_str!("../../editors/vscode/builtins.js");
        let mut names: Vec<String> = vec![];
        let mut keywords = false;
        for l in js.lines() {
            keywords = (keywords || l.starts_with("const KEYWORDS")) && !l.starts_with(']');
            if keywords {
                names.extend(l.split('\'').skip(1).step_by(2).map(String::from));
            } else if let Some((n, _)) = l.strip_prefix("  ").and_then(|l| l.split_once(": ")) {
                if !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    names.push(n.to_string());
                }
            } else if let Some((n, _)) = l.strip_prefix("CONSTANTS.").and_then(|l| l.split_once(" = ")) {
                names.push(n.to_string());
            }
        }
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".chars() {
            names.push(format!("KEY_{c}"));
        }
        assert!(names.len() > 150, "{}", names.len());
        let missing: Vec<&String> = names.iter().filter(|n| !words.contains(&n.as_str())).collect();
        assert!(missing.is_empty(), "not in docs/help: {missing:?}");
    }
}
