//! Standard library modules written in LZ80N itself. A module is compiled
//! in front of the user program when the program refers to it.

/// The palette module on the Agon: a colour is set with VDU 19 (index, 255,
/// R, G, B) whichever layer is named; the Agon has one palette, so
/// palette_select does nothing.
pub const PALETTE_AGON: &str = r#"
const PAL_ULA = 0
const PAL_LAYER2 = 1
const PAL_SPRITES = 2
const PAL_TEXT = 3
const PAL_ULA_2 = 4
const PAL_LAYER2_2 = 5
const PAL_SPRITES_2 = 6
const PAL_TEXT_2 = 7

-- VDU 19, index, 255, r, g, b
function pal_vdu(byte index, byte r, byte g, byte b)
    asm
        ld a,19
        call rt_vdu
        ld a,(p_pal_vdu_index)
        call rt_vdu
        ld a,255
        call rt_vdu
        ld a,(p_pal_vdu_r)
        call rt_vdu
        ld a,(p_pal_vdu_g)
        call rt_vdu
        ld a,(p_pal_vdu_b)
        call rt_vdu
    end
end

function palette(byte layer, byte index, byte colour)
    pal_vdu(index, (colour >> 5) * 36, (colour >> 2 & 7) * 36, (colour & 3) * 85)
end

function palette9(byte layer, byte index, word colour)
    pal_vdu(index, byte(colour >> 6 & 7) * 36, byte(colour >> 3 & 7) * 36, byte(colour & 7) * 36)
end

function palette_select(byte layer, bool second)
end

-- r, g, b 0..7 -> 9-bit RRRGGGBBB
function rgb9(byte r, byte g, byte b) -> word
    return word(r & 7) << 6 | (g & 7) << 3 | b & 7
end
"#;

/// Sound: 9 channels on the VDP's audio system, in three groups of three
/// (channel = group * 3 + voice) with the registers of a three-voice sound
/// chip (`ay_write`, mapped to VDP audio channels by `rt_ay_write`). beep
/// and play are non-blocking and run in the background driver `sound_tick`,
/// which `vsync()` calls. Notes: n = octave * 12 + semitone (A4 = 57).
pub const SOUND: &str = r#"
byte snd_mixer[3]
byte snd_mode[9]          -- 0 idle, 1 beep, 2 tune, 3 looping tune
byte snd_timer[9]
byte snd_pos[9]
byte snd_oct[9]
byte snd_dur[9]
byte snd_vol[9]
byte snd_dec[9]           -- ~n: a note's volume drops by 1 every n frames (0: held)
byte snd_dc[9]            -- frames to the next drop
byte snd_cv[9]            -- the sounding note's volume
byte snd_buf[2304]        -- 9 x 256: a copy of each channel's tune

-- silence everything and stop all tunes
function sound_reset()
    for ch = 0, 8 do
        snd_mode[ch] = 0
    end
    for c = 0, 2 do
        snd_mixer[c] = 0x3F
        ay_write(c, 7, 0x3F)
        for v = 0, 2 do
            ay_write(c, 8 + v, 0)
        end
    end
end

sound_reset()

-- mixer: tone and/or noise on a channel
function sound_mix(byte ch, bool tone_on, bool noise_on)
    byte chip = ch / 3
    byte v = ch % 3
    byte m = snd_mixer[chip] | 9 << v
    if tone_on then m = m & ~(1 << v) end
    if noise_on then m = m & ~(8 << v) end
    snd_mixer[chip] = m
    ay_write(chip, 7, m)
end

-- tone with a period (frequency = 109375 / period Hz)
function tone(byte ch, word period)
    byte chip = ch / 3
    byte v = ch % 3
    ay_write(chip, v * 2, byte(period))
    ay_write(chip, v * 2 + 1, byte(period >> 8) & 15)
    sound_mix(ch, true, false)
end

-- noise (period 0..31; one noise setting for the three voices of a group)
function noise(byte ch, byte period)
    ay_write(ch / 3, 6, period & 31)
    sound_mix(ch, false, true)
end

function volume(byte ch, byte v)
    ay_write(ch / 3, 8 + ch % 3, v & 15)
end

function sound_off(byte ch)
    snd_mode[ch] = 0
    volume(ch, 0)
    sound_mix(ch, false, false)
end

-- play a note for a number of frames (does not wait)
function beep(byte ch, byte note, byte frames)
    snd_mode[ch] = 0
    tone(ch, note_period(note))
    volume(ch, 12)
    snd_timer[ch] = frames
    snd_mode[ch] = 1
end

