//! An Agon Light / Console8 for the tests: an eZ80 interpreter in ADL mode,
//! the MOS API calls the runtime uses (files in memory, system variables,
//! interrupt and keyboard vectors) and a VDP that keeps the text screen
//! (characters and colours of every cell) and the VDU stream.
//!
//! The programs run as MOS runs them: loaded at $040000, called in ADL mode
//! with MB = 0; `ret` to MOS (or `rst.lis $08` with mos_... ) are handled
//! here. Not cycle accurate: a cycle per byte fetched or moved, a frame
//! (VBLANK, sysvar_time += 2) every `FRAME_CYCLES`.
//!
//! eZ80 behaviour (as on the Agon emulator the programs are tried on):
//! a 16-bit (`.S`) register write clears the register's upper byte;
//! `ex de,hl`, `push`/`pop`, `ex (sp),hl` work on whole 24-bit registers in
//! ADL mode.

use std::collections::HashMap;

const SF: u8 = 0x80;
const ZF: u8 = 0x40;
const HF: u8 = 0x10;
const PF: u8 = 0x04;
const NF: u8 = 0x02;
const CF: u8 = 0x01;

fn parity(v: u8) -> bool {
    v.count_ones() % 2 == 0
}
fn sz(v: u8) -> u8 {
    (if v == 0 { ZF } else { 0 }) | (v & SF)
}
fn szp(v: u8) -> u8 {
    sz(v) | if parity(v) { PF } else { 0 }
}

/// Where MOS's things are in the emulated machine (MOS RAM, $0B0000..).
pub const SYSVARS: u32 = 0x0B0100;
pub const KBMAP: u32 = 0x0B0200;
const FIL_BASE: u32 = 0x0B1000; // FatFs FIL of handle h at FIL_BASE + h * 64
const MOS_STACK: u32 = 0x0BF000;
/// `ret` from the program lands here (the program ended).
pub const MOS_EXIT: u32 = 0x000100;
/// MOS's own VBLANK handler (what mos_setintvector returns first).
const MOS_VBLANK: u32 = 0x000110;
/// Where the keyboard handler returns to (MOS's keyboard interrupt).
const MOS_KBRET: u32 = 0x000120;
/// The key event packet given to the keyboard handler (DE).
const KB_PACKET: u32 = 0x0B0300;
/// The program starts here.
pub const LOAD_ADDR: u32 = 0x040000;
/// A frame: 18.432 MHz / 60.
pub const FRAME_CYCLES: u64 = 307_200;
/// The GPIO VBLANK vector of mos_setintvector.
const VBLANK_VECTOR: u8 = 0x32;

/// A file open through MOS.
struct OpenFile {
    path: String,
    pos: usize,
    write: bool,
}

/// MOS: the SD card (files in memory), the open files, the vectors.
#[derive(Default)]
pub struct Mos {
    /// The files by path ("dir/name", without a leading slash).
    pub files: HashMap<String, Vec<u8>>,
    /// The current directory ("" = the root).
    pub cwd: String,
    /// Folders made with mos_mkdir (the others are in the files' paths).
    pub made: std::collections::BTreeSet<String>,
    open: HashMap<u8, OpenFile>,
    /// Directory listings in progress, by the address of their DIR.
    dirs: HashMap<u32, (Vec<(String, bool, usize)>, usize)>,
    pub vblank_handler: Option<u32>,
    pub kb_handler: Option<u32>,
    /// MOS commands (mos_oscli) run, in order.
    pub commands: Vec<String>,
}

impl Mos {
    pub fn with_files(files: &[(&str, &[u8])]) -> Self {
        Mos { files: files.iter().map(|(n, d)| (n.to_string(), d.to_vec())).collect(), ..Default::default() }
    }

    /// The full path of `name` (relative to the current directory, or from
    /// the root with a leading `/`), with `.` and `..` resolved.
    fn path(&self, name: &str) -> String {
        let mut parts: Vec<String> = if name.starts_with('/') || self.cwd.is_empty() {
            vec![]
        } else {
            self.cwd.split('/').map(String::from).collect()
        };
        for p in name.split('/') {
            match p {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(p.to_string()),
            }
        }
        parts.join("/")
    }

    /// The stored path of a file (FAT: letters without case).
    fn find(&self, path: &str) -> Option<String> {
        if self.files.contains_key(path) {
            return Some(path.to_string());
        }
        let lo = path.to_ascii_lowercase();
        self.files.keys().find(|k| k.to_ascii_lowercase() == lo).cloned()
    }

    /// The folder of a file that is gone stays, also when it is empty now.
    fn keep_folder(&mut self, file: &str) {
        if let Some((d, _)) = file.rsplit_once('/') {
            self.made.insert(d.to_string());
        }
    }

    fn is_dir(&self, path: &str) -> bool {
        if path.is_empty() {
            return true;
        }
        let lo = path.to_ascii_lowercase() + "/";
        self.files.keys().chain(&self.made).any(|k| (k.to_ascii_lowercase() + "/").starts_with(&lo))
            && !self.files.keys().any(|k| k.to_ascii_lowercase() + "/" == lo)
    }

    pub fn open_handles(&self) -> usize {
        self.open.len()
    }
}

/// The VDP: the text screen and what was sent to it.
pub struct Vdp {
    /// Every byte sent (VDU stream).
    pub stream: Vec<u8>,
    pub mode: u8,
    pub cols: usize,
    pub rows: usize,
    pub width: u16,
    pub height: u16,
    pub colours: u8,
    /// Characters, foreground and background colour of each cell.
    pub chars: Vec<u8>,
    pub fg_at: Vec<u8>,
    pub bg_at: Vec<u8>,
    pub fg: u8,
    pub bg: u8,
    pub cx: usize,
    pub cy: usize,
    /// The text viewport: left, top, right, bottom (inclusive).
    pub vp: (usize, usize, usize, usize),
    pub cursor_on: bool,
    /// VDU 23,16 flags (bit 0: no scroll at the bottom right ... ).
    pub cursor_flags: u8,
    /// The command being collected.
    cmd: Vec<u8>,
    /// Logical (0) or screen (1) coordinates (VDU 23,0,$C0).
    pub logical: u8,
    /// Sprite / bitmap / buffer commands seen (23,27,... and 23,0,$A0 ...).
    pub gfx_commands: usize,
    /// Buffer swaps (VDU 23,0,$C3).
    pub swaps: usize,
    /// VDU commands run (sent or from a buffer; a character is one): what
    /// the VDP's time goes on.
    pub runs: usize,
    /// ... by kind: (first byte, and for VDU 23 the next two; 32 = a character)
    pub run_kinds: std::collections::BTreeMap<(u8, u8, u8), usize>,
    /// The pixels (colour indexes): [shown, drawn] (one buffer unless the
    /// mode is double-buffered, then `fb[draw]` is the one drawn into).
    pub fb: [Vec<u8>; 2],
    pub draw: usize,
    pub gfg: u8,
    pub gbg: u8,
    /// Graphics origin (VDU 29) and viewport (VDU 24: left, top, right, bottom).
    pub origin: (i32, i32),
    pub gvp: (i32, i32, i32, i32),
    /// The last two points visited (PLOT): [older, last].
    last: [(i32, i32); 2],
    /// Buffers (VDU 23,0,&A0) and bitmaps made from them.
    pub buffers: HashMap<u16, Vec<u8>>,
    /// Fonts (VDU 23,0,&95) made from buffers: letter width and height.
    pub fonts: HashMap<u16, (usize, usize)>,
    /// Buffers called at every VSYNC (VDU 23,0,&A0,id;&50,0;), and a VSYNC
    /// that came while a command was being received (the VDP looks between
    /// two commands).
    pub vsync_calls: std::collections::BTreeSet<u16>,
    pub vsync_due: bool,
    pub bitmaps: HashMap<u16, (usize, usize, Vec<u8>)>,
    cur_bitmap: u16,
    /// The colour the last VDU 23,0,&84 read.
    point_value: u8,
    /// Audio commands (VDU 23,0,&85: channel, command, arguments), with
    /// the frame they were sent in.
    pub audio: Vec<(u32, Vec<u8>)>,
    pub frame: u32,
}

/// What a VDU command asks the MOS to update (the VDP's answers).
enum Answer {
    Cursor,
    Mode,
    Pixel,
    Poll,
}

impl Vdp {
    fn new() -> Self {
        let mut v = Vdp {
            stream: vec![],
            mode: 0,
            cols: 80,
            rows: 60,
            width: 640,
            height: 480,
            colours: 16,
            chars: vec![],
            fg_at: vec![],
            bg_at: vec![],
            fg: 15,
            bg: 0,
            cx: 0,
            cy: 0,
            vp: (0, 0, 79, 59),
            cursor_on: true,
            cursor_flags: 0,
            cmd: vec![],
            logical: 0,
            gfx_commands: 0,
            swaps: 0,
            runs: 0,
            run_kinds: Default::default(),
            fb: [vec![], vec![]],
            draw: 0,
            gfg: 15,
            gbg: 0,
            origin: (0, 0),
            gvp: (0, 0, 0, 0),
            last: [(0, 0); 2],
            buffers: HashMap::new(),
            fonts: HashMap::new(),
            vsync_calls: Default::default(),
            vsync_due: false,
            bitmaps: HashMap::new(),
            cur_bitmap: 0,
            point_value: 0,
            audio: vec![],
            frame: 0,
        };
        v.set_mode(0);
        v
    }

    /// The text cells for letters of w x h pixels (what was on the screen is
    /// forgotten: a program clears it after a font change).
    fn text_grid(&mut self, w: usize, h: usize) {
        self.cols = self.width as usize / w;
        self.rows = self.height as usize / h;
        self.chars = vec![b' '; self.cols * self.rows];
        self.fg_at = vec![15; self.cols * self.rows];
        self.bg_at = vec![0; self.cols * self.rows];
        self.vp = (0, 0, self.cols - 1, self.rows - 1);
        self.cx = 0;
        self.cy = 0;
    }

    fn set_mode(&mut self, m: u8) {
        let (w, h, c): (u16, u16, u8) = match m & 0x7F {
            0 => (640, 480, 16),
            1 => (640, 480, 4),
            2 => (640, 480, 2),
            3 => (640, 240, 64),
            4 => (640, 240, 16),
            5 => (640, 240, 4),
            6 => (640, 240, 2),
            8 => (320, 240, 64),
            9 => (320, 240, 16),
            10 => (320, 240, 4),
            11 => (320, 240, 2),
            12 => (320, 200, 64),
            13 => (320, 200, 16),
            14 => (320, 200, 4),
            15 => (320, 200, 2),
            16 => (800, 600, 4),
            17 => (800, 600, 2),
            18 => (1024, 768, 2),
            20 => (512, 384, 64),
            21 => (512, 384, 16),
            22 => (512, 384, 4),
            23 => (512, 384, 2),
            _ => (640, 480, 16),
        };
        self.mode = m;
        self.width = w;
        self.height = h;
        self.colours = c;
        self.text_grid(8, 8);
        self.fg = if c >= 16 { 15 } else { c - 1 };
        self.bg = 0;
        let n = w as usize * h as usize;
        self.fb = [vec![0; n], vec![0; n]];
        self.draw = if m >= 128 { 1 } else { 0 };
        self.gfg = self.fg;
        self.gbg = 0;
        self.origin = (0, 0);
        self.gvp = (0, 0, w as i32 - 1, h as i32 - 1);
        self.logical = 1;
    }

