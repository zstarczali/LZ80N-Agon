# Self-hosting: LZ80N written in LZ80N

The compiler written in LZ80N runs on the Agon itself, with an IDE. The
Rust compiler (`lz80nc`) is the stage-0 compiler that builds it.

| Part | State |
|---|---|
| Built-in eZ80 assembler + MOS executables (`compiler/src/asm/`) | done |
| Files on the SD card (`file_*` module, MOS API) | done |
| Lexer (`lexer.lz80n`) | done: same tokens as `compiler/src/lexer.rs` |
| Parser (`parser.lz80n`, `parser_core.lz80n`) | done: same tree as `compiler/src/parser.rs` |
| Assembler (`asm.lz80n`) | done: same `.bin` as `compiler/src/asm/` |
| Code generation (`codegen.lz80n`) | the whole language, the standard modules, assets |
| Assets (`assets.lz80n`) | done: PNG converted like `compiler/src/assets.rs` |
| The LZ80N IDE (`ide.lz80n`) | a full-screen editor with menus, tabs, undo, find and replace, the mouse, selections, highlighting, Build -> Compile |

The compiler on the Agon takes programs of up to 8000 tokens, 5200 syntax
tree nodes and 1500 names: its own sources are larger, so it does not
compile itself there (the bootstrap tests are ignored).

## The stages

Each stage is a MOS program; with `chain.on` in the folder each one starts
the next (`file_run`):

1. `lexer.bin`: reads `in.lz80n` (and its includes), writes `tokens.bin`.
   The standard modules come lexed by the export (`lib/lib_*.tok`) and are
   copied between two file records instead of being lexed again. When the
   program declares assets it writes `assets.on`.
2. `assets.bin` (only with assets): finds the `asset` declarations in
   `tokens.bin` and converts the files like `compiler/src/assets.rs`: PNG
   sheets to 16x16 patterns, PNG pictures to RGBA2222 rows (`a_NAME.bin`).
   Its own PNG decoder: zlib inflate (stored, fixed and dynamic Huffman
   blocks, a 32K window in a `far` array) streamed into the row unfilter
   (all five filters), every colour type and bit depth, `PLTE` and `tRNS`;
   not interlaced files. Errors: `assets.err`.
3. `codegen.bin`: parses `tokens.bin` (`parser_core.lz80n`) and writes the
   eZ80 assembly to `out.asm`. The runtime comes from the files in `lib/`:
   its core (the startup code, the routines and their variables, the same
   at `$040000` in every program) assembled once by `lz80nc` as
   `rt_core.bin`, with `rt_core.asm` that takes it in and gives the
   addresses of its names, and `rt_link.asm`, the table through which the
   core reaches the program (`__main`, the stack, the hooks); the optional
   parts as text (`rt_long.asm`, `rt_spr.asm`, ...: from
   `compiler/src/runtime_agon.rs` and `runtime.rs`). The modules come
   from `lib/lib_*.lz80n`. Only the functions the program can call are
   compiled. Errors: `codegen.err` (`error LINE:COL message`).
4. `asm.bin`: assembles `out.asm` into the program, named after the
   source in `ide.on` and next to it (`examples/christmas.lz80n` ->
   `examples/christmas.bin`), `out.bin` without it (errors: `asm.err`,
   `LINE: message`). The same subset as the Rust assembler: the eZ80
   instructions in ADL mode with the `.SIS` / `.LIL` suffixes (`.SIS`
   added to 16-bit memory accesses as the Rust assembler does), labels and
   `.local` labels, `equ`, `ORG`, `DB DW DL DS ALIGN ASSERT`, `INCBIN`.
   One pass that keeps the lines with forward references and assembles
   them again at the end; when that is not enough, a layout pass, then
   final passes until no symbol changes. The image is kept in three `far`
   arrays and written with 24-bit block copies.

`build.log` has the messages of the stages with their times; they also
appear on the screen. With `run.on` the stages start the program at the end;
with `ide.on` they go back to the IDE. When the IDE started the compile,
`asm.bin` also puts a marker and the IDE's name at `$0AF100` (in the memory
the runtime keeps for `rt_run`) and writes `ide.ret`: at its end the
program (`rt_exit`) asks for a key and starts `ide.bin` again, which
leaves out the splash screen. A program started by MOS clears the marker.

The code generator does not copy `compiler/src/codegen.rs` instruction for
instruction: it makes simpler code (no optimisation) with the same labels
(`g_ p_ l_ f_ s_`), calling convention and runtime, so `asm` blocks and the
standard modules work unchanged.

The self-hosted sources must not contain the words that pull in a module
(`plot`, `rect`, `sprite` ...), not even in comments, or the module is
compiled into them; where they need such a word they write it with a `|`
(`"p|lot"`) and drop the bar at run time.

## ide.lz80n: the LZ80N IDE

`ide.bin` works in the 640x240 16-colour mode (80 x 30 characters), or
in 640x480 (80 x 60): EXTEND + 5 changes it, `ide.cfg` keeps it. The
screen is kept in a shadow (characters and colours) and only the changed
cells are sent to the VDP; scrolling uses the VDP's own scroll (a text
viewport and `VDU 23,7`). Keys come from MOS's keyboard event handler into
a ring buffer (ASCII code, modifiers, virtual key); Ctrl + a key is an
EXTEND command. The mouse is the VDP's pointer, read from the MOS system
variables.

