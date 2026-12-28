===============================================================================
  LZ80N for the Agon @VERSION@  --  The simplicity of Lua. The power of the eZ80.
  Package: @PLATFORM@
===============================================================================

LZ80N is a statically typed, Lua-inspired programming language for the
Agon Light and the Agon Console8. The compiler, lz80nc, turns LZ80N source
code into native eZ80 machine code and writes a MOS executable (.bin) that
runs on the Agon or in an emulator. No interpreter, no virtual machine, no
garbage collector.


CONTENTS
--------
  1. What is in this package
  2. Installation (Windows, macOS, Linux; x64 and ARM64)
  3. Your first program
  4. Running a program (Agon, emulator)
  5. Compiler command line
  6. The language in one page
  7. Examples
  8. Troubleshooting
  9. Licence


1. WHAT IS IN THIS PACKAGE
--------------------------

  lz80nc / lz80nc.exe        the LZ80N compiler (with a built-in eZ80 assembler)
  docs/manual-en.pdf         Programmer's manual (English)
  docs/manual-hu.pdf         Programozói kézikönyv (magyar)
  docs/*.md                  the same manuals and the technical specification
                             as Markdown text
  examples/                  30 example programs, their pictures and
                             the include files of modules.lz80n (lib/)
  agon/lz80n/                the compiler and the LZ80N IDE that run on the
                             Agon itself: copy the folder to the SD card,
                             then cd lz80n, load ide.bin, run;
                             the example programs are in it too;
                             see agon/lz80n/README.txt
  agon/bin/ac.bin            AC, the Agon Commander: a file manager with two
                             panels; copy it into the bin folder of the SD
                             card, then type  ac  at the MOS prompt
  agon/lz80n/ac/             the source of AC (ac.lz80n is the main file)
  README.txt                 this file
  CHANGELOG.md               what is new in each version
  LICENSE                    LZ80N licence (MIT)

The packages:

  lz80n-@VERSION@-windows-x64.zip      Windows 10/11, Intel/AMD 64-bit
  lz80n-@VERSION@-windows-arm64.zip    Windows 11 on ARM (Snapdragon etc.)
  lz80n-@VERSION@-macos-x64.tar.gz     macOS on Intel Macs
  lz80n-@VERSION@-macos-arm64.tar.gz   macOS on Apple Silicon (M1/M2/M3/M4)
  lz80n-@VERSION@-linux-x64.tar.gz     Linux, Intel/AMD 64-bit (glibc 2.35+)
  lz80n-@VERSION@-linux-arm64.tar.gz   Linux on ARM64 (Raspberry Pi 4/5 with a
                                       64-bit OS, ARM servers; glibc 2.35+)
  lz80n-@VERSION@-agon-sdcard.zip      only the Agon's own compiler, the
                                       LZ80N IDE and AC (agon/ above):
                                       unpack it onto the SD card


2. INSTALLATION
---------------

Unpack the archive anywhere. Nothing else is needed: the compiler has its
own assembler. To call lz80nc from any folder, add the folder to your PATH
(optional).

Windows (x64 and ARM64)
  1. Right-click the .zip -> Extract All..., e.g. to C:\LZ80N
  2. Open PowerShell or Command Prompt in that folder:
         cd C:\LZ80N
         .\lz80nc --version
  3. Optional, PATH: Start -> "Edit environment variables for your account"
     -> Path -> New -> C:\LZ80N
  * If SmartScreen warns about an unknown publisher: "More info" ->
    "Run anyway" (the programs are not code-signed).
  * Windows on ARM: lz80nc is a native ARM64 program.

macOS (Intel and Apple Silicon)
  1. Unpack:
         tar xzf lz80n-@VERSION@-macos-arm64.tar.gz      (or -macos-x64)
         cd lz80n-@VERSION@-macos-arm64
  2. The programs are not notarised, so remove the download quarantine once:
         xattr -dr com.apple.quarantine .
  3. Check:
         ./lz80nc --version
  4. Optional, PATH (zsh):
         echo 'export PATH="$PATH:'"$PWD"'"' >> ~/.zshrc
  * Pick the package that matches your Mac: Apple menu -> About This Mac ->
    "Chip: Apple ..." = arm64, "Processor: Intel ..." = x64.

Linux (x64 and ARM64)
  1. Unpack:
         tar xzf lz80n-@VERSION@-linux-x64.tar.gz        (or -linux-arm64)
         cd lz80n-@VERSION@-linux-x64
  2. Check:
         ./lz80nc --version
  3. Optional, PATH (bash):
         echo 'export PATH="$PATH:'"$PWD"'"' >> ~/.bashrc
  * `uname -m` tells your platform: x86_64 = x64, aarch64 = arm64.
  * The programs need glibc 2.35 or newer (Ubuntu 22.04, Debian 12,
    Fedora 36 and later).


3. YOUR FIRST PROGRAM
---------------------

Save this as hello.lz80n:

    -- my first LZ80N program
    ink(BRIGHT_YELLOW)
    print("Hello, Agon!")

    for i = 1, 10 do
        ink(i)
        print("line ", i, ": ", i * i)
    end

Compile it:

    lz80nc hello.lz80n          (Windows: lz80nc.exe hello.lz80n)

This writes hello.asm (the generated assembly) and hello.bin (the program).
Or try an example from the package:

    lz80nc examples/shooter.lz80n


4. RUNNING A PROGRAM
--------------------

Agon Light, Agon Light 2, Agon Console8 (MOS 3)
  Copy the .bin file to the SD card, then at the MOS prompt:
      load hello.bin
      run
  (or copy it into the bin folder of the SD card and type its name).

Fab Agon Emulator  -- https://github.com/tomm/fab-agon-emulator
  Use the folder of the .bin as the emulator's SD card (--sdcard FOLDER),
  then the same commands.

When the program ends it returns to MOS.


5. COMPILER COMMAND LINE
------------------------

    lz80nc <input.lz80n> [options]

    -o FILE          output .bin file (default: next to the source)
    -S               stop after writing the assembly (.asm)
    -O0              no peephole optimisation
    --sym            also write a symbol file (.sym)
    --export-selfhost DIR
                     the compiler and the LZ80N IDE for the Agon (see agon/)
    -V, --version    print the version
    -h, --help       short help

Errors look like  file.lz80n:12:5: error: message  and the compiler reports
as many as it can find in one run. Relative asset paths (PNG files) are
relative to the source file. An input ending in .asm is assembled as it is.


6. THE LANGUAGE IN ONE PAGE
---------------------------

(The manuals in docs/ explain everything in detail, with examples.)

    -- comment
    byte lives = 3                 -- 0..255
    sbyte dx = -1                  -- -128..127
    word score = 0                 -- 0..65535
    sword speed = -300             -- -32768..32767
    fixed angle = 1.5              -- 8.8 fixed point, -128..127.99
    long big = 2000000000          -- 32-bit
    fixed16 x = 1000.0001          -- 16.16 fixed point
    bool alive = true
    string name = "Ann"            -- up to 64 characters
    const MAX = 10                 -- compile-time constant

    byte map[24][32]               -- arrays, up to 4 dimensions
    byte table[] = {1, 2, 4, 8}    -- with an initialiser list
    far byte level[40000]          -- big data outside the 64 KB data segment
    include "lib/enemies.lz80n"    -- another source file (top level, once)

    if score > 100 and alive then ... elseif ... else ... end
    while lives > 0 do ... end
    for i = 0, 9 do ... end        -- also: for i = 10, 0, -2 do
    score += 10                    -- also -= *= /= %= &= |= <<= >>=

    function add(word a, word b) -> word
        return a + b
    end

    function fact(word n) -> word  -- recursion works
        if n <= 1 then return 1 end
        return n * fact(n - 1)
    end

    class Enemy                    -- structs and classes with methods
        word x
        word y
        function move()
            self.y += 1
        end
    end
    Enemy enemies[8]
    enemies[0].move()

    interrupt frame                -- runs 60 times a second
        ...
    end

Built-in and library functions (selection):
    text      print write at ink cls
    input     key(KEY_SPACE) kempston() any_key() wait_key()
    time      vsync() pause(n) frames() random(n) seed(n)
    math      abs min max clamp sqrt sin cos atan2 round
    strings   len sub find val str asc chr upper lower  ..  (concatenation)
    graphics  layer2_clear layer2_flip plot point hline vline
              line rect fill_rect circle fill_circle ellipse fill_ellipse
              triangle fill_triangle rgb draw_image draw_image_part
              layer2_mode(L2_256 / L2_320 / L2_640) layer2_width layer2_height
    sprites   asset sheet = "ships.png"   sprite_load(0, sheet)
              sprite[n].position(x, y)  sprite[n].show(pattern)
              sprite[n].compose(cols, rows)  sprite[n].attach(dx, dy, pattern)
    pictures  asset pic = image("title.png")   draw_image(pic, x, y)
    palette   palette palette9 rgb9
    sound     beep tone noise volume sound_off play play_loop playing
    files     file_open file_read file_write file_close file_exists ...
    memory    memory[a] dma_copy dma_fill addr  asm ... end

The code may be larger than 64 KB (ADL mode); variables, strings and the
stack share one 64 KB data segment, and far arrays hold big data.


7. EXAMPLES
-----------

In examples/ (compile any of them with lz80nc examples/NAME.lz80n):

    hello      numbers, functions, for loops, colours
    move       keyboard and joystick
    classes    structs, classes, methods, arrays of objects
    inherit    constructors, inheritance, functions returning structs
    text       text output and its 16 colours
    strings    string functions, a scrolling ticker
    math       fixed point, sin/cos/atan2/sqrt, double buffering
    layer2     drawing, text and sprites over the graphics
    shapes     circles and ellipses, clipping
    palette    colour cycling
    hires      the 320x240 and 640x240 screens
    sound      background music, sound effects
    sprites    sprites from a PNG
    images     PNG pictures with transparency
    tiles      a map drawn from the tiles of one picture
    tables     array initialisers
    life       Game of Life on a 2-D array
    banks      far arrays: a 16 KB cave map outside the data segment
    modules    a program in several files (include)
    bignum     long and fixed16: big numbers, a cannonball's path
    recursion  a fractal tree, the Towers of Hanoi
    editor     a little text editor with 80 columns
    shooter    a little space shooter (O/P/Q/A or joystick, SPACE to fire)


8. TROUBLESHOOTING
------------------

  macOS: "cannot be opened because the developer cannot be verified"
      Run  xattr -dr com.apple.quarantine .  in the package folder.
  Linux: "Permission denied"
      chmod +x lz80nc
  "the data (variables, arrays, strings) and the stack do not fit in the
  64K data segment"
      Move big tables into far arrays.
  The program does not start on the Agon
      LZ80N is built and tested for MOS 3; the MOS command `version`
      shows which MOS the machine has.


9. LICENCE
----------

LZ80N is free software under the MIT licence (see LICENSE).