    /// The colour of the pixel at (x, y) (screen coordinates) of the buffer drawn into.
    pub fn pixel(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        self.fb[self.draw][y as usize * self.width as usize + x as usize]
    }

    /// The shown screen's pixel.
    pub fn shown_pixel(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        self.fb[0][y as usize * self.width as usize + x as usize]
    }

    /// A pixel (origin-relative coordinates), clipped to the graphics viewport.
    fn set_px(&mut self, x: i32, y: i32, c: u8) {
        let (x, y) = (x + self.origin.0, y + self.origin.1);
        let (l, t, r, b) = self.gvp;
        if x < l || x > r || y < t || y > b || x >= self.width as i32 || y >= self.height as i32 || x < 0 || y < 0 {
            return;
        }
        let w = self.width as usize;
        self.fb[self.draw][y as usize * w + x as usize] = c;
    }

    fn hspan(&mut self, x0: i32, x1: i32, y: i32, c: u8) {
        for x in x0.min(x1)..=x0.max(x1) {
            self.set_px(x, y, c);
        }
    }

    fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), c: u8) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.set_px(x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn circle(&mut self, (cx, cy): (i32, i32), r: i32, c: u8, fill: bool) {
        let (mut x, mut y, mut d) = (r, 0, 1 - r);
        while x >= y {
            if fill {
                self.hspan(cx - x, cx + x, cy + y, c);
                self.hspan(cx - x, cx + x, cy - y, c);
                self.hspan(cx - y, cx + y, cy + x, c);
                self.hspan(cx - y, cx + y, cy - x, c);
            } else {
                for (px, py) in [(x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)] {
                    self.set_px(cx + px, cy + py, c);
                }
            }
            y += 1;
            if d < 0 {
                d += 2 * y + 1;
            } else {
                x -= 1;
                d += 2 * (y - x) + 1;
            }
        }
    }

    fn triangle(&mut self, p: [(i32, i32); 3], c: u8) {
        let mut p = p;
        p.sort_by_key(|q| q.1);
        let [(x0, y0), (x1, y1), (x2, y2)] = p;
        let edge = |xa: i32, ya: i32, xb: i32, yb: i32, y: i32| -> i32 {
            if yb == ya {
                xa
            } else {
                xa + ((xb - xa) * (y - ya) * 2 + (yb - ya)).div_euclid(2 * (yb - ya))
            }
        };
        for y in y0..=y2 {
            let xa = edge(x0, y0, x2, y2, y);
            let xb = if y < y1 || (y == y1 && y1 == y0) {
                if y1 == y0 { x1 } else { edge(x0, y0, x1, y1, y) }
            } else {
                edge(x1, y1, x2, y2, y)
            };
            self.hspan(xa, xb, y, c);
        }
        // the corners themselves
        for (x, y) in p {
            self.set_px(x, y, c);
        }
    }

    /// PLOT k, x, y
    fn plot(&mut self, k: u8, x: i32, y: i32) {
        let p = if k & 4 != 0 { (x, y) } else { (self.last[1].0 + x, self.last[1].1 + y) };
        let col = match k & 3 {
            1 => Some(self.gfg),
            2 => None, // (inverse: not used)
            3 => Some(self.gbg),
            _ => None,
        };
        let last = self.last[1];
        match (k & 0xF8, col) {
            (0x00, Some(c)) => self.line(last, p, c),
            (0x40, Some(c)) => self.set_px(p.0, p.1, c),
            (0x50, Some(c)) => self.triangle([self.last[0], last, p], c),
            (0x60, Some(c)) => {
                for y in last.1.min(p.1)..=last.1.max(p.1) {
                    self.hspan(last.0, p.0, y, c);
                }
            }
            (0x90, Some(c)) | (0x98, Some(c)) => {
                let (dx, dy) = ((p.0 - last.0) as f64, (p.1 - last.1) as f64);
                let r = (dx * dx + dy * dy).sqrt().round() as i32;
                self.circle(last, r, c, k & 0xF8 == 0x98);
                // (the centre stays the last point)
                self.last = [last, last];
                return;
            }
            (0xE8, _) => self.bitmap(p),
            _ => {}
        }
        self.last = [last, p];
    }

    /// The selected bitmap (RGBA2222) drawn with its top left at p.
    fn bitmap(&mut self, p: (i32, i32)) {
        let Some((w, h, px)) = self.bitmaps.get(&self.cur_bitmap).cloned() else { return };
        for y in 0..h {
            for x in 0..w {
                let v = px[y * w + x];
                if v & 0xC0 != 0 {
                    self.set_px(p.0 + x as i32, p.1 + y as i32, v & 0x3F);
                }
            }
        }
    }

    /// Move the graphics viewport's pixels (dir 0 right, 1 left, 2 down, 3 up).
    fn gscroll(&mut self, dir: u8, n: i32) {
        let (l, t, r, b) = self.gvp;
        let (l, t) = (l.max(0), t.max(0));
        let (r, b) = (r.min(self.width as i32 - 1), b.min(self.height as i32 - 1));
        let (dx, dy) = match dir {
            0 => (n, 0),
            1 => (-n, 0),
            2 => (0, n),
            _ => (0, -n),
        };
        let w = self.width as usize;
        let old = self.fb[self.draw].clone();
        for y in t..=b {
            for x in l..=r {
                let (sx, sy) = (x - dx, y - dy);
                let c = if sx < l || sx > r || sy < t || sy > b { self.bg } else { old[sy as usize * w + sx as usize] };
                self.fb[self.draw][y as usize * w + x as usize] = c;
            }
        }
    }

    fn clg(&mut self) {
        let (l, t, r, b) = self.gvp;
        let c = self.gbg;
        let w = self.width as usize;
        for y in t.max(0)..=b.min(self.height as i32 - 1) {
            for x in l.max(0)..=r.min(self.width as i32 - 1) {
                self.fb[self.draw][y as usize * w + x as usize] = c;
            }
        }
    }

    /// Row r of the screen as text (trailing spaces kept).
    pub fn row(&self, r: usize) -> String {
        self.chars[r * self.cols..(r + 1) * self.cols].iter().map(|&c| c as char).collect()
    }

    /// The screen as text, one line per row, trailing spaces removed.
    pub fn text(&self) -> String {
        (0..self.rows).map(|r| self.row(r).trim_end().to_string()).collect::<Vec<_>>().join("\n")
    }

    fn cell(&mut self, x: usize, y: usize, ch: u8) {
        if x < self.cols && y < self.rows {
            let i = y * self.cols + x;
            self.chars[i] = ch;
            self.fg_at[i] = self.fg;
            self.bg_at[i] = self.bg;
        }
    }

    fn clear_rect(&mut self, l: usize, t: usize, r: usize, b: usize) {
        for y in t..=b.min(self.rows - 1) {
            for x in l..=r.min(self.cols - 1) {
                self.cell(x, y, b' ');
            }
        }
    }

    /// The text viewport up (dir 3) or down (dir 2), n character rows
    fn scroll(&mut self, up: bool, n: usize) {
        let (l, t, r, b) = self.vp;
        for _ in 0..n {
            if up {
                for y in t..b {
                    for x in l..=r {
                        let (s, d) = ((y + 1) * self.cols + x, y * self.cols + x);
                        self.chars[d] = self.chars[s];
                        self.fg_at[d] = self.fg_at[s];
                        self.bg_at[d] = self.bg_at[s];
                    }
                }
                self.clear_rect(l, b, r, b);
            } else {
                for y in (t + 1..=b).rev() {
                    for x in l..=r {
                        let (s, d) = ((y - 1) * self.cols + x, y * self.cols + x);
                        self.chars[d] = self.chars[s];
                        self.fg_at[d] = self.fg_at[s];
                        self.bg_at[d] = self.bg_at[s];
                    }
                }
                self.clear_rect(l, t, r, t);
            }
        }
    }

    fn newline(&mut self) {
        if self.cy >= self.vp.3 {
            self.scroll(true, 1);
            self.cy = self.vp.3;
        } else {
            self.cy += 1;
        }
    }

    fn print(&mut self, ch: u8) {
        if self.cx > self.vp.2 {
            self.cx = self.vp.0;
            self.newline();
        }
        self.cell(self.cx, self.cy, ch);
        self.cx += 1;
        // (VDU 23,16: bit 0 set = no new line after the last column)
        if self.cx > self.vp.2 && self.cursor_flags & 1 != 0 {
            self.cx = self.vp.2;
        }
    }

    /// The length of the command in `cmd` (its first bytes are there), or
    /// None while more bytes are needed to know it.
    fn needed(&self) -> Result<Option<usize>, String> {
        let c = &self.cmd;
        let n = match c[0] {
            1 | 17 | 22 | 27 => 2,
            18 => 3,
            19 => 6,
            24 => 9,
            25 => 6,
            28 | 29 => 5,
            31 => 3,
            23 => {
                if c.len() < 2 {
                    return Ok(None);
                }
                match c[1] {
                    0 => {
                        if c.len() < 3 {
                            return Ok(None);
                        }
                        match c[2] {
                            0x80 | 0x81 | 0x8A | 0xC0 | 0xC1 | 0xFE => 4,
                            0x82 | 0x86 | 0x91 | 0x9D | 0xC3 | 0xFF => 3,
                            0x83 | 0x84 => 7,
                            0x87 => {
                                if c.len() < 4 {
                                    return Ok(None);
                                }
                                if c[3] == 1 { 10 } else { 4 }
                            }
                            0x88 => 8,
                            0x95 => {
                                // fonts: 0 select id; flags, 1 make id; w h ascent
                                // flags, 4 delete id;
                                if c.len() < 4 {
                                    return Ok(None);
                                }
                                match c[3] {
                                    0 => 7,
                                    1 => 10,
                                    4 => 6,
                                    k => return Err(format!("VDU 23,0,$95,{k}: not known to the test VDP")),
                                }
                            }
                            0xF8 => 7, // a VDP variable / feature flag: var; value;
                            0x89 => {
                                // the mouse: 0 on, 1 off, 2 reset, 3 cursor;,
                                // 4 x; y;, 5 area, 7..10 one byte
                                if c.len() < 4 {
                                    return Ok(None);
                                }
                                match c[3] {
                                    3 => 6,
                                    4 => 8,
                                    5 => 12,
                                    7..=10 => 5,
                                    _ => 4,
                                }
                            }
                            0x85 => return self.audio_len(),
                            0xA0 => return self.buffer_len(),
                            s => return Err(format!("VDU 23,0,${s:02X}: not known to the test VDP")),
                        }
                    }
                    1 => 3,
                    7 => 5,
                    16 => 4,
                    27 => return self.sprite_len(),
                    28 => 3, // a file transfer over the USB serial (1: YMODEM in)
                    n if n >= 32 => 10,
                    n => return Err(format!("VDU 23,{n}: not known to the test VDP")),
                }
            }
            _ => 1,
        };
        Ok(Some(n))
    }

    fn word(&self, i: usize) -> usize {
        self.cmd[i] as usize | (self.cmd[i + 1] as usize) << 8
    }

    /// VDU 23,0,$85,channel,command,...
    fn audio_len(&self) -> Result<Option<usize>, String> {
        let c = &self.cmd;
        if c.len() < 5 {
            return Ok(None);
        }
        let n = match c[4] {
            0 => 10,
            1 | 8 | 9 | 10 => 5,
            2 => 6,
            3 | 13 => 7,
            4 => {
                if c.len() < 6 {
                    return Ok(None);
                }
                if c[5] == 8 { 8 } else { 6 }
            }
            6 => {
                if c.len() < 6 {
                    return Ok(None);
                }
                if c[5] == 0 { 6 } else { 13 }
            }
            7 => {
                if c.len() < 6 {
                    return Ok(None);
                }
                if c[5] == 0 {
                    6
                } else {
                    if c.len() < 7 {
                        return Ok(None);
                    }
                    10 + 4 * c[6] as usize
                }
            }
            11 | 12 => 8,
            5 => {
                // sample management: 2 = from a buffer: buffer; format [rate;]
                if c.len() < 9 {
                    return Ok(None);
                }
                match c[5] {
                    2 => 9 + if c[8] & 8 != 0 { 2 } else { 0 },
                    k => return Err(format!("VDU 23,0,$85,ch,5,{k}: not known to the test VDP")),
                }
            }
            k => return Err(format!("VDU 23,0,$85,ch,{k}: not known to the test VDP")),
        };
        Ok(Some(n))
    }

    /// VDU 23,0,$A0,buffer;,command,...
    /// Run a buffer: the VDP does it with a stream processor of its own, so
    /// a command must end in the buffer.
    fn call_buffer(&mut self, id: u16) -> Result<(), String> {
        let b = self.buffers.get(&id).cloned().unwrap_or_default();
        let outer = std::mem::take(&mut self.cmd);
        for x in b {
            if let Some(a) = self.put(x)? {
                let _ = a; // (answers from a buffer: not used)
            }
        }
        if !self.cmd.is_empty() {
            return Err(format!("buffer {id}: a command goes on past its end: {:?}", self.cmd));
        }
        self.cmd = outer;
        Ok(())
    }

    /// A VSYNC: the buffers registered for it are called, between two
    /// commands.
    pub fn vsync(&mut self) -> Result<(), String> {
        if !self.cmd.is_empty() {
            self.vsync_due = true;
            return Ok(());
        }
        self.vsync_due = false;
        for id in self.vsync_calls.clone() {
            self.call_buffer(id)?;
        }
        Ok(())
    }

    fn buffer_len(&self) -> Result<Option<usize>, String> {
        let c = &self.cmd;
        if c.len() < 6 {
            return Ok(None);
        }
        let n = match c[5] {
            0 => {
                if c.len() < 8 {
                    return Ok(None);
                }
                8 + self.word(6)
            }
            1 | 2 | 4 => 6,
            3 | 0x41 | 0x50 | 0x51 => 8,
            k => return Err(format!("VDU 23,0,$A0,buffer,{k}: not known to the test VDP")),
        };
        Ok(Some(n))
    }

    /// VDU 23,27,command,...
    fn sprite_len(&self) -> Result<Option<usize>, String> {
        let c = &self.cmd;
        if c.len() < 3 {
            return Ok(None);
        }
        let n = match c[2] {
            0 | 4 | 6 | 7 | 10 | 18 => 4,
            5 | 8 | 9 | 11 | 12 | 15 | 16 | 17 | 19 | 20 => 3,
            1 => {
                if c.len() < 7 {
                    return Ok(None);
                }
                7 + self.word(3) * self.word(5) * 4
            }
            2 => 11,
            3 | 13 | 14 => 7,
            0x20 | 0x26 => 5,
            0x21 => 8,
            k => return Err(format!("VDU 23,27,{k}: not known to the test VDP")),
        };
        Ok(Some(n))
    }

    /// A byte to the VDP; an answer for MOS when a command asks for one.
    fn put(&mut self, b: u8) -> Result<Option<Answer>, String> {
        self.stream.push(b);
        self.cmd.push(b);
        let n = match self.needed()? {
            Some(n) => n,
            None => return Ok(None),
        };
        if self.cmd.len() < n {
            return Ok(None);
        }
        let c = std::mem::take(&mut self.cmd);
        self.run(&c)
    }

    fn run(&mut self, c: &[u8]) -> Result<Option<Answer>, String> {
        self.runs += 1;
        let k = match c[0] {
            23 => (23, c.get(1).copied().unwrap_or(0), c.get(2).copied().unwrap_or(0)),
            32.. => (32, 0, 0),
            x => (x, 0, 0),
        };
        *self.run_kinds.entry(k).or_default() += 1;
        let (l, t, r, b) = self.vp;
        match c[0] {
            0..=7 | 14 | 15 | 19 | 21 | 27 => {}
            16 => self.clg(),
            18 => {
                let col = c[2];
                if col >= 128 {
                    self.gbg = (col - 128) % self.colours.max(1);
                } else {
                    self.gfg = col % self.colours.max(1);
                }
            }
            24 => {
                let v = |i: usize| (c[i] as u16 | (c[i + 1] as u16) << 8) as i16 as i32;
                // left; bottom; right; top; (origin-relative)
                let (l, b, r, t) = (v(1), v(3), v(5), v(7));
                let (ox, oy) = self.origin;
                self.gvp = (l + ox, t.min(b) + oy, r + ox, t.max(b) + oy);
            }
            25 => {
                let v = |i: usize| (c[i] as u16 | (c[i + 1] as u16) << 8) as i16 as i32;
                self.plot(c[1], v(2), v(4));
            }
            29 => {
                let v = |i: usize| (c[i] as u16 | (c[i + 1] as u16) << 8) as i16 as i32;
                self.origin = (v(1), v(3));
            }
            8 => {
                if self.cx > l {
                    self.cx -= 1;
                } else if self.cy > t {
                    self.cx = r;
                    self.cy -= 1;
                }
            }
            9 => {
                if self.cx >= r {
                    self.cx = l;
                    self.newline();
                } else {
                    self.cx += 1;
                }
            }
            10 => self.newline(),
            11 => {
                if self.cy > t {
                    self.cy -= 1;
                } else {
                    self.scroll(false, 1);
                }
            }
            12 => {
                self.clear_rect(l, t, r, b);
                self.cx = l;
                self.cy = t;
                // (the text viewport's pixels too)
                let c = self.bg;
                let w = self.width as usize;
                for y in t * 8..((b + 1) * 8).min(self.height as usize) {
                    for x in l * 8..((r + 1) * 8).min(w) {
                        self.fb[self.draw][y * w + x] = c;
                    }
                }
            }
            13 => self.cx = l,
            17 => {
                let col = c[1];
                if col >= 128 {
                    self.bg = (col - 128) % self.colours.max(1);
                } else {
                    self.fg = col % self.colours.max(1);
                }
            }
            20 => {
                self.fg = if self.colours >= 16 { 15 } else { self.colours - 1 };
                self.bg = 0;
            }
            22 => {
                self.set_mode(c[1]);
                return Ok(Some(Answer::Mode));
            }
            23 => return self.vdu23(c),
            26 => self.vp = (0, 0, self.cols - 1, self.rows - 1),
            28 => {
                let (l2, b2, r2, t2) = (c[1] as usize, c[2] as usize, c[3] as usize, c[4] as usize);
                if l2 <= r2 && t2 <= b2 && r2 < self.cols && b2 < self.rows {
                    self.vp = (l2, t2, r2, b2);
                    self.cx = l2;
                    self.cy = t2;
                }
            }
            30 => {
                self.cx = l;
                self.cy = t;
            }
            31 => {
                let (x, y) = (l + c[1] as usize, t + c[2] as usize);
                if x <= r && y <= b {
                    self.cx = x;
                    self.cy = y;
                }
            }
            127 => {
                if self.cx > l {
                    self.cx -= 1;
                    self.cell(self.cx, self.cy, b' ');
                }
            }
            ch => self.print(ch),
        }
        Ok(None)
    }

    fn vdu23(&mut self, c: &[u8]) -> Result<Option<Answer>, String> {
        match c[1] {
            0 => match c[2] {
                0x80 => return Ok(Some(Answer::Poll)),
                0x85 => self.audio.push((self.frame, c[3..].to_vec())),
                0x82 => return Ok(Some(Answer::Cursor)),
                0x84 => {
                    let v = |i: usize| (c[i] as u16 | (c[i + 1] as u16) << 8) as i16 as i32;
                    let (x, y) = (v(3) + self.origin.0, v(5) + self.origin.1);
                    self.point_value = self.pixel(x, y);
                    return Ok(Some(Answer::Pixel));
                }
                0x86 => return Ok(Some(Answer::Mode)),
                0x95 => {
                    let id = c[4] as u16 | (c[5] as u16) << 8;
                    match c[3] {
                        1 => {
                            let (w, h) = (c[6] as usize, c[7] as usize);
                            let size = w.div_ceil(8) * h * 256;
                            if self.buffers.get(&id).map(|b| b.len()) != Some(size) {
                                return Err(format!("font {id}: its buffer is not {size} bytes"));
                            }
                            self.fonts.insert(id, (w, h));
                            return Ok(None);
                        }
                        4 => {
                            self.fonts.remove(&id);
                        }
                        _ => {
                            let f = if id == 0xFFFF { Some((8, 8)) } else { self.fonts.get(&id).copied() };
                            if let Some((w, h)) = f {
                                self.text_grid(w, h);
                            }
                        }
                    }
                    return Ok(Some(Answer::Mode));
                }
                0xA0 => {
                    self.gfx_commands += 1;
                    let id = c[3] as u16 | (c[4] as u16) << 8;
                    match c[5] {
                        0 => self.buffers.entry(id).or_default().extend_from_slice(&c[8..]),
                        1 => self.call_buffer(id)?,
                        0x50 if c[6] == 0 && c[7] == 0 => {
                            self.vsync_calls.insert(id);
                        }
                        0x51 if c[6] == 0 && c[7] == 0 => {
                            self.vsync_calls.remove(&id);
                        }
                        2 => {
                            self.buffers.remove(&id);
                        }
                        0x41 => {
                            // unpack buffer src (the VDP's compression) into id
                            let src = c[6] as u16 | (c[7] as u16) << 8;
                            let data = self.buffers.get(&src).cloned().unwrap_or_default();
                            let out = crate::compress::decompress(&data)
                                .ok_or_else(|| format!("VDU 23,0,$A0,{id};$41,{src}: not compressed data"))?;
                            self.buffers.insert(id, out);
                        }
                        _ => {}
                    }
                }
                0xC0 => self.logical = c[3],
                0x9D => {
                    // the graphics viewport: the last two points (on the screen)
                    let (a, b) = (self.last[0], self.last[1]);
                    let (ox, oy) = self.origin;
                    let (w, h) = (self.width as i32 - 1, self.height as i32 - 1);
                    let (l, t) = ((a.0.min(b.0) + ox).max(0), (a.1.min(b.1) + oy).max(0));
                    let (r, bo) = ((a.0.max(b.0) + ox).min(w), (a.1.max(b.1) + oy).min(h));
                    if r >= l && bo >= t {
                        self.gvp = (l, t, r, bo);
                    }
                }
                0xC3 => {
                    self.swaps += 1;
                    if self.mode >= 128 {
                        self.fb.swap(0, 1);
                    }
                }
                _ => {}
            },
            1 => self.cursor_on = c[2] != 0,
            7 => {
                // scroll: extent 0 = the text viewport, dir 2 down / 3 up
                if c[2] == 0 && (c[3] == 2 || c[3] == 3) {
                    let n = (c[4] as usize).div_ceil(8);
                    self.scroll(c[3] == 3, n);
                }
                // extent 2 = the graphics viewport: dir 0 right, 1 left,
                // 2 down, 3 up by c[4] pixels; the VDP fills the strip with
                // the text background colour
                if c[2] == 2 && c[3] < 4 && c[4] > 0 {
                    self.gscroll(c[3], c[4] as i32);
                }
            }
            16 => self.cursor_flags = (self.cursor_flags & c[3]) ^ c[2],
            27 => {
                self.gfx_commands += 1;
                let w = |i: usize| c[i] as usize | (c[i + 1] as usize) << 8;
                match c[2] {
                    0 => self.cur_bitmap = 0xFA00 + c[3] as u16,
                    0x20 => self.cur_bitmap = w(3) as u16,
                    1 => {
                        // w; h; RGBA8888 -> RGBA2222
                        let (bw, bh) = (w(3), w(5));
                        let px = c[7..].chunks(4).map(|q| (q[3] >> 6) << 6 | (q[2] >> 6) << 4 | (q[1] >> 6) << 2 | q[0] >> 6).collect::<Vec<u8>>();
                        let px: Vec<u8> = px.iter().map(|v| (v & 0xC0) | ((v >> 4) & 3) | ((v >> 2) & 3) << 2 | (v & 3) << 4).collect();
                        self.bitmaps.insert(self.cur_bitmap, (bw, bh, px));
                    }
                    0x21 => {
                        // a bitmap from the buffer of the same id: w; h; format (1 = RGBA2222)
                        let (bw, bh) = (w(3), w(5));
                        let data = self.buffers.get(&self.cur_bitmap).cloned().unwrap_or_default();
                        // RGBA2222: bits 0-1 R, 2-3 G, 4-5 B, 6-7 A -> our index RRGGBB
                        let px = data.iter().map(|&v| (v & 0xC0) | (v & 3) << 4 | (v & 0x0C) | (v >> 4) & 3).collect();
                        self.bitmaps.insert(self.cur_bitmap, (bw, bh, px));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(None)
    }
}

/// The machine.
pub struct Agon {
    pub a: u8,
    pub f: u8,
    pub bc: u32,
    pub de: u32,
    pub hl: u32,
    pub ix: u32,
    pub iy: u32,
    pub spl: u32,
    pub sps: u32,
    pub pc: u32,
    pub mb: u8,
    pub i: u16,
    alt_af: (u8, u8),
    alt: (u32, u32, u32),
    pub iff: bool,
    ei_delay: bool,
    pub halted: bool,
    pub mem: Vec<u8>,
    pub cycles: u64,
    /// An error of a buffer the VDP ran at a VSYNC (reported by `step`).
    vdp_error: Option<String>,
    next_frame: u64,
    pub frames: u32,
    pub mos: Mos,
    pub vdp: Vdp,
    /// The program returned to MOS.
    pub exited: bool,
    /// The joystick (GPIO port C bits, active low) and fire (port D).
    pub port_c: u8,
    pub port_d: u8,
    // the instruction being run: 24-bit data (L), 24-bit immediates (IL),
    // HL / IX / IY, its (IX+d) address
    l: bool,
    il: bool,
    idx: u8,
    disp_addr: Option<u32>,
    /// What the program printed: the characters passed to these routines
    /// (rt_putc and rt_pp_chr: A; rt_newline: a new line).
    pub print_hooks: Option<(u32, u32, u32)>,
    pub printed: String,
    /// Where the VBLANK handler returns (PC, SP): no new print there.
    isr_ret: Option<(u32, u32)>,
    /// Key events waiting for the keyboard handler: (ASCII, modifiers,
    /// virtual key, down), and DE saved while the handler runs.
    pub key_events: std::collections::VecDeque<[u8; 4]>,
    kb_de: Option<u32>,
    /// A buffer swap (VDU 23,0,$C3) waits for the next VSYNC on the VDP:
    /// until then it answers nothing (the answers wait here).
    vdp_held: bool,
    held: Vec<Answer>,
}

impl Agon {
    /// A machine with `bin` loaded at $040000, as MOS starts it.
    pub fn new(bin: &[u8], mos: Mos) -> Self {
        let mut m = Agon {
            a: 0,
            f: 0,
            bc: 0,
            de: 0,
            hl: 0,
            ix: 0,
            iy: 0,
            spl: MOS_STACK,
            sps: 0,
            pc: LOAD_ADDR,
            mb: 0,
            i: 0,
            alt_af: (0, 0),
            alt: (0, 0, 0),
            iff: true,
            ei_delay: false,
            halted: false,
            mem: vec![0; 1 << 24],
            cycles: 0,
            next_frame: FRAME_CYCLES,
            vdp_error: None,
            frames: 0,
            mos,
            vdp: Vdp::new(),
            exited: false,
            port_c: 0xFF,
            port_d: 0xFF,
            l: true,
            il: true,
            idx: 0,
            disp_addr: None,
            print_hooks: None,
            printed: String::new(),
            vdp_held: false,
            held: vec![],
            isr_ret: None,
            key_events: Default::default(),
            kb_de: None,
        };
        m.load(bin);
        m.sysvars_mode();
        m
    }

    /// `bin` at $040000, the stack as MOS leaves it (its return address).
    fn load(&mut self, bin: &[u8]) {
        let a = LOAD_ADDR as usize;
        self.mem[a..a + bin.len()].copy_from_slice(bin);
        self.spl = MOS_STACK;
        self.push24(MOS_EXIT);
        self.pc = LOAD_ADDR;
        self.mb = 0;
        self.hl = 0; // (the arguments: none)
    }

    // ---- memory ----
    fn rd(&mut self, a: u32) -> u8 {
        self.cycles += 1;
        self.mem[(a & 0xFF_FFFF) as usize]
    }
    fn wr(&mut self, a: u32, v: u8) {
        self.cycles += 1;
        self.mem[(a & 0xFF_FFFF) as usize] = v;
    }
    /// A 16- (S) or 24-bit (L) value at a.
    fn rdw(&mut self, a: u32) -> u32 {
        let lo = self.rd(a) as u32 | (self.rd(a.wrapping_add(1)) as u32) << 8;
        if self.l {
            lo | (self.rd(a.wrapping_add(2)) as u32) << 16
        } else {
            lo
        }
    }
    fn wrw(&mut self, a: u32, v: u32) {
        self.wr(a, v as u8);
        self.wr(a.wrapping_add(1), (v >> 8) as u8);
        if self.l {
            self.wr(a.wrapping_add(2), (v >> 16) as u8);
        }
    }
    pub fn peek(&self, a: u32) -> u8 {
        self.mem[(a & 0xFF_FFFF) as usize]
    }
    pub fn peek24(&self, a: u32) -> u32 {
        self.peek(a) as u32 | (self.peek(a + 1) as u32) << 8 | (self.peek(a + 2) as u32) << 16
    }
    pub fn poke(&mut self, a: u32, v: u8) {
        self.mem[(a & 0xFF_FFFF) as usize] = v;
    }
    fn poke_n(&mut self, a: u32, v: u32, n: u32) {
        for k in 0..n {
            self.poke(a + k, (v >> (8 * k)) as u8);
        }
    }

    fn fetch(&mut self) -> u8 {
        let v = self.rd(self.pc);
        self.pc = (self.pc + 1) & 0xFF_FFFF;
        v
    }
    /// An immediate: 16 (IS) or 24 (IL) bits.
    fn imm(&mut self) -> u32 {
        let lo = self.fetch() as u32 | (self.fetch() as u32) << 8;
        if self.il {
            lo | (self.fetch() as u32) << 16
        } else {
            lo
        }
    }
    /// A memory address from an immediate: 24 bits, or MB:16 bits.
    fn imm_addr(&mut self) -> u32 {
        let v = self.imm();
        if self.il {
            v
        } else {
            (self.mb as u32) << 16 | v
        }
    }
    /// A memory address from a register: 24 bits (L), or MB:16 bits (S).
    fn reg_addr(&self, v: u32) -> u32 {
        if self.l {
            v & 0xFF_FFFF
        } else {
            (self.mb as u32) << 16 | (v & 0xFFFF)
        }
    }
    /// A register value as the instruction sees it (16 or 24 bits).
    fn width(&self, v: u32) -> u32 {
        if self.l {
            v & 0xFF_FFFF
        } else {
            v & 0xFFFF
        }
    }
    fn top_bit(&self) -> u32 {
        if self.l {
            0x80_0000
        } else {
            0x8000
        }
    }

    // ---- the stack (ADL: SPL, 3 bytes an entry) ----
    fn push24(&mut self, v: u32) {
        self.spl = self.spl.wrapping_sub(3) & 0xFF_FFFF;
        let sp = self.spl;
        self.wr(sp, v as u8);
        self.wr(sp + 1, (v >> 8) as u8);
        self.wr(sp + 2, (v >> 16) as u8);
    }
    fn pop24(&mut self) -> u32 {
        let sp = self.spl;
        let v = self.rd(sp) as u32 | (self.rd(sp + 1) as u32) << 8 | (self.rd(sp + 2) as u32) << 16;
        self.spl = (sp + 3) & 0xFF_FFFF;
        v
    }
    fn push(&mut self, v: u32) {
        if self.l {
            self.push24(v);
        } else {
            self.sps = self.sps.wrapping_sub(2) & 0xFFFF;
            let a = (self.mb as u32) << 16 | self.sps;
            self.wr(a, v as u8);
            self.wr(a + 1, (v >> 8) as u8);
        }
    }
    fn pop(&mut self) -> u32 {
        if self.l {
            self.pop24()
        } else {
            let a = (self.mb as u32) << 16 | self.sps;
            let v = self.rd(a) as u32 | (self.rd(a + 1) as u32) << 8;
            self.sps = (self.sps + 2) & 0xFFFF;
            v
        }
    }

    // ---- registers ----
    fn b(&self) -> u8 {
        (self.bc >> 8) as u8
    }
    fn c(&self) -> u8 {
        self.bc as u8
    }
    fn set_byte(r: &mut u32, shift: u32, v: u8) {
        *r = (*r & !(0xFF << shift)) | (v as u32) << shift;
    }
    /// HL, IX or IY (the instruction's HL)
    fn xhl(&self) -> u32 {
        match self.idx {
            0 => self.hl,
            1 => self.ix,
            _ => self.iy,
        }
    }
    fn set_xhl(&mut self, v: u32) {
        match self.idx {
            0 => self.hl = v,
            1 => self.ix = v,
            _ => self.iy = v,
        }
    }
    /// 8-bit register y (6 = memory at (HL) / (IX+d))
    fn r(&mut self, y: u8) -> u8 {
        match y {
            0 => self.b(),
            1 => self.c(),
            2 => (self.de >> 8) as u8,
            3 => self.de as u8,
            4 => (if self.disp_addr.is_some() { self.hl } else { self.xhl() } >> 8) as u8,
            5 => (if self.disp_addr.is_some() { self.hl } else { self.xhl() }) as u8,
            6 => {
                let a = self.mem_addr();
                self.rd(a)
            }
            _ => self.a,
        }
    }
    fn set_r(&mut self, y: u8, v: u8) {
        match y {
            0 => Self::set_byte(&mut self.bc, 8, v),
            1 => Self::set_byte(&mut self.bc, 0, v),
            2 => Self::set_byte(&mut self.de, 8, v),
            3 => Self::set_byte(&mut self.de, 0, v),
            4 | 5 => {
                let shift = if y == 4 { 8 } else { 0 };
                if self.disp_addr.is_some() {
                    Self::set_byte(&mut self.hl, shift, v);
                } else {
                    let mut x = self.xhl();
                    Self::set_byte(&mut x, shift, v);
                    self.set_xhl(x);
                }
            }
            6 => {
                let a = self.mem_addr();
                self.wr(a, v);
            }
            _ => self.a = v,
        }
    }
    /// (HL) or (IX+d)
    fn mem_addr(&self) -> u32 {
        match self.disp_addr {
            Some(a) => a,
            None => self.reg_addr(self.hl),
        }
    }
    /// BC, DE, HL (IX/IY), SP
    fn rp(&self, p: u8) -> u32 {
        let v = match p {
            0 => self.bc,
            1 => self.de,
            2 => self.xhl(),
            _ => {
                if self.l {
                    self.spl
                } else {
                    self.sps
                }
            }
        };
        self.width(v)
    }
    /// (a 16-bit write clears the upper byte)
    fn set_rp(&mut self, p: u8, v: u32) {
        let v = self.width(v);
        match p {
            0 => self.bc = v,
            1 => self.de = v,
            2 => self.set_xhl(v),
            _ => {
                if self.l {
                    self.spl = v;
                } else {
                    self.sps = v;
                }
            }
        }
    }
    /// BC, DE, HL, AF (push / pop)
    fn rp2(&self, p: u8) -> u32 {
        if p == 3 {
            (self.a as u32) << 8 | self.f as u32
        } else {
            self.rp(p)
        }
    }
    fn set_rp2(&mut self, p: u8, v: u32) {
        if p == 3 {
            self.a = (v >> 8) as u8;
            self.f = v as u8;
        } else {
            self.set_rp(p, v);
        }
    }
    fn cond(&self, y: u8) -> bool {
        let f = self.f;
        match y {
            0 => f & ZF == 0,
            1 => f & ZF != 0,
            2 => f & CF == 0,
            3 => f & CF != 0,
            4 => f & PF == 0,
            5 => f & PF != 0,
            6 => f & SF == 0,
            _ => f & SF != 0,
        }
    }

    // ---- arithmetic ----
    fn add8(&mut self, v: u8, carry: bool) {
        let a = self.a;
        let r = a as u16 + v as u16 + carry as u16;
        let r8 = r as u8;
        self.f = sz(r8)
            | ((a ^ v ^ r8) & HF)
            | if (a ^ r8) & (v ^ r8) & 0x80 != 0 { PF } else { 0 }
            | if r > 0xFF { CF } else { 0 };
        self.a = r8;
    }
    fn sub8(&mut self, v: u8, carry: bool, store: bool) {
        let a = self.a;
        let r = a as i16 - v as i16 - carry as i16;
        let r8 = r as u8;
        self.f = sz(r8)
            | ((a ^ v ^ r8) & HF)
            | if (a ^ v) & (a ^ r8) & 0x80 != 0 { PF } else { 0 }
            | NF
            | if r < 0 { CF } else { 0 };
        if store {
            self.a = r8;
        }
    }
    fn alu(&mut self, op: u8, v: u8) {
        let c = self.f & CF != 0;
        match op {
            0 => self.add8(v, false),
            1 => self.add8(v, c),
            2 => self.sub8(v, false, true),
            3 => self.sub8(v, c, true),
            4 => {
                self.a &= v;
                self.f = szp(self.a) | HF;
            }
            5 => {
                self.a ^= v;
                self.f = szp(self.a);
            }
            6 => {
                self.a |= v;
                self.f = szp(self.a);
            }
            _ => self.sub8(v, false, false),
        }
    }
    /// ADD HL,rr (16 or 24 bits): H and C
    fn add16(&mut self, a: u32, v: u32) -> u32 {
        let r = a + v;
        let full = if self.l { 0x100_0000 } else { 0x1_0000 };
        self.f = (self.f & (SF | ZF | PF))
            | if (a ^ v ^ r) & 0x1000 != 0 { HF } else { 0 }
            | if r >= full { CF } else { 0 };
        self.width(r)
    }
    /// ADC / SBC HL,rr
    fn adc16(&mut self, v: u32, sub: bool) {
        let hl = self.rp(2) as i64;
        let c = (self.f & CF) as i64;
        let v = v as i64;
        let r = if sub { hl - v - c } else { hl + v + c };
        let mask = if self.l { 0xFF_FFFFi64 } else { 0xFFFF };
        let top = self.top_bit() as i64;
        let rw = r & mask;
        let ovf = if sub { (hl ^ v) & (hl ^ r) & top != 0 } else { (hl ^ r) & (v ^ r) & top != 0 };
        self.f = (if rw == 0 { ZF } else { 0 })
            | if rw & top != 0 { SF } else { 0 }
            | if ((hl ^ v ^ r) & 0x1000) != 0 { HF } else { 0 }
            | if ovf { PF } else { 0 }
            | if sub { NF } else { 0 }
            | if !(0..=mask).contains(&r) { CF } else { 0 };
        self.set_rp(2, rw as u32);
    }

    // ---- running ----
    /// A key held down: its bit in the MOS keyboard map (key numbers as
    /// BBC BASIC's INKEY: Q 16, A 65, SPACE 98, ...).
    pub fn press(&mut self, mos_key: u8) {
        let a = KBMAP + (mos_key >> 3) as u32;
        let v = self.peek(a) | 1 << (mos_key & 7);
        self.poke(a, v);
    }

    /// A key pressed and released (ASCII, modifiers, virtual key): two events
    /// for the keyboard handler.
    pub fn key(&mut self, ascii: u8, mods: u8, vkey: u8) {
        self.key_events.push_back([ascii, mods, vkey, 1]);
        self.key_events.push_back([ascii, mods, vkey, 0]);
    }

    /// Run until the program ends (back to MOS) or `max` cycles.
    pub fn run(&mut self, max: u64) -> Result<(), String> {
        while !self.exited {
            if self.cycles > max {
                return Err(format!("the program did not finish in {max} cycles (PC {:06X})", self.pc));
            }
            self.step()?;
        }
        Ok(())
    }

    /// Run `n` frames (or until the program ends).
    pub fn run_frames(&mut self, n: u32) -> Result<(), String> {
        let until = self.frames + n;
        while !self.exited && self.frames < until {
            self.step()?;
        }
        Ok(())
    }

    /// One instruction (or an interrupt).
    pub fn step(&mut self) -> Result<(), String> {
        if self.cycles >= self.next_frame {
            self.next_frame += FRAME_CYCLES;
            self.frame();
            if let Some(e) = self.vdp_error.take() {
                return Err(e);
            }
        }
        if self.halted {
            // HALT: until the next interrupt
            if !self.iff {
                return Err(format!("HALT with interrupts off at {:06X}", self.pc));
            }
            self.cycles = self.next_frame;
            return Ok(());
        }
        match self.pc {
            MOS_EXIT => {
                self.exited = true;
                return Ok(());
            }
            MOS_VBLANK => {
                // MOS's VBLANK handler: back from the interrupt
                self.pc = self.pop24();
                self.iff = true;
                return Ok(());
            }
            MOS_KBRET => {
                // back from the keyboard handler: MOS's registers, the interrupt's end
                self.de = self.kb_de.take().unwrap_or(self.de);
                self.pc = self.pop24();
                self.iff = true;
                return Ok(());
            }
            _ => {}
        }
        // a key event: MOS's keyboard interrupt calls the handler
        if self.iff && !self.ei_delay && self.kb_de.is_none() && !self.key_events.is_empty() {
            if let Some(h) = self.mos.kb_handler {
                let ev = self.key_events.pop_front().unwrap();
                for (i, b) in ev.iter().enumerate() {
                    self.poke(KB_PACKET + i as u32, *b);
                }
                self.iff = false;
                if self.isr_ret.is_none() {
                    self.isr_ret = Some((self.pc, self.spl));
                }
                self.push24(self.pc);
                self.push24(MOS_KBRET);
                self.kb_de = Some(self.de);
                self.de = KB_PACKET;
                self.pc = h;
                return Ok(());
            }
        }
        if self.ei_delay {
            self.ei_delay = false;
        }
        let mut resumed = false;
        if let Some((rpc, rsp)) = self.isr_ret {
            if self.pc == rpc && self.spl == rsp {
                self.isr_ret = None;
                resumed = true;
            }
        }
        if let Some((putc, pchr, nl)) = self.print_hooks {
            if !resumed {
                if (self.pc == putc || self.pc == pchr) && self.a != 10 {
                    self.printed.push(self.a as char);
                } else if self.pc == nl {
                    self.printed.push('\n');
                }
            }
        }
        let pc = self.pc;
        self.l = true;
        self.il = true;
        self.idx = 0;
        self.disp_addr = None;
        let mut op = self.fetch();
        // the eZ80 suffixes
        match op {
            0x40 | 0x49 | 0x52 | 0x5B => {
                self.l = op == 0x49 || op == 0x5B;
                self.il = op == 0x52 || op == 0x5B;
                op = self.fetch();
            }
            _ => {}
        }
        let r = match op {
            0xDD | 0xFD => {
                self.idx = if op == 0xDD { 1 } else { 2 };
                let op2 = self.fetch();
                self.indexed(op2, pc)
            }
            _ => self.exec(op, pc),
        };
        r.map_err(|e| format!("{e} (PC {pc:06X})"))
    }

    /// A VBLANK: the time, then the program's handler (if interrupts are on).
    fn frame(&mut self) {
        self.frames += 1;
        self.vdp.frame = self.frames;
        if let Err(e) = self.vdp.vsync() {
            self.vdp_error = Some(e);
        }
        let t = self.peek24(SYSVARS) | (self.peek(SYSVARS + 3) as u32) << 24;
        let t = t.wrapping_add(2);
        self.poke_n(SYSVARS, t, 4);
        self.halted = false;
        // the swap is done: the VDP goes on, its answers arrive
        self.vdp_held = false;
        for a in std::mem::take(&mut self.held) {
            self.answer(a);
        }
        // without a keyboard handler a key event (one a frame) only sets the
        // MOS system variables: sysvar_keyascii, _keymods, _vkeycode, _vkeydown
        if self.mos.kb_handler.is_none() {
            if let Some([ascii, mods, vkey, down]) = self.key_events.pop_front() {
                if down != 0 {
                    self.poke(SYSVARS + 0x05, ascii);
                }
                self.poke(SYSVARS + 0x06, mods);
                self.poke(SYSVARS + 0x17, vkey);
                self.poke(SYSVARS + 0x18, down);
            }
        }
        if let Some(h) = self.mos.vblank_handler {
            if self.iff && !self.ei_delay {
                self.iff = false;
                if self.isr_ret.is_none() {
                    self.isr_ret = Some((self.pc, self.spl));
                }
                self.push24(self.pc);
                self.pc = h;
            }
        }
    }

    /// The instruction after DD / FD (IX / IY in place of HL).
    fn indexed(&mut self, op: u8, pc: u32) -> Result<(), String> {
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        if op == 0xCB {
            let d = self.fetch() as i8;
            self.disp_addr = Some(self.reg_addr(self.xhl().wrapping_add(d as i32 as u32)));
            return self.cb();
        }
        let mem = (x == 1 && (y == 6 || z == 6) && op != 0x76) || (x == 2 && z == 6) || (x == 0 && y == 6 && (4..=6).contains(&z));
        if mem {
            let d = self.fetch() as i8;
            self.disp_addr = Some(self.reg_addr(self.xhl().wrapping_add(d as i32 as u32)));
        }
        // eZ80: LD rr,(IX+d) / LD (IX+d),rr
        match op {
            0x07 | 0x17 | 0x27 | 0x37 | 0x31 | 0x0F | 0x1F | 0x2F | 0x3F | 0x3E => {
                let d = self.fetch() as i8;
                let a = self.reg_addr(self.xhl().wrapping_add(d as i32 as u32));
                let p = (op >> 4) & 3;
                return match op & 0x0F {
                    0x07 => {
                        let v = self.rdw(a);
                        if op == 0x37 {
                            self.iy = v;
                        } else {
                            let saved = self.idx;
                            self.idx = 0;
                            self.set_rp(p, v);
                            self.idx = saved;
                        }
                        Ok(())
                    }
                    0x0F => {
                        let v = if op == 0x3F {
                            self.width(self.iy)
                        } else {
                            let saved = self.idx;
                            self.idx = 0;
                            let v = self.rp(p);
                            self.idx = saved;
                            v
                        };
                        self.wrw(a, v);
                        Ok(())
                    }
                    0x01 => {
                        // DD 31: LD IY,(IX+d)
                        let v = self.rdw(a);
                        if self.idx == 1 { self.iy = v } else { self.ix = v }
                        Ok(())
                    }
                    _ => {
                        // DD 3E: LD (IX+d),IY
                        let v = self.width(if self.idx == 1 { self.iy } else { self.ix });
                        self.wrw(a, v);
                        Ok(())
                    }
                };
            }
            _ => {}
        }
        self.exec(op, pc)
    }

    fn exec(&mut self, op: u8, pc: u32) -> Result<(), String> {
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        let (p, q) = (y >> 1, y & 1);
        match x {
            0 => match z {
                0 => match y {
                    0 => {}
                    1 => {
                        std::mem::swap(&mut self.a, &mut self.alt_af.0);
                        std::mem::swap(&mut self.f, &mut self.alt_af.1);
                    }
                    _ => {
                        let d = self.fetch() as i8;
                        let take = match y {
                            2 => {
                                let b = self.b().wrapping_sub(1);
                                Self::set_byte(&mut self.bc, 8, b);
                                b != 0
                            }
                            3 => true,
                            _ => self.cond(y - 4),
                        };
                        if take {
                            self.pc = self.pc.wrapping_add(d as i32 as u32) & 0xFF_FFFF;
                        }
                    }
                },
                1 => {
                    if q == 0 {
                        let v = self.imm();
                        self.set_rp(p, v);
                    } else {
                        let r = self.add16(self.rp(2), self.rp(p));
                        self.set_rp(2, r);
                    }
                }
                2 => match (q, p) {
                    (0, 0) => {
                        let a = self.reg_addr(self.bc);
                        self.wr(a, self.a)
                    }
                    (0, 1) => {
                        let a = self.reg_addr(self.de);
                        self.wr(a, self.a)
                    }
                    (0, 2) => {
                        let a = self.imm_addr();
                        let v = self.rp(2);
                        self.wrw(a, v);
                    }
                    (0, _) => {
                        let a = self.imm_addr();
                        self.wr(a, self.a);
                    }
                    (_, 0) => {
                        let a = self.reg_addr(self.bc);
                        self.a = self.rd(a)
                    }
                    (_, 1) => {
                        let a = self.reg_addr(self.de);
                        self.a = self.rd(a)
                    }
                    (_, 2) => {
                        let a = self.imm_addr();
                        let v = self.rdw(a);
                        self.set_rp(2, v);
                    }
                    _ => {
                        let a = self.imm_addr();
                        self.a = self.rd(a);
                    }
                },
                3 => {
                    let v = self.rp(p);
                    let r = if q == 0 { v.wrapping_add(1) } else { v.wrapping_sub(1) };
                    self.set_rp(p, r);
                }
                4 => {
                    let v = self.r(y).wrapping_add(1);
                    self.f = (self.f & CF) | sz(v) | if v == 0x80 { PF } else { 0 } | if v & 0xF == 0 { HF } else { 0 };
                    self.set_r(y, v);
                }
                5 => {
                    let v = self.r(y).wrapping_sub(1);
                    self.f = (self.f & CF) | sz(v) | NF | if v == 0x7F { PF } else { 0 } | if v & 0xF == 0xF { HF } else { 0 };
                    self.set_r(y, v);
                }
                6 => {
                    let n = self.fetch();
                    self.set_r(y, n);
                }
                _ => {
                    let a = self.a;
                    let c = self.f & CF;
                    let keep = self.f & (SF | ZF | PF);
                    match y {
                        0 => {
                            self.a = a.rotate_left(1);
                            self.f = keep | (a >> 7);
                        }
                        1 => {
                            self.a = a.rotate_right(1);
                            self.f = keep | (a & 1);
                        }
                        2 => {
                            self.a = (a << 1) | c;
                            self.f = keep | (a >> 7);
                        }
                        3 => {
                            self.a = (a >> 1) | (c << 7);
                            self.f = keep | (a & 1);
                        }
                        4 => return Err("DAA is not supported".into()),
                        5 => {
                            self.a = !a;
                            self.f |= HF | NF;
                        }
                        6 => self.f = keep | CF,
                        _ => self.f = keep | (c ^ 1),
                    }
                }
            },
            1 => {
                if op == 0x76 {
                    self.halted = true;
                } else {
                    let v = self.r(z);
                    self.set_r(y, v);
                }
            }
            2 => {
                let v = self.r(z);
                self.alu(y, v);
            }
            _ => match z {
                0 => {
                    if self.cond(y) {
                        self.pc = self.pop24();
                    }
                }
                1 => match (q, p) {
                    (0, _) => {
                        let v = self.pop();
                        self.set_rp2(p, v);
                    }
                    (_, 0) => self.pc = self.pop24(),
                    (_, 1) => {
                        std::mem::swap(&mut self.bc, &mut self.alt.0);
                        std::mem::swap(&mut self.de, &mut self.alt.1);
                        std::mem::swap(&mut self.hl, &mut self.alt.2);
                    }
                    (_, 2) => self.pc = self.xhl() & 0xFF_FFFF,
                    _ => {
                        let v = self.xhl();
                        self.spl = v & 0xFF_FFFF;
                    }
                },
                2 => {
                    let a = self.imm();
                    if self.cond(y) {
                        self.pc = a;
                    }
                }
                3 => match y {
                    0 => self.pc = self.imm(),
                    1 => self.cb()?,
                    2 => {
                        let n = self.fetch();
                        self.out(n as u16, self.a);
                    }
                    3 => {
                        let n = self.fetch();
                        self.a = self.inp(n as u16);
                    }
                    4 => {
                        let sp = self.spl;
                        let v = self.rd(sp) as u32 | (self.rd(sp + 1) as u32) << 8 | (self.rd(sp + 2) as u32) << 16;
                        let h = self.xhl();
                        self.wr(sp, h as u8);
                        self.wr(sp + 1, (h >> 8) as u8);
                        self.wr(sp + 2, (h >> 16) as u8);
                        self.set_xhl(v);
                    }
                    5 => std::mem::swap(&mut self.de, &mut self.hl),
                    6 => self.iff = false,
                    _ => {
                        self.iff = true;
                        self.ei_delay = true;
                    }
                },
                4 => {
                    let a = self.imm();
                    if self.cond(y) {
                        self.push24(self.pc);
                        self.pc = a;
                    }
                }
                5 => match (q, p) {
                    (0, _) => {
                        let v = self.rp2(p);
                        self.push(v);
                    }
                    (_, 0) => {
                        let a = self.imm();
                        self.push24(self.pc);
                        self.pc = a;
                    }
                    (_, 2) => self.ed()?,
                    _ => return Err(format!("unexpected prefix {op:02X}")),
                },
                6 => {
                    let n = self.fetch();
                    self.alu(y, n);
                }
                _ => {
                    let target = (y as u32) * 8;
                    match target {
                        0x08 => self.mos_call()?,
                        0x10 => self.vdu(self.a)?,
                        0x18 => {
                            // rst $18: HL = bytes, BC = count (0: up to the byte A)
                            // (MOS: with MB not 0 HL is a 16-bit address in the bank MB)
                            let mut a = self.hl & 0xFF_FFFF;
                            if self.mb != 0 {
                                a = (self.mb as u32) << 16 | a & 0xFFFF;
                            }
                            let n = self.bc & 0xFFFF;
                            if n == 0 {
                                let stop = self.a;
                                loop {
                                    let b = self.peek(a);
                                    if b == stop {
                                        break;
                                    }
                                    self.vdu(b)?;
                                    a += 1;
                                }
                            } else {
                                for _ in 0..n {
                                    let b = self.peek(a);
                                    self.vdu(b)?;
                                    a += 1;
                                }
                            }
                        }
                        _ => {
                            let _ = pc;
                            self.push24(self.pc);
                            self.pc = target;
                        }
                    }
                }
            },
        }
        Ok(())
    }

    fn cb(&mut self) -> Result<(), String> {
        let op = self.fetch();
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        // (DD CB d op: the operand is (IX+d) whatever z is)
        let reg = if self.disp_addr.is_some() { 6 } else { z };
        let v = self.r(reg);
        match x {
            0 => {
                let c = self.f & CF;
                let (r, nc) = match y {
                    0 => (v.rotate_left(1), v >> 7),
                    1 => (v.rotate_right(1), v & 1),
                    2 => ((v << 1) | c, v >> 7),
                    3 => ((v >> 1) | (c << 7), v & 1),
                    4 => (v << 1, v >> 7),
                    5 => ((v >> 1) | (v & 0x80), v & 1),
                    6 => return Err("SLL is not an eZ80 instruction".into()),
                    _ => (v >> 1, v & 1),
                };
                self.f = szp(r) | nc;
                self.set_r(reg, r);
            }
            1 => {
                let bit = v & (1 << y);
                self.f = (self.f & CF) | HF | if bit == 0 { ZF | PF } else { 0 } | (bit & SF);
            }
            2 => self.set_r(reg, v & !(1 << y)),
            _ => self.set_r(reg, v | (1 << y)),
        }
        Ok(())
    }

    fn ed(&mut self) -> Result<(), String> {
        let op = self.fetch();
        let (x, y, z) = (op >> 6, (op >> 3) & 7, op & 7);
        let (p, q) = (y >> 1, y & 1);
        match op {
            // MLT rr: rr = high byte * low byte
            0x4C | 0x5C | 0x6C | 0x7C => {
                let v = self.rp(p);
                let r = ((v >> 8) & 0xFF) * (v & 0xFF);
                self.set_rp(p, r);
                return Ok(());
            }
            0x6D => {
                self.mb = self.a;
                return Ok(());
            }
            0x6E => {
                self.a = self.mb;
                return Ok(());
            }
            0x64 => {
                // TST A,n
                let n = self.fetch();
                self.f = szp(self.a & n) | HF;
                return Ok(());
            }
            // LD rr,(HL) / LD (HL),rr
            0x07 | 0x17 | 0x27 => {
                let a = self.reg_addr(self.hl);
                let v = self.rdw(a);
                self.set_rp(p, v);
                return Ok(());
            }
            0x0F | 0x1F | 0x2F => {
                let a = self.reg_addr(self.hl);
                let v = self.rp(p);
                self.wrw(a, v);
                return Ok(());
            }
            // LEA rr,IX+d / LEA rr,IY+d
            0x02 | 0x12 | 0x22 | 0x03 | 0x13 | 0x23 => {
                let d = self.fetch() as i8;
                let base = if op & 1 == 0 { self.ix } else { self.iy };
                let v = base.wrapping_add(d as i32 as u32);
                self.set_rp(p, v);
                return Ok(());
            }
            0x7D | 0x7E => return Ok(()), // stmix / rsmix
            _ => {}
        }
        match (x, z) {
            (1, 0) => {
                let v = self.inp(self.bc as u16);
                self.f = (self.f & CF) | szp(v);
                if y != 6 {
                    self.set_r(y, v);
                }
            }
            (1, 1) => {
                let v = if y == 6 { 0 } else { self.r(y) };
                self.out(self.bc as u16, v);
            }
            (1, 2) => {
                let v = self.rp(p);
                self.adc16(v, q == 0);
            }
            (1, 3) => {
                let a = self.imm_addr();
                if q == 0 {
                    let v = self.rp(p);
                    self.wrw(a, v);
                } else {
                    let v = self.rdw(a);
                    self.set_rp(p, v);
                }
            }
            (1, 4) => {
                let v = self.a;
                self.a = 0;
                self.sub8(v, false, true);
            }
            (1, 5) => {
                self.pc = self.pop24();
                if y == 1 {
                    // RETI
                }
            }
            (1, 6) => {}
            (1, 7) => match y {
                0 => self.i = self.a as u16,
                2 => {
                    self.a = self.i as u8;
                    self.f = (self.f & CF) | sz(self.a) | if self.iff { PF } else { 0 };
                }
                4 | 5 => {
                    // RRD / RLD
                    let a = self.reg_addr(self.hl);
                    let m = self.rd(a);
                    let (na, nm) = if y == 4 {
                        ((self.a & 0xF0) | (m & 0x0F), (self.a << 4) | (m >> 4))
                    } else {
                        ((self.a & 0xF0) | (m >> 4), (m << 4) | (self.a & 0x0F))
                    };
                    self.wr(a, nm);
                    self.a = na;
                    self.f = (self.f & CF) | szp(na);
                }
                _ => {}
            },
            (2, 0) if y >= 4 => {
                // LDI / LDD / LDIR / LDDR
                loop {
                    let s = self.reg_addr(self.hl);
                    let d = self.reg_addr(self.de);
                    let v = self.rd(s);
                    self.wr(d, v);
                    let (hl, de, bc) = (self.rp(2), self.rp(1), self.rp(0));
                    let (h2, d2) = if y & 1 == 0 { (hl.wrapping_add(1), de.wrapping_add(1)) } else { (hl.wrapping_sub(1), de.wrapping_sub(1)) };
                    self.set_rp(2, h2);
                    self.set_rp(1, d2);
                    self.set_rp(0, bc.wrapping_sub(1));
                    if y < 6 || self.rp(0) == 0 {
                        break;
                    }
                }
                self.f = (self.f & (SF | ZF | CF)) | if self.rp(0) != 0 { PF } else { 0 };
            }
            (2, 1) if y >= 4 => {
                // CPI / CPD / CPIR / CPDR
                loop {
                    let s = self.reg_addr(self.hl);
                    let v = self.rd(s);
                    let r = self.a.wrapping_sub(v);
                    let hl = self.rp(2);
                    self.set_rp(2, if y & 1 == 0 { hl.wrapping_add(1) } else { hl.wrapping_sub(1) });
                    let bc = self.rp(0).wrapping_sub(1);
                    self.set_rp(0, bc);
                    self.f = (self.f & CF)
                        | NF
                        | (r & SF)
                        | if r == 0 { ZF } else { 0 }
                        | ((self.a ^ v ^ r) & HF)
                        | if self.rp(0) != 0 { PF } else { 0 };
                    if y < 6 || self.rp(0) == 0 || r == 0 {
                        break;
                    }
                }
            }
            _ => return Err(format!("unsupported eZ80 instruction ED {op:02X}")),
        }
        Ok(())
    }

    // ---- I/O ----
    fn inp(&mut self, port: u16) -> u8 {
        match port & 0xFF {
            0x9E => self.port_c,
            0xA2 => self.port_d,
            _ => 0xFF,
        }
    }
    fn out(&mut self, _port: u16, _v: u8) {}

    // ---- MOS ----
    /// A 0-terminated string at a (24-bit)
    fn cstr(&self, a: u32) -> String {
        let mut s = String::new();
        let mut a = a & 0xFF_FFFF;
        loop {
            let c = self.peek(a);
            if c == 0 || c == 13 || s.len() > 255 {
                break;
            }
            s.push(c as char);
            a += 1;
        }
        s
    }

    fn sysvars_mode(&mut self) {
        let v = &self.vdp;
        let (w, h, cols, rows, colours, mode) = (v.width, v.height, v.cols as u8, v.rows as u8, v.colours, v.mode);
        self.poke_n(SYSVARS + 0x0F, w as u32, 2);
        self.poke_n(SYSVARS + 0x11, h as u32, 2);
        self.poke(SYSVARS + 0x13, cols);
        self.poke(SYSVARS + 0x14, rows);
        self.poke(SYSVARS + 0x15, colours);
        self.poke(SYSVARS + 0x27, mode);
    }

    /// A byte to the VDP (rst $10)
    pub fn vdu(&mut self, b: u8) -> Result<(), String> {
        let swaps = self.vdp.swaps;
        let ans = self.vdp.put(b)?;
        if self.vdp.vsync_due && self.vdp.cmd.is_empty() {
            self.vdp.vsync()?;
        }
        if self.vdp.swaps != swaps {
            self.vdp_held = true;
        }
        if let Some(a) = ans {
            if self.vdp_held {
                self.held.push(a);
            } else {
                self.answer(a);
            }
        }
        Ok(())
    }

    /// The VDP's answer in the MOS system variables.
    fn answer(&mut self, ans: Answer) {
        let flags = SYSVARS + 4;
        match ans {
            Answer::Cursor => {
                let (x, y) = (self.vdp.cx - self.vdp.vp.0, self.vdp.cy - self.vdp.vp.1);
                self.poke(SYSVARS + 7, x as u8);
                self.poke(SYSVARS + 8, y as u8);
                let f = self.peek(flags);
                self.poke(flags, f | 0x01);
            }
            Answer::Mode => {
                self.sysvars_mode();
                let f = self.peek(flags);
                self.poke(flags, f | 0x10);
            }
            Answer::Pixel => {
                let v = self.vdp.point_value;
                self.poke_n(SYSVARS + 0x0A, 0, 3);
                self.poke(SYSVARS + 0x16, v);
                let f = self.peek(flags);
                self.poke(flags, f | 0x04);
            }
            Answer::Poll => {
                let f = self.peek(flags);
                self.poke(flags, f | 0x08);
            }
        }
    }

    /// The FIL of handle h: objsize at +11, fptr at +17.
    fn fil(&mut self, h: u8) -> u32 {
        let a = FIL_BASE + h as u32 * 64;
        let (size, pos) = match self.mos.open.get(&h) {
            Some(f) => (self.mos.files.get(&f.path).map_or(0, |d| d.len()), f.pos),
            None => (0, 0),
        };
        self.poke_n(a + 11, size as u32, 4);
        self.poke_n(a + 17, pos as u32, 4);
        a
    }

    /// rst $08: the MOS API function A.
    fn mos_call(&mut self) -> Result<(), String> {
        let func = self.a;
        let hl = self.hl & 0xFF_FFFF;
        let de = self.de & 0xFF_FFFF;
        let c = self.c();
        match func {
            0x05 => {
                // mos_del: HL = name
                let p = self.mos.path(&self.cstr(hl));
                self.a = match self.mos.find(&p) {
                    Some(k) => {
                        self.mos.files.remove(&k);
                        self.mos.keep_folder(&k);
                        0
                    }
                    None if self.mos.is_dir(&p) && !p.is_empty() => {
                        // a folder: only an empty one
                        let lo = p.to_ascii_lowercase();
                        let full = self.mos.files.keys().chain(&self.mos.made);
                        if full.clone().any(|k| k.to_ascii_lowercase().starts_with(&(lo.clone() + "/"))) {
                            7
                        } else {
                            self.mos.made.retain(|k| k.to_ascii_lowercase() != lo);
                            0
                        }
                    }
                    None => 4,
                };
            }
            0x03 => {
                // mos_cd: HL = path
                let p = self.mos.path(&self.cstr(hl));
                self.a = if self.mos.is_dir(&p) {
                    self.mos.cwd = p;
                    0
                } else {
                    5
                };
            }
            0x06 => {
                // mos_ren: HL = from, DE = to (a file or a folder)
                let (a, b) = (self.mos.path(&self.cstr(hl)), self.mos.path(&self.cstr(de)));
                let same = a.eq_ignore_ascii_case(&b);
                self.a = if !same && (self.mos.find(&b).is_some() || self.mos.is_dir(&b)) {
                    8
                } else if let Some(k) = self.mos.find(&a) {
                    let d = self.mos.files.remove(&k).unwrap();
                    self.mos.files.insert(b, d);
                    self.mos.keep_folder(&k);
                    0
                } else if self.mos.is_dir(&a) {
                    let moved = |k: &String| match k.get(..a.len()) {
                        Some(h) if h.eq_ignore_ascii_case(&a) && (k.len() == a.len() || k.as_bytes()[a.len()] == b'/') => {
                            format!("{b}{}", &k[a.len()..])
                        }
                        _ => k.clone(),
                    };
                    self.mos.files = self.mos.files.drain().map(|(k, d)| (moved(&k), d)).collect();
                    self.mos.made = self.mos.made.iter().map(moved).collect();
                    0
                } else {
                    4
                };
            }
            0x07 => {
                // mos_mkdir: HL = path
                let p = self.mos.path(&self.cstr(hl));
                let up = p.rsplit_once('/').map_or("", |(d, _)| d);
                self.a = if self.mos.find(&p).is_some() || self.mos.is_dir(&p) {
                    8
                } else if !self.mos.is_dir(up) {
                    5
                } else {
                    self.mos.made.insert(p);
                    0
                };
            }
            0x9E => {
                // ffs_getcwd: HL = buffer, BC = its size
                let s = format!("/{}", self.mos.cwd);
                for (k, b) in s.bytes().chain([0]).enumerate() {
                    self.poke(hl + k as u32, b);
                }
                self.a = 0;
            }
            0x08 => {
                self.ix = SYSVARS;
                self.a = 0;
            }
            0x0A => {
                // mos_fopen: HL = name, C = mode -> A = handle (0: failed)
                let p = self.mos.path(&self.cstr(hl));
                let found = self.mos.find(&p);
                let write = c & 0x02 != 0;
                let path = match (found, c) {
                    (Some(k), m) if m & 0x08 != 0 => {
                        self.mos.files.insert(k.clone(), vec![]);
                        Some(k)
                    }
                    (Some(k), _) => Some(k),
                    (None, m) if m & 0x0C != 0 => {
                        let dir = p.rsplit_once('/').map_or("", |(d, _)| d);
                        if self.mos.is_dir(dir) {
                            self.mos.files.insert(p.clone(), vec![]);
                            Some(p)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                self.a = match path {
                    Some(path) => {
                        let h = (1..=255u8).find(|h| !self.mos.open.contains_key(h)).unwrap_or(0);
                        if h != 0 {
                            self.mos.open.insert(h, OpenFile { path, pos: 0, write });
                        }
                        h
                    }
                    None => 0,
                };
            }
            0x0B => {
                // mos_fclose: C = handle (0: all)
                if c == 0 {
                    self.mos.open.clear();
                } else {
                    self.mos.open.remove(&c);
                }
                self.a = 0;
            }
            0x0C => {
                // mos_fgetc: C = handle -> A, carry at the end
                let (v, end) = match self.mos.open.get_mut(&c) {
                    Some(f) => {
                        let d = &self.mos.files[&f.path];
                        if f.pos < d.len() {
                            f.pos += 1;
                            (d[f.pos - 1], f.pos >= d.len())
                        } else {
                            (0, true)
                        }
                    }
                    None => (0, true),
                };
                self.a = v;
                self.f = if end { self.f | CF } else { self.f & !CF };
            }
            0x0D => {
                // mos_fputc: C = handle, B = byte
                let b = self.b();
                if let Some(f) = self.mos.open.get_mut(&c) {
                    let d = self.mos.files.get_mut(&f.path).unwrap();
                    if f.pos >= d.len() {
                        d.resize(f.pos + 1, 0);
                    }
                    d[f.pos] = b;
                    f.pos += 1;
                }
            }
            0x0E => {
                // mos_feof
                self.a = match self.mos.open.get(&c) {
                    Some(f) => (f.pos >= self.mos.files[&f.path].len()) as u8,
                    None => 1,
                };
            }
            0x10 => {
                // mos_oscli: HL = command
                let cmd = self.cstr(hl);
                self.mos.commands.push(cmd.clone());
                let mut words = cmd.split_whitespace();
                self.a = match (words.next().map(|w| w.to_ascii_lowercase()), words.next()) {
                    (Some(w), Some(d)) if w == "cd" => {
                        let p = self.mos.path(d);
                        if self.mos.is_dir(&p) {
                            self.mos.cwd = p;
                            0
                        } else {
                            5
                        }
                    }
                    (Some(w), None) if w == "cd" => 0,
                    _ => 0,
                };
            }
            0x14 => {
                // mos_setintvector: E = vector, HL = handler -> HL = the previous one
                let e = self.de as u8;
                if e == VBLANK_VECTOR {
                    let prev = self.mos.vblank_handler.unwrap_or(MOS_VBLANK);
                    self.mos.vblank_handler = if hl == MOS_VBLANK { None } else { Some(hl) };
                    self.hl = prev;
                } else {
                    return Err(format!("mos_setintvector: vector ${e:02X} is not known to the test MOS"));
                }
            }
            0x19 => {
                // mos_getfil: C = handle -> HL = FIL
                self.hl = self.fil(c);
            }
            0x1A | 0x1B => {
                // mos_fread / mos_fwrite: C = handle, HL = buffer, DE = count -> DE = done
                let n = de as usize;
                let mut done = 0;
                if let Some(f) = self.mos.open.get_mut(&c) {
                    let d = self.mos.files.get_mut(&f.path).unwrap();
                    if func == 0x1A {
                        done = n.min(d.len().saturating_sub(f.pos));
                        let bytes = d[f.pos..f.pos + done].to_vec();
                        f.pos += done;
                        for (k, b) in bytes.into_iter().enumerate() {
                            self.mem[(hl as usize + k) & 0xFF_FFFF] = b;
                        }
                    } else if f.write {
                        if d.len() < f.pos + n {
                            d.resize(f.pos + n, 0);
                        }
                        for k in 0..n {
                            d[f.pos + k] = self.mem[(hl as usize + k) & 0xFF_FFFF];
                        }
                        f.pos += n;
                        done = n;
                    }
                }
                self.cycles += done as u64;
                self.de = done as u32;
                self.a = 0;
            }
            0x1C => {
                // mos_flseek: C = handle, HLU:HL + E << 24 = position
                let pos = hl as usize | (self.de as u8 as usize) << 24;
                self.a = match self.mos.open.get_mut(&c) {
                    Some(f) => {
                        f.pos = pos;
                        let d = self.mos.files.get_mut(&f.path).unwrap();
                        if f.write && d.len() < pos {
                            d.resize(pos, 0);
                        }
                        0
                    }
                    None => 9,
                };
            }
            0x1D => {
                // mos_setkbvector: HL = handler (0: none)
                self.mos.kb_handler = if hl == 0 { None } else { Some(hl) };
            }
            0x1E => {
                self.ix = KBMAP;
                self.a = 0;
            }
            0x91 => {
                // ffs_dopen: HL = DIR, DE = path
                let p = self.mos.path(&self.cstr(de));
                if !self.mos.is_dir(&p) {
                    self.a = 5;
                } else {
                    let prefix = if p.is_empty() { String::new() } else { p.clone() + "/" };
                    let mut entries: Vec<(String, bool, usize)> = vec![];
                    for (k, d) in &self.mos.files {
                        if let Some(rest) = k.strip_prefix(&prefix) {
                            match rest.split_once('/') {
                                Some((dir, _)) => {
                                    if !entries.iter().any(|e| e.0 == dir) {
                                        entries.push((dir.to_string(), true, 0));
                                    }
                                }
                                None => entries.push((rest.to_string(), false, d.len())),
                            }
                        }
                    }
                    for k in &self.mos.made {
                        if let Some(rest) = k.strip_prefix(&prefix) {
                            let dir = rest.split('/').next().unwrap();
                            if !entries.iter().any(|e| e.0 == dir) {
                                entries.push((dir.to_string(), true, 0));
                            }
                        }
                    }
                    entries.sort();
                    self.mos.dirs.insert(hl, (entries, 0));
                    self.a = 0;
                }
            }
            0x92 => {
                self.mos.dirs.remove(&hl);
                self.a = 0;
            }
            0x93 => {
                // ffs_dread: HL = DIR, DE = FILINFO (fsize 0, fdate 4, ftime 6, fattrib 8, fname 22)
                let entry = match self.mos.dirs.get_mut(&hl) {
                    Some((list, i)) => {
                        let e = list.get(*i).cloned();
                        *i += 1;
                        e
                    }
                    None => None,
                };
                for k in 0..278 {
                    self.poke(de + k, 0);
                }
                if let Some((name, dir, size)) = entry {
                    self.poke_n(de, size as u32, 4);
                    self.poke(de + 8, if dir { 0x10 } else { 0x20 });
                    for (k, b) in name.bytes().enumerate() {
                        self.poke(de + 22 + k as u32, b);
                    }
                }
                self.a = 0;
            }
            f => return Err(format!("MOS function ${f:02X} is not known to the test MOS")),
        }
        Ok(())
    }
}