* A menu bar (File, Edit, Search, Build, Help) with the tabs of up to 4
  open files, line numbers, a scroll bar, a status line and syntax
  highlighting (keywords, types, calls, numbers, strings, comments, `asm`
  blocks).
* Up to 2000 lines in a file; the open files share 2560 chunks of 64
  bytes for their lines (a line takes 1 to 4: about 2500 lines of usual
  length together); a file loaded in part is neither saved nor compiled; undo and redo (4 KB of changes);
  find and replace; the definition of a word and the list of functions;
  bookmarks; selections with the keys and the mouse; copy, cut, paste;
  indent, unindent, comment; format the code.
* Build -> Compile saves the files with changes and `in.lz80n`, writes the
  session (`ide.ses`: the open files and their cursors; a new file's text
  in `ide.t0`..`ide.t3`), `ide.on` and `chain.on`, then starts
  `lexer.bin`. The IDE comes back with the result in the status line and
  puts the cursor on the line of an error.
* File -> Open is a file browser (`file_opendir` / `file_readdir`).
* Help -> Language manual: the language help in the text area. The export
  writes it to `lib/help/` (`compiler/src/helpfiles.rs`), laid out for 80
  columns in ASCII letters, a file for each topic, and only the topic on the
  screen is in memory (at most 24 KB and 600 lines). `00.txt` is the
  contents, then come the reference (`docs/help/*.md`) and the chapters of
  `docs/manual-en.md` without the parts about the PC; `99.txt` is the index
  of all words, `words.txt` says in which topic and line a word is
  described. Left / right: the previous / next topic, ENTER opens what the
  line names, Backspace goes back, C contents, I index, F finds a text in all
  topics, N again. F1 opens the help of the word under the cursor.
* A splash screen with the version (`lib/version.txt`).
* `project.lz80n` (included): projects, export, find in all files, the file
  that a line names. A project file (`NAME.prj`) is text: `LZ80N project`,
  `main=FILE`, then `text=FILE` and `line=N` for each open file, and `front=N`.
  FILE begins at the project's folder; with a `:` in front, at the IDE's. The
  project's name is the last line of `ide.ses`. `ide.exp` exists while a
  program is compiled for export; `ide.view` while a picture or a sound is
  shown, by a small program written into `in.lz80n`.
* `complete.lz80n` (included; the same file for the Next and the Agon): finishing
  names (EXT SPACE; TAB on the Agon) and the hint in the status line. The names
  of the library come from `lib/help/names.txt` (`compiler/src/helpfiles.rs`),
  loaded into the memory of the manual's topic; what the included files define
  is put behind them. The list uses the arrays of the file browser, so that no
  more far memory is needed.
* `IDE_VERSION` in `ide.lz80n` is the IDE's version, independent of the
  language's (`lib/version.txt`).
* `ide.key`: when it exists its bytes are the keys (`$80` + a letter =
  EXTEND + that letter) and the IDE ends at its end; the tests drive the
  IDE this way.

## Running it on the Agon

```
lz80nc --export-selfhost DIR
```

writes everything into DIR: `lexer.bin`, `codegen.bin`, `assets.bin`,
`asm.bin`, `ide.bin` (built from these sources), `lib/` (the runtime and
module files, the manual, `version.txt`), `src/` (the sources themselves),
`chain.on` and `README.txt`. Copy DIR to the SD card, then at the MOS
prompt:

```
cd lz80n
load ide.bin
run
```

and Build -> Compile from there; or without the IDE: save the program as
`in.lz80n`, then `load lexer.bin` and `run`.

## Speed

In the built-in emulator (18.432 MHz, files at no cost) a small program
(`examples/strings.lz80n`) takes: lexer 0.14 s, code generator 0.29 s,
assembler 0.78 s (2.2 s while the whole runtime was assembled with every
program). `cargo test --release ez80_bench_selfhost -- --ignored
--nocapture` prints the cycles of each stage, `selfhost_profile` where a
stage spends them.

## Tests

* `selfhost_lexer_matches_rust`, `selfhost_parser_matches_rust`: the
  tokens and the tree of the examples, the standard modules, the
  self-hosted sources and edge cases (every error) are the same as the
  Rust lexer's and parser's;
* `selfhost_asm_matches_rust`, `selfhost_asm_all_instruction_forms`,
  `selfhost_asm_errors`, `selfhost_asm_forward_refs`: the assembler makes
  the same `.bin` as the Rust assembler, for every instruction form of the
  encoder's test table, with the same errors;
* `selfhost_codegen_runs_like_rust`, `selfhost_codegen_strings_long_far_files`,
  `selfhost_codegen_structs`, `selfhost_codegen_arrays_strings`,
  `selfhost_codegen_fixed`, `selfhost_codegen_interrupts`,
  `selfhost_codegen_layer2`, `selfhost_codegen_assets`: programs compiled
  both ways print the same, draw the same and send the same VDP commands in
  the emulator;
* `selfhost_assets_match_rust`: the same patterns and pictures as
  `compiler/src/assets.rs` from many PNG files (every colour type and bit
  depth, every row filter, every deflate block type, transparency);
* `ez80_selfhost_pipeline`: the whole chain on examples, the same `out.bin`
  as the Rust assembler makes from `out.asm`;
* `selfhost_ide_*` (`tests_ide.rs`): the IDE driven by `ide.key` scripts:
  typing, selections, undo, files and tabs, find and replace, navigation,
  formatting, scrolling, the file browser, the manual, the splash screen,
  and `selfhost_ide_chain`: the IDE -> lexer -> codegen -> asm -> IDE
  round trip.