-- play a tune in the background: notes c d e f g a b (+ # or - ), r = rest,
-- an optional length in frames after a note (c8), o4 octave, > < octave
-- up / down, l10 default length, v12 volume; other characters are skipped
function play(byte ch, string tune)
    snd_mode[ch] = 0
    dma_copy(addr(tune), addr(snd_buf[word(ch) << 8]), word(len(tune)) + 1)
    snd_pos[ch] = 0
    snd_oct[ch] = 4
    snd_dur[ch] = 10
    snd_vol[ch] = 12
    snd_dec[ch] = 0
    snd_timer[ch] = 0
    sound_mix(ch, true, false)
    snd_mode[ch] = 2
end

-- the waveform of a channel's tone: 0 square (the default), 1 triangle,
-- 2 sawtooth, 3 sine
byte snd_wch
byte snd_ww
function sound_wave(byte ch, byte w)
    snd_wch = ch
    snd_ww = w & 3
    asm
            ld a,(g_snd_wch)
            ld e,a
            ld d,0
            ld hl,rt_snd_tw
            add hl,de
            ld a,(g_snd_ww)
            ld (hl),a
            ld hl,rt_snd_lw         ; sent again at the next change
            add hl,de
            ld (hl),$FE
    end
end

function play_loop(byte ch, string tune)
    play(ch, tune)
    snd_mode[ch] = 3
end

function playing(byte ch) -> bool
    return snd_mode[ch] ~= 0
end

-- ---- background driver (run by vsync) ----

byte snd_ch
byte snd_chip
byte snd_v
byte snd_wraps
byte snd_semi
word snd_bufp

-- every channel: count down the note, or read the next tune commands
function sound_tick()
    asm
            ld hl,g_snd_mode        ; nothing sounding: nothing to do
            ld b,9
            xor a
.any:
            or (hl)
            inc hl
            djnz .any
            or a
            jp z,.out
            xor a
            ld (g_snd_ch),a
            ld (g_snd_chip),a
            ld (g_snd_v),a
.chan:
            ld hl,g_snd_mode
            call .ix
            ld a,(hl)
            or a
            jr z,.next
            ld c,a                  ; mode
            ld hl,g_snd_timer
            call .ix
            ld a,(hl)
            cp 2
            jr c,.expired
            dec (hl)
            cp 2                    ; a short gap at the end of each tune note
            jp nz,.decay
            ld a,c
            cp 2
            jr c,.next
            call .silence
            jr .next
.expired:
            ld a,c
            dec a
            jr nz,.step
            ld hl,g_snd_mode        ; a beep has ended
            call .ix
            ld (hl),0
            call .silence
            jr .next
.step:
            call .stepch
.next:
            ld a,(g_snd_v)
            inc a
            cp 3
            jr c,.same
            ld a,(g_snd_chip)
            inc a
            ld (g_snd_chip),a
            xor a
.same:
            ld (g_snd_v),a
            ld a,(g_snd_ch)
            inc a
            ld (g_snd_ch),a
            cp 9
            jp c,.chan
            jp .out

; a tune's note fades (~n): its volume drops by 1 every n frames
.decay:
            ld a,c
            cp 2
            jp c,.next              ; (a beep: held)
            ld hl,g_snd_dec
            call .ix
            ld a,(hl)
            or a
            jp z,.next
            ld b,a
            ld hl,g_snd_dc
            call .ix
            dec (hl)
            jp nz,.next
            ld (hl),b
            ld hl,g_snd_cv
            call .ix
            ld a,(hl)
            or a
            jp z,.next
            dec (hl)
            ld e,(hl)
            ld a,(g_snd_chip)
            ld d,a
            ld a,(g_snd_v)
            add a,8
            call rt_ay_write
            jp .next

; HL += channel
.ix:
            ld a,(g_snd_ch)
            add hl,a
            ret

; volume register of the channel = 0
.silence:
            ld a,(g_snd_chip)
            ld d,a
            ld a,(g_snd_v)
            add a,8
            ld e,0
            jp rt_ay_write

; A = the tune character at the channel's position (0 past the end)
.peek:
            ld hl,g_snd_pos
            call .ix
            ld a,(hl)
            ld hl,(g_snd_bufp)
            cp (hl)
            jr nc,.peek0
            inc a
            add hl,a
            ld a,(hl)
            ret
.peek0:
            xor a
            ret

.adv:
            ld hl,g_snd_pos
            call .ix
            inc (hl)
            ret

; A = the number at the position (advanced past it), or E if no digit
.num:
            call .peek
            sub '0'
            cp 10
            jr c,.ndig
            ld a,e
            ret
.ndig:
            ld e,a
.nloop:
            call .adv
            call .peek
            sub '0'
            cp 10
            jr nc,.ndone
            ld d,a
            ld a,e
            add a,a
            ld b,a
            add a,a
            add a,a
            add a,b                 ; n * 10
            add a,d
            ld e,a
            jr .nloop
.ndone:
            ld a,e
            ret

; read tune commands until the next note or rest
.stepch:
            ld a,(g_snd_ch)
            ld h,a
            ld l,0
            ld de,g_snd_buf
            add hl,de
            ld (g_snd_bufp),hl
            xor a
            ld (g_snd_wraps),a
.sl:
            ld hl,g_snd_pos
            call .ix
            ld a,(hl)
            ld hl,(g_snd_bufp)
            cp (hl)
            jr c,.sc
            ld hl,g_snd_mode        ; the end of the tune
            call .ix
            ld a,(hl)
            cp 3
            jr nz,.sstop
            ld a,(g_snd_wraps)
            cp 2
            jr nc,.sstop
            inc a
            ld (g_snd_wraps),a
            ld hl,g_snd_pos
            call .ix
            ld (hl),0
            jr .sl
.sstop:
            ld hl,g_snd_mode
            call .ix
            ld (hl),0
            jp .silence
.sc:
            call .peek
            or $20                  ; lower case
            ld c,a
            call .adv
            ld a,c
            cp 'r'
            jr z,.note
            sub 'a'
            cp 7
            jp nc,.cmd
            ld hl,.semis
            add hl,a
            ld a,(hl)
            ld (g_snd_semi),a
            call .peek
            cp '#'
            jr z,.sharp
            cp '+'
            jr z,.sharp
            cp '-'
            jr nz,.note
            ld hl,g_snd_semi
            dec (hl)
            call .adv
            jr .note
.sharp:
            ld hl,g_snd_semi
            inc (hl)
            call .adv
.note:
            push bc
            ld hl,g_snd_dur
            call .ix
            ld e,(hl)
            call .num               ; duration
            pop bc
            push af
            ld a,c
            cp 'r'
            jr nz,.tone
            ld hl,g_snd_cv          ; (no fading in a rest)
            call .ix
            ld (hl),0
            call .silence
            jr .settime
.tone:
            ld hl,g_snd_oct
            call .ix
            ld a,(hl)
            ld b,a
            add a,a
            add a,b
            add a,a
            add a,a                 ; octave * 12
            ld hl,g_snd_semi
            add a,(hl)
            call rt_note_period
            push hl
            ld a,(g_snd_chip)
            ld d,a
            ld e,l
            ld a,(g_snd_v)
            add a,a
            call rt_ay_write        ; period low
            pop hl
            ld a,(g_snd_chip)
            ld d,a
            ld e,h
            ld a,(g_snd_v)
            add a,a
            inc a
            call rt_ay_write        ; period high
            ld hl,g_snd_vol
            call .ix
            ld e,(hl)
            ld hl,g_snd_cv          ; the fade starts from it
            call .ix
            ld (hl),e
            ld hl,g_snd_dec
            call .ix
            ld b,(hl)               ; (.ix changes A)
            ld hl,g_snd_dc
            call .ix
            ld (hl),b
            ld a,(g_snd_chip)
            ld d,a
            ld a,(g_snd_v)
            add a,8
            call rt_ay_write        ; volume
.settime:
            pop af
            ld b,a
            ld hl,g_snd_timer
            call .ix
            ld (hl),b
            ret
.cmd:
            ld a,c
            cp 'o'
            jr nz,.c1
            ld e,4
            call .num
            cp 9
            jr c,.o1
            ld a,8
.o1:
            ld b,a
            ld hl,g_snd_oct
            call .ix
            ld (hl),b
            jp .sl
.c1:
            cp '>'
            jr nz,.c2
            ld hl,g_snd_oct
            call .ix
            ld a,(hl)
            cp 8
            jp nc,.sl
            inc (hl)
            jp .sl
.c2:
            cp '<'
            jr nz,.c3
            ld hl,g_snd_oct
            call .ix
            ld a,(hl)
            or a
            jp z,.sl
            dec (hl)
            jp .sl
.c3:
            cp 'l'
            jr nz,.c4
            ld e,10
            call .num
            or a
            jr nz,.l1
            inc a
.l1:
            ld b,a
            ld hl,g_snd_dur
            call .ix
            ld (hl),b
            jp .sl
.c4:
            cp '~'
            jr nz,.c5
            ld e,0
            call .num
            ld b,a
            ld hl,g_snd_dec
            call .ix
            ld (hl),b
            jp .sl
.c5:
            cp 'v'
            jp nz,.sl
            ld e,12
            call .num
            cp 16
            jr c,.v1
            ld a,15
.v1:
            ld b,a
            ld hl,g_snd_vol
            call .ix
            ld (hl),b
            jp .sl
.semis:
            db 9, 11, 0, 2, 4, 5, 7  ; a b c d e f g
.out:
    end
end
"#;

/// Standard modules that the Agon target has.
pub const AGON_MODULES: &[&str] = &["file", "layer2", "sprites", "sound", "palette"];

/// The sound module's source.
pub fn sound_agon() -> String {
    SOUND.to_string()
}

/// Sprites on the Agon: the `Sprite` class and `sprite[0..127]`, shown by the
/// VDP. Coordinates are 9-bit: with L2_256 the 256x192 picture is at
/// (32, 32). The palette offset is not used; `sprite_collision` compares the
/// squares of the visible sprites (as `overlaps`). Changes show at the next `vsync()`.
pub const SPRITES_AGON: &str = r#"
class Sprite
    word x
    word y
    byte id
    byte pattern
    byte palette
    bool visible
    bool mirror_x
    bool mirror_y
    bool rotate
    byte scale
    byte cols                   -- size of the group in patterns (compose);
    byte rows                   -- cols = 0: attached to the sprite before it

    function position(word px, word py)
        self.x = px
        self.y = py
        self.update()
    end

    function show(byte pat)
        self.pattern = pat
        self.visible = true
        self.update()
    end

    function hide()
        self.visible = false
        self.update()
    end

    -- one big sprite of c x r patterns: this one (top left) and the sprites
    -- after it; update() of the first one sends them all
    function compose(byte c, byte r)
        if c == 0 then c = 1 end
        if r == 0 then r = 1 end
        self.cols = c
        self.rows = r
        byte n = self.id
        byte p = 0
        for j = 0, r - 1 do
            for i = 0, c - 1 do
                if p ~= 0 and n < 127 then
                    n += 1
                    sprite[n].attach(i * 16, j * 16, p)
                end
                p += 1
            end
        end
        self.update()
    end

    -- a part of the nearest sprite before it that is not attached itself:
    -- the place and the pattern are added to those of that sprite
    function attach(sword dx, sword dy, byte pat)
        spg_on = true
        self.cols = 0
        self.rows = 0
        self.x = word(dx)
        self.y = word(dy)
        self.palette = 0
        self.mirror_x = false
        self.mirror_y = false
        self.rotate = false
        self.scale = 0
        self.show(pat)
    end

    -- do the squares of two visible sprites (the rectangles of two groups)
    -- overlap? (from the shadow fields; transparent pixels count, no
    -- screen-edge wrapping)
    function overlaps(Sprite other) -> bool
        if not self.visible or not other.visible or self.cols == 0 or other.cols == 0 then return false end
        word aw = word(self.cols) * 16 << (self.scale & 3)
        word ah = word(self.rows) * 16 << (self.scale & 3)
        word bw = word(other.cols) * 16 << (other.scale & 3)
        word bh = word(other.rows) * 16 << (other.scale & 3)
        if self.rotate then
            word t = aw
            aw = ah
            ah = t
        end
        if other.rotate then
            word t = bw
            bw = bh
            bh = t
        end
        return self.x < other.x + bw and other.x < self.x + aw and self.y < other.y + bh and other.y < self.y + ah
    end

    function update()
        if self.id >= sprite_top then sprite_top = self.id + 1 end
        if spg_on then
            spg_update(self.id)
            return
        end
        asm
            push ix
            ld ix,(p_Sprite_update_self)
            call rt_spr_update
            pop ix
        end
    end
end

Sprite sprite[128]
byte sprite_top = 0             -- sprites 0 .. sprite_top - 1 have been used
for i = 0, 127 do
    sprite[i].id = i
    sprite[i].cols = 1
    sprite[i].rows = 1
end

-- composed sprites (compose, attach). The VDP does not know them: every part
-- is a sprite of its own, sent with its place and direction worked out from
-- those of the first one, as the sprite hardware of the Next does it
bool spg_on = false             -- attach has been called
Sprite spg_part                 -- the part as it is sent

-- sprite n, and its parts when it is the first one of a group
function spg_update(byte n)
    byte a = n
    while a > 0 and sprite[a].cols == 0 do a -= 1 end
    spg_send(a, n)
    if a == n then
        byte i = n + 1
        while i < sprite_top and sprite[i & 127].cols == 0 do
            spg_send(a, i)
            i += 1
        end
    end
end

-- part i of the group of sprite a (i = a: the first one itself). A mirrored or
-- turned group lies to the left of / above its first sprite: that one moves,
-- so x, y stay the top left corner
function spg_send(byte a, byte i)
    byte s = sprite[a].scale & 3
    bool rot = sprite[a].rotate
    bool mx = sprite[a].mirror_x
    bool my = sprite[a].mirror_y
    sword w = 0
    sword h = 0
    if sprite[a].cols > 1 then w = sword(sprite[a].cols - 1) * 16 end
    if sprite[a].rows > 1 then h = sword(sprite[a].rows - 1) * 16 end
    sword dx = 0
    sword dy = 0
    spg_part.id = i
    spg_part.pattern = sprite[a].pattern
    spg_part.visible = sprite[a].visible and sprite[a].cols ~= 0
    bool pm = false
    bool pn = false
    bool pr = false
    if i ~= a then
        dx = sword(sprite[i].x)
        dy = sword(sprite[i].y)
        pm = sprite[i].mirror_x
        pn = sprite[i].mirror_y
        pr = sprite[i].rotate
        spg_part.pattern = (sprite[i].pattern + sprite[a].pattern) & 63
        spg_part.visible = spg_part.visible and sprite[i].visible
    end
    if rot then
        sword t = dx
        dx = dy
        dy = t
        t = w
        w = h
        h = t
        bool q = pm
        pm = pn ~= pr
        pn = q ~= pr
    end
    if rot ~= mx then dx = w - dx end
    if my then dy = h - dy end
    spg_part.mirror_x = pm ~= mx
    spg_part.mirror_y = pn ~= my
    spg_part.rotate = pr ~= rot
    spg_part.scale = s
    -- (448 .. 511 are -64 .. -1; then exact, however far off the screen)
    sword x = sword(sprite[a].x & 511)
    sword y = sword(sprite[a].y & 511)
    if x >= 448 then x -= 512 end
    if y >= 448 then y -= 512 end
    spg_part.x = word(x + (dx << s))
    spg_part.y = word(y + (dy << s))
    asm
        push ix
        ld a,1
        ld (rt_spr_raw),a
        ld ix,g_spg_part
        call rt_spr_update
        xor a
        ld (rt_spr_raw),a
        pop ix
    end
end

-- the VDP has no border: over_border makes no difference
function sprites_visible(bool on, bool over_border)
    asm
        ld a,(p_sprites_visible_on)
        call rt_spr_show
    end
end

-- hardware sprites (on by default): the VDP puts them on the picture line
-- by line as it sends it out, so they cost no drawing; needs VDP 2.13.1 or
-- newer (test flag 2), an older VDP keeps them as software sprites
function sprites_hardware(bool on)
    asm
        ld a,(p_sprites_hardware_on)
        call rt_spr_sethw
    end
end

-- do two visible sprites overlap? (their squares, not their pixels)
function sprite_collision() -> bool
    if sprite_top < 2 then return false end
    for i = 0, sprite_top - 2 do
        if sprite[i].visible then
            for j = i + 1, sprite_top - 1 do
                if sprite[i].overlaps(sprite[j]) then return true end
            end
        end
    end
    return false
end
"#;

/// The graphics module on the Agon, drawn by the VDP (PLOT commands). The
/// program starts in a 64-colour graphics mode (L2_256: 256x192 in the
/// middle of 320x240); colours are RRRGGGBB (the VDP shows them as RRGGBB),
/// TRANSPARENT draws black.
/// Coordinates may be off the screen: the VDP clips.
pub const LAYER2_AGON: &str = r#"
-- batched VDU output: the VDP runs a whole frame's commands from one of its
-- buffers, without its keyboard and event work between two commands (about
-- 40 us each). vsync(), a mode change, the program's end and the library's
-- questions to the VDP send what was collected; vdu_flush() sends it now.
-- An asm block that writes to the VDP itself (RST $10) calls vdu_flush()
-- first, or writes with `call rt_vdu`
function vdu_batch(bool on)
    asm
        call rt_vb_nocb
        ld a,(p_vdu_batch_on)
        ld (rt_vb_on),a
    end
end

function vdu_flush()
    asm
        call rt_vb_flush
    end
end

const TRANSPARENT = 0xE3
const L2_256 = 0
const L2_320 = 1
const L2_640 = 2
const L2_200 = 3

layer2_mode(L2_256)

-- the screen is always shown: nothing to do
function layer2_visible(bool on)
end

-- move the picture dx pixels right (left when negative), dy pixels down
-- (up): the VDP moves it (VDU 23,7,2,direction,pixels); the strip it
-- uncovers gets the colour of the last layer2_clear (the VDP fills it with
-- the text background, which is that colour meanwhile)
function layer2_scroll(sbyte dx, sbyte dy)
    if dx > 0 then l2_scroll(0, byte(dx)) end
    if dx < 0 then l2_scroll(1, byte(-dx)) end
    if dy > 0 then l2_scroll(2, byte(dy)) end
    if dy < 0 then l2_scroll(3, byte(-dy)) end
end

-- vdp_sync(false): vsync() does not wait for the VDP to finish what was sent
-- before it waits for the frame; the program then works on the next frame
-- while the VDP draws this one. With vdu_batch(true) the VDP runs each
-- frame's batch at its own VSYNC, so a picture never shows half a frame's
-- changes. For single buffering (not with layer2_flip). vdp_sync(true), the
-- default: the VDP catches up first
function vdp_sync(bool on)
    asm
        call rt_vb_nocb
        ld a,(p_vdp_sync_on)
        ld (rt_vs_wait),a
    end
end

-- the rows y .. y + h - 1 (the whole width) dx pixels to the right (dx < 0:
-- to the left): the VDP moves the pixels in its own memory (VDU 23,7 in a
-- graphics viewport around the band), the strip left behind is filled with
-- the layer2_clear colour; a parallax layer moves with it, and only the
-- strip is drawn again
function band_scroll(word y, word h, sword dx)
    if h == 0 or dx == 0 then return end
    l2_band(y, y + h - 1)
    if dx > 0 then l2_scr(0, byte(dx)) else l2_scr(1, byte(-dx)) end
    asm
        ld a,1                  ; the band's viewport stays until a drawing
        ld (rt_vp_nar),a        ; needs the whole screen (rt_vp_chk)
    end
end

-- a graphics viewport: rows y0 .. y1, the whole width (two moves and
-- VDU 23,0,&9D; VDU 24 would make the VDP send its mode packet)
function l2_band(word y0, word y1)
    asm
        xor a                   ; (no whole screen first)
        ld (rt_vp_nar),a
        ld hl,0
        ld de,(p_l2_band_y0)
        ld a,4
        call rt_plot_xy
        ld de,(p_l2_band_y1)
        ld a,d                  ; 0xFFFF: the last row
        and e
        inc a
        jr nz,.y1
        ld a,(rt_l2hmax)
        ld e,a
        ld d,0
.y1:
        ld hl,(rt_l2wid)
        dec hl
        ld a,4
        call rt_plot_xy
        ld a,23
        call rt_vdu
        xor a
        call rt_vdu
        ld a,$9D
        call rt_vdu
    end
end

function l2_scroll(byte dir, byte n)
    asm
        call rt_vp_chk          ; (the whole screen's viewport)
    end
    l2_scr(dir, n)
end

-- VDU 23,7,2,dir,n in the graphics viewport as it is; what comes in is
-- the background colour (the text background's, black again after it)
function l2_scr(byte dir, byte n)
    asm
        ld a,(rt_l2bg)
        or a
        jr z,.k                 ; (black: the text background already)
        ld a,17
        call rt_vdu
        ld a,(rt_l2bg)
        or $80
        call rt_vdu
.k:
        ld a,23
        call rt_vdu
        ld a,7
        call rt_vdu
        ld a,2
        call rt_vdu
        ld a,(p_l2_scr_dir)
        call rt_vdu
        ld a,(p_l2_scr_n)
        call rt_vdu
        ld a,(rt_l2bg)
        or a
        jr z,.e
        ld a,17                 ; the text background black again
        call rt_vdu
        ld a,$80
        call rt_vdu
.e:
    end
end

function rgb(byte r, byte g, byte b) -> byte
    return (r & 7) << 5 | (g & 7) << 2 | b & 3
end

-- GCOL 0, c
function l2_gcol(byte c)
    asm
        ld a,(p_l2_gcol_c)
        call rt_gcol
    end
end

-- VDU 25, code, x; y;
function l2_vplot(byte code, sword x, sword y)
    asm
        ld hl,(p_l2_vplot_x)
        ld de,(p_l2_vplot_y)
        ld a,(p_l2_vplot_code)
        call rt_plot_xy
    end
end

function l2_line(sword x0, sword y0, sword x1, sword y1, byte c)
    l2_gcol(c)
    l2_vplot(4, x0, y0)
    l2_vplot(5, x1, y1)
end

function vline(word x, byte y, word len, byte c)
    if len == 0 then return end
    l2_line(sword(x), sword(y), sword(x), sword(y) + sword(len) - 1, c)
end

function line(word x0, byte y0, word x1, byte y1, byte c)
    l2_line(sword(x0), sword(y0), sword(x1), sword(y1), c)
end

function fill_rect(word x, byte y, word w, word h, byte c)
    if w == 0 or h == 0 then return end
    l2_gcol(c)
    l2_vplot(4, sword(x), sword(y))
    l2_vplot(101, sword(x) + sword(w) - 1, sword(y) + sword(h) - 1)
end

function rect(word x, byte y, word w, word h, byte c)
    if w == 0 or h == 0 then return end
    sword x1 = sword(x) + sword(w) - 1
    sword y1 = sword(y) + sword(h) - 1
    l2_line(sword(x), sword(y), x1, sword(y), c)
    l2_line(x1, sword(y), x1, y1, c)
    l2_line(x1, y1, sword(x), y1, c)
    l2_line(sword(x), y1, sword(x), sword(y), c)
end

function circle(sword x, sword y, byte r, byte c)
    l2_gcol(c)
    l2_vplot(4, x, y)
    l2_vplot(149, x + r, y)         -- outline: centre, then a point on it
end

function fill_circle(sword x, sword y, byte r, byte c)
    l2_gcol(c)
    l2_vplot(4, x, y)
    l2_vplot(157, x + r, y)
end

function triangle(word x0, byte y0, word x1, byte y1, word x2, byte y2, byte c)
    line(x0, y0, x1, y1, c)
    line(x1, y1, x2, y2, c)
    line(x2, y2, x0, y0, c)
end

function fill_triangle(sword x0, sword y0, sword x1, sword y1, sword x2, sword y2, byte c)
    l2_gcol(c)
    l2_vplot(4, x0, y0)
    l2_vplot(4, x1, y1)
    l2_vplot(85, x2, y2)
end

-- half width of an ellipse on row dy (0..ry): rx * sqrt(ry^2 - dy^2) / ry, rounded
function l2_ell_w(byte rx, byte ry, byte dy) -> word
    word rr = word(ry) * ry + ry    -- (ry + 1/2)^2: flat top and bottom runs
    word d2 = word(dy) * dy
    if d2 >= rr then return 0 end
    word h = sqrt(rr - d2)
    long w = long(rx) * h + ry / 2
    return word(w / ry)
end

function fill_ellipse(sword x, sword y, byte rx, byte ry, byte c)
    if ry == 0 then
        l2_line(x - rx, y, x + rx, y, c)
        return
    end
    l2_gcol(c)
    byte dy = 0
    while true do
        sword w = sword(l2_ell_w(rx, ry, dy))
        if w > rx then w = rx end
        l2_vplot(4, x - w, y + dy)
        l2_vplot(5, x + w, y + dy)
        if dy > 0 then
            l2_vplot(4, x - w, y - dy)
            l2_vplot(5, x + w, y - dy)
        end
        if dy == ry then return end
        dy += 1
    end
end

-- each row: the runs from just outside the next row's half width to ours
function ellipse(sword x, sword y, byte rx, byte ry, byte c)
    if ry == 0 then
        l2_line(x - rx, y, x + rx, y, c)
        return
    end
    l2_gcol(c)
    byte dy = 0
    sword w = sword(l2_ell_w(rx, ry, 0))
    if w > rx then w = rx end
    while true do
        sword wn = 0
        sword inner = 0
        if dy < ry then
            wn = sword(l2_ell_w(rx, ry, dy + 1))
            if wn > rx then wn = rx end
            inner = wn + 1
            if inner > w then inner = w end
        end
        l2_vplot(4, x + inner, y + dy)
        l2_vplot(5, x + w, y + dy)
        l2_vplot(4, x - w, y + dy)
        l2_vplot(5, x - inner, y + dy)
        if dy > 0 then
            l2_vplot(4, x + inner, y - dy)
            l2_vplot(5, x + w, y - dy)
            l2_vplot(4, x - w, y - dy)
            l2_vplot(5, x - inner, y - dy)
        end
        if dy == ry then return end
        w = wn
        dy += 1
    end
end
"#;

/// Files on the SD card of the Agon through the MOS API. `file_mos` makes one MOS call
/// from the registers below; `file_hlu` / `file_deu` are the upper bytes of
/// HL / DE ($04: an address in the data segment, 0: a number). Buffers are
/// in the data segment (any variable or array).
pub const FILE_AGON: &str = r#"
const FILE_READ = 1         -- an existing file, for reading
const FILE_WRITE = 2        -- create (or empty) a file, for writing
const FILE_APPEND = 3       -- open or create a file, write at its end
const FILE_ERROR = 255      -- file_open failed: see file_status
const FILE_EOF = 0xFFFF     -- file_getc at the end of the file

byte file_status            -- MOS (FatFs) error code of the last call, 0 = ok

-- registers in and out of a MOS call
byte file_fn
byte file_a
byte file_c
byte file_e
word file_hl
byte file_hlu
word file_de
byte file_deu
byte file_t24[3]
byte file_zname[65]         -- the file name with a 0 terminator
byte file_info[300]         -- FatFs FILINFO (file_readdir)
byte file_dir[64]           -- FatFs DIR (file_opendir)
byte file_dir_open = 0
byte file_rbuf[256]         -- file_getc buffer
word file_rpos
word file_rlen
byte file_rh = 255          -- the file the buffer belongs to
byte file_off
long file_l32

function file_mos()
    asm
        push ix
        push iy
        ld hl,(g_file_hl)
        ld (g_file_t24),hl
        ld a,(g_file_hlu)
        ld (g_file_t24+2),a
        ld.lil hl,(g_file_t24)
        push hl
        ld hl,(g_file_de)
        ld (g_file_t24),hl
        ld a,(g_file_deu)
        ld (g_file_t24+2),a
        ld.lil de,(g_file_t24)
        pop hl
        ld a,(g_file_c)
        ld c,a
        ld b,0
        ld a,(g_file_e)
        or a
        jr z,.de                ; E is a parameter only when DE is not
        ld e,a
.de:
        ld a,(g_file_fn)
        call rt_mos
        ld (g_file_a),a
        ld.lil (g_file_t24),hl
        ld hl,(g_file_t24)
        ld (g_file_hl),hl
        ld a,(g_file_t24+2)
        ld (g_file_hlu),a
        ld.lil (g_file_t24),de
        ld hl,(g_file_t24)
        ld (g_file_de),hl
        ld a,(g_file_t24+2)
        ld (g_file_deu),a
        pop iy
        pop ix
    end
end

-- HL = the name (in file_zname), DE = 0
function file_cname(string name)
    byte n = len(name)
    byte i = 0
    while i < n do
        file_zname[i] = asc(name, i)
        i += 1
    end
    file_zname[n] = 0
    file_hl = addr(file_zname)
    file_hlu = 4
    file_de = 0
    file_deu = 0
    file_e = 0
end

-- after a call that returns an FRESULT in A: error? (sets file_status)
function file_failed() -> bool
    file_status = file_a
    return file_a ~= 0
end

-- open a file: FILE_READ, FILE_WRITE or FILE_APPEND; the handle or FILE_ERROR
function file_open(string name, byte mode) -> byte
    -- (MOS opens no file with fa_open_append / fa_open_always: fa_write
    -- on the file there is, then its end; or a new one)
    bool there = mode == FILE_APPEND and file_exists(name)
    file_cname(name)
    file_c = 0x01                                   -- fa_read
    if mode == FILE_WRITE then file_c = 0x0A end    -- fa_write | fa_create_always
    if mode == FILE_APPEND then
        file_c = 0x0A
        if there then file_c = 0x02 end             -- fa_write
    end
    file_fn = 0x0A                                  -- mos_fopen
    file_mos()
    if file_a == 0 then
        file_status = 4                             -- FR_NO_FILE
        return FILE_ERROR
    end
    file_status = 0
    byte h = file_a
    if mode == FILE_APPEND then file_seek(h, file_size(h)) end
    return h
end

function file_close(byte h)
    if h == 254 then                                -- the directory
        if file_dir_open == 0 then return end
        file_dir_open = 0
        file_hl = addr(file_dir)
        file_hlu = 4
        file_e = 0
        file_fn = 0x92                              -- ffs_dclose
        file_mos()
        file_failed()
        return
    end
    if h == file_rh then file_rh = 255 end
    file_c = h
    file_e = 0
    file_fn = 0x0B                                  -- mos_fclose
    file_mos()
    file_status = 0
end

-- HL = address (a buffer in the data segment), DE = count
function file_block(byte fn, byte h, word address, word count) -> word
    file_c = h
    file_e = 0
    file_hl = address
    file_hlu = 4
    file_de = count
    file_deu = 0
    file_fn = fn
    file_mos()
    file_status = 0
    return file_de
end

-- read up to count bytes to address; the number read (0 = end)
function file_read(byte h, word address, word count) -> word
    return file_block(0x1A, h, address, count)      -- mos_fread
end

-- write count bytes from address; the number written
function file_write(byte h, word address, word count) -> word
    return file_block(0x1B, h, address, count)      -- mos_fwrite
end

-- move to byte pos from the start of the file
function file_seek(byte h, long pos)
    file_c = h
    file_hl = word(pos)
    file_hlu = byte(pos >> 16)
    file_de = 0
    file_deu = 0
    file_e = byte(pos >> 24)
    file_fn = 0x1C                                  -- mos_flseek
    file_mos()
    file_failed()
    if h == file_rh then file_rh = 255 end
end

-- a long at offset off of the file's FatFs FIL structure (in MOS RAM)
function file_fil_long(byte h, byte off) -> long
    file_c = h
    file_e = 0
    file_fn = 0x19                                  -- mos_getfil -> HL(U)
    file_mos()
    file_status = 0
    file_off = off
    asm
        ld hl,(g_file_hl)
        ld a,(g_file_off)
        add a,l
        ld l,a
        ld a,h
        adc a,0
        ld h,a
        ld (g_file_t24),hl
        ld a,(g_file_hlu)
        adc a,0
        ld (g_file_t24+2),a
        ld.lil hl,(g_file_t24)
        ld de,g_file_l32
        ld b,4
.c:
        ld.lil a,(hl)
        ld (de),a
        inc.lil hl
        inc de
        djnz .c
    end
    return file_l32
end

-- current position (FIL.fptr)
function file_pos(byte h) -> long
    return file_fil_long(h, 17)
end

-- size (FIL.obj.objsize)
function file_size(byte h) -> long
    return file_fil_long(h, 11)
end

function file_delete(string name) -> bool
    file_cname(name)
    file_fn = 0x05                                  -- mos_del
    file_mos()
    return not file_failed()
end

-- does the file exist?
function file_exists(string name) -> bool
    byte h = file_open(name, FILE_READ)
    if h == FILE_ERROR then return false end
    file_close(h)
    return true
end

-- run a MOS command: file_exec("cd games"); false (and file_status) when it fails
function file_exec(string cmd) -> bool
    file_cname(cmd)
    file_c = 0
    file_fn = 0x10                                  -- mos_oscli
    file_mos()
    return not file_failed()
end

-- start another program in place of this one: file_run("lexer.bin") does not
-- come back; false if the file is not there
function file_run(string name) -> bool
    if not file_exists(name) then return false end
    asm
        ld hl,(p_file_run_name)
        jp rt_run
    end
    return false
end

-- open a directory ("." = the current one) to read its entries with
-- file_readdir; a handle (close it with file_close) or FILE_ERROR.
-- One directory can be open at a time.
function file_opendir(string path) -> byte
    if path == "." then
        file_cname("")
    else
        file_cname(path)
    end
    file_de = file_hl                               -- DE = path
    file_deu = 4
    file_hl = addr(file_dir)                        -- HL = DIR
    file_fn = 0x91                                  -- ffs_dopen
    file_mos()
    if file_failed() then return FILE_ERROR end
    file_dir_open = 1
    return 254
end

-- the next entry of a directory into the buffer at address (280 bytes):
-- attributes (bit 4: a directory), the name ending with 0, time and date
-- (2 + 2 bytes), size (4 bytes); false at the end of the directory
function file_readdir(byte h, word address) -> bool
    if file_dir_open == 0 then return false end
    file_hl = addr(file_dir)
    file_hlu = 4
    file_de = addr(file_info)
    file_deu = 4
    file_e = 0
    file_fn = 0x93                                  -- ffs_dread
    file_mos()
    if file_failed() then return false end
    if file_info[22] == 0 then return false end     -- fname empty: the end
    -- FILINFO: fsize 0..3, fdate 4..5, ftime 6..7, fattrib 8, fname 22..
    memory[address] = file_info[8]
    word p = address + 1
    byte i = 22
    while file_info[i] ~= 0 and i < 255 do
        memory[p] = file_info[i]
        p += 1
        i += 1
    end
    memory[p] = 0
    memory[p + 1] = file_info[6]
    memory[p + 2] = file_info[7]
    memory[p + 3] = file_info[4]
    memory[p + 4] = file_info[5]
    memory[p + 5] = file_info[0]
    memory[p + 6] = file_info[1]
    memory[p + 7] = file_info[2]
    memory[p + 8] = file_info[3]
    return true
end

-- next byte of a file read byte by byte; FILE_EOF at the end. The buffer
-- serves one file: reading another one with file_getc starts it again
-- (mixing file_getc and file_read on the same file skips bytes).
function file_getc(byte h) -> word
    if h ~= file_rh then
        file_rh = h
        file_rpos = 0
        file_rlen = 0
    end
    if file_rpos >= file_rlen then
        file_rlen = file_read(h, addr(file_rbuf), 256)
        file_rpos = 0
        if file_rlen == 0 then return FILE_EOF end
    end
    byte c = file_rbuf[file_rpos]
    file_rpos += 1
    return c
end
"#;

/// Names from the expanded token stream, not arbitrary substrings of source.
/// Assembly uses its generated symbols, kept separately from HLL identifiers.
#[derive(Default)]
pub struct References {
    pub names: std::collections::HashSet<String>,
    /// How often each of `names` occurs.
    counts: std::collections::HashMap<String, usize>,
    pub assembly: std::collections::HashSet<String>,
}

pub fn references(tokens: &[crate::lexer::Token]) -> References {
    use crate::lexer::Tok;
    let mut refs = References::default();
    let mut member = false;
    for token in tokens {
        match &token.tok {
            // `song.volume` is a member of the program's own class
            Tok::Ident(_) if member => {}
            Tok::Ident(name) => *refs.counts.entry(name.clone()).or_default() += 1,
            Tok::AsmBody(body) => {
                refs.assembly.extend(crate::asm::identifiers(body).into_iter().map(str::to_owned));
            }
            _ => {}
        }
        member = token.tok == Tok::Dot;
    }
    refs.names = refs.counts.keys().cloned().collect();
    refs
}

impl References {
    /// Leave out what the program declares itself: fields and methods may
    /// have the name of a library function (`byte volume` in a class), and
    /// assembly may use the program's own `g_fr_n` or `f_tr_edge`, which are
    /// internal (not reserved) names of a module too.
    pub fn without_own(mut self, prog: &crate::ast::Program) -> References {
        use crate::ast::Item;
        for item in &prog.items {
            if let Item::Struct(class) = item {
                let members = class.fields.iter().map(|f| &f.name).chain(class.methods.iter().map(|m| &m.name));
                for name in members {
                    if let Some(n) = self.counts.get_mut(name) {
                        *n -= 1;
                        if *n == 0 {
                            self.counts.remove(name);
                            self.names.remove(name);
                        }
                    }
                }
            }
        }
        if !self.assembly.is_empty() {
            for label in labels(prog) {
                self.assembly.remove(&label);
            }
        }
        self
    }
}

/// Match actual module labels, including parameter storage used by native
/// callers. A prefix guess would confuse p_palette_configure_x with p_palette_x.
pub fn uses_assembly(lib: &crate::ast::Program, symbols: &std::collections::HashSet<String>) -> bool {
    labels(lib).iter().any(|label| symbols.contains(label))
}

/// The assembly labels of a program's functions, parameters, globals and
/// methods, derived from its declarations (not from a second list of names).
fn labels(prog: &crate::ast::Program) -> Vec<String> {
    use crate::ast::{Func, Item, StmtKind};
    fn parameters(name: &str, function: &Func, out: &mut Vec<String>) {
        out.extend(function.params.iter().map(|(arg, _)| format!("p_{name}_{arg}")));
    }
    let mut out = Vec::new();
    for item in &prog.items {
        match item {
            Item::Func(function) => {
                out.push(format!("f_{}", function.name));
                parameters(&function.name, function, &mut out);
            }
            Item::Stmt(statement) => {
                let kind = match &statement.kind {
                    StmtKind::Far(inner, _) => &inner.kind,
                    kind => kind,
                };
                if let StmtKind::VarDecl { name, is_const: false, .. } = kind {
                    out.push(format!("g_{name}"));
                }
            }
            Item::Struct(class) => {
                for method in &class.methods {
                    let name = format!("{}_{}", class.name, method.name);
                    out.push(format!("m_{name}"));
                    out.push(format!("p_{name}_self"));
                    parameters(&name, method, &mut out);
                }
            }
            _ => {}
        }
    }
    out
}

pub fn uses_module(names: &std::collections::HashSet<String>, module: &str) -> bool {
    names.iter().any(|name| library_module(name) == Some(module))
}

/// The graphics module, also for the native drawing built-ins: pictures and
/// sprites are drawn with its VDP code. Match the full identifier; e.g.
/// rnge_circle_count is unrelated to the circle routine.
pub fn uses_layer2(names: &std::collections::HashSet<String>) -> bool {
    uses_module(names, "graphics") || uses_sprites(names) || [
        "plot", "point", "hline", "layer2_clear", "layer2_flip", "layer2_mode",
        "layer2_width", "layer2_height", "draw_image", "draw_image_part",
    ].iter().any(|name| names.contains(*name))
}

pub fn uses_sprites(names: &std::collections::HashSet<String>) -> bool {
    uses_module(names, "sprite") || names.contains("sprite_load") || names.contains("sprite_picture")
}

/// Public names of the standard modules. They are reserved in every program,
/// whether or not the module is compiled in, so a name never changes meaning
/// when a program starts to use a module. Names starting with `snd_` are
/// reserved for the sound module's internals.
pub const LIBRARY_NAMES: &[(&str, &[&str])] = &[
    ("sprite", &["Sprite", "sprite", "sprites_visible", "sprites_hardware", "sprite_collision"]),
    (
        "graphics",
        &[
            "layer2_visible", "rgb", "vline", "line", "rect", "fill_rect", "TRANSPARENT", "circle",
            "L2_256", "L2_320", "L2_640", "L2_200", "layer2_scroll", "band_scroll", "vdp_sync", "vdu_batch", "vdu_flush",
            "fill_circle", "ellipse", "fill_ellipse", "triangle", "fill_triangle",
        ],
    ),
    (
        "palette",
        &[
            "palette", "palette9", "palette_select", "rgb9", "PAL_ULA", "PAL_LAYER2", "PAL_SPRITES", "PAL_TEXT",
            "PAL_ULA_2", "PAL_LAYER2_2", "PAL_SPRITES_2", "PAL_TEXT_2",
        ],
    ),
    (
        "file",
        &[
            "file_open", "file_close", "file_read", "file_write", "file_seek", "file_pos", "file_size",
            "file_delete", "file_getc", "file_exists", "file_exec", "file_run", "file_opendir", "file_readdir", "file_status", "FILE_READ", "FILE_WRITE", "FILE_APPEND",
            "FILE_ERROR", "FILE_EOF",
        ],
    ),
    ("copper", &["copper_begin", "copper_wait", "copper_move", "copper_start", "copper_stop"]),
    (
        "sound",
        &[
            "sound_reset", "sound_mix", "tone", "noise", "volume", "sound_off", "beep", "play",
            "play_loop", "playing", "sound_tick", "sound_wave",
        ],
    ),
];

/// The module that reserves `name`, if any.
pub fn library_module(name: &str) -> Option<&'static str> {
    if name.starts_with("snd_") {
        return Some("sound");
    }
    if name.starts_with("file_") {
        return Some("file");
    }
    if name.starts_with("l2_") {
        return Some("graphics");
    }
    LIBRARY_NAMES.iter().find(|(_, names)| names.contains(&name)).map(|(m, _)| *m)
}
