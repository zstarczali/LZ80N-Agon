//! Startup code and runtime library for the Agon target (eZ80 ADL, MOS, VDP).
//!
//! Memory (see `asm::ez80`):
//!   $040000         jp __init, then the MOS header at $040040
//!   $04xxxx         the core (`core()`: the same in every program; it reaches
//!                   the program only through the `LINK` table after it),
//!                   the optional parts, data, then the stack (`__stack_bottom`..`__stack_top`):
//!                   the data segment, MB = $04, reached by 16-bit (`.SIS`) accesses
//!   after the stack the main program and the functions, which may grow
//!   beyond $050000 (ADL calls and jumps are 24-bit)
//!
//! MOS is called with `rst.lis $08` / `call rt_vdu` (the MOS RST handlers
//! return to the mode they were called from); MOS API calls need MB = 0 and
//! 24-bit pointers, which `rt_mos` and `rt_hl24` provide.
//!
//! The generic parts (strings, number formatting, multiplication, fixed
//! point math) are Z80 code in `runtime::RUNTIME`: the assembler gives
//! their memory accesses `.SIS`, so they work unchanged in the data segment.

use crate::runtime::RUNTIME;

/// Bytes reserved for the stack (in the data segment).
pub const STACK_SIZE: u32 = 4096;

/// The generic routines (Z80 code in the data segment).
fn generic() -> String {
    RUNTIME.to_string()
}

/// From `ORG $040000` to the main program: header, startup, runtime, then
/// the caller adds the data, the stack and the code.
pub const STARTUP: &str = r#"__start:
    jp __init
    ds $40 - ($ - __start)
    db "MOS",0,1            ; MOS executable header: version 0, ADL mode
__init:
    push af
    push bc
    push de
    push ix
    push iy
    ld.lil de,RT_TR_ARGS    ; started by MOS, not by rt_run (HL = MOS's
    or a                    ; arguments): no IDE to go back to at the end
    sbc.lil hl,de
    jr z,.run
    xor a
    ld.lil (RT_RET),a
.run:
    ld a,mb
    push af
    ld (rt_mos_sp),sp       ; (24-bit store)
    ld a,$04                ; the data segment
    ld mb,a
    jp rt_lk_start
"#;

pub const AGON: &str = r#"
; ==== runtime library (Agon) ====

; end of the main program: back to MOS, or to the IDE when it started the
; program (RT_RET)
__main_end:
rt_exit:
    call rt_vb_nocb
    xor a
    ld (rt_vb_on),a
    ld.lil a,(RT_RET)
    cp RT_RET_ON
    jr z,rt_exit_ret
rt_exit_mos:
    call rt_lk_irqr
    call rt_kbv_off
    ld a,23                 ; the text cursor back on
    call rt_vdu
    ld a,1
    call rt_vdu
    ld a,1
    call rt_vdu
    ld sp,(rt_mos_sp)
    pop af
    ld mb,a
    pop iy
    pop ix
    pop de
    pop bc
    pop af
    ld.lil hl,0             ; no error (all 24 bits: MOS 3 reports HL)
    ret

; Build -> Compile & run: asm.bin puts RT_RET_ON and the IDE's name (a C
; string) at RT_RET before it starts the program. At its end: a message,
; a key, then the IDE in place of the program (rt_run).
RT_RET      equ RT_TR + $100
RT_RET_ON   equ $A5
rt_exit_ret:
    xor a
    ld.lil (RT_RET),a       ; (once: a program the IDE starts sets it again)
    call rt_lk_irqr
    call rt_kbv_off
    ld hl,rt_ret_msg
.m:
    ld a,(hl)
    or a
    jr z,.k
    call rt_vdu
    inc hl
    jr .m
.k:
    call rt_sysix           ; sysvar_vkeydown: all keys up, one down, up
.k1:
    ld.lil a,(ix+$18)
    or a
    jr nz,.k1
.k2:
    ld.lil a,(ix+$18)
    or a
    jr z,.k2
.k3:
    ld.lil a,(ix+$18)
    or a
    jr nz,.k3
    ld.lil hl,RT_RET + 1    ; the name -> an LZ80N string for rt_run
    ld.lil bc,0
    xor a
    ld c,a
.n:
    ld.lil a,(hl)
    or a
    jr z,.n1
    inc.lil hl
    inc c
    jr .n
.n1:
    ld a,c
    or a
    jp z,rt_exit_mos
    ld.lil (RT_RET),a       ; the length in front of the name
    ld.lil hl,RT_RET
    jp rt_run_24
rt_ret_msg:
    db 13,10,17,15,"Press a key to go back",0

; Start the program in the file HL (LZ80N string) in place of this one, as
; if MOS had started it: a small routine copied to RT_TR (above the
; programs: $0AF000..$0AFFFF is kept for it) leaves this program as rt_exit does, loads the file to
; $040000 (mos_load) and jumps there. A load error goes back to MOS.
RT_TR       equ $0AF000
RT_TR_SP    equ RT_TR + $80     ; MOS's SP when this program started
RT_TR_ARGS  equ RT_TR + $8F     ; (no arguments: an empty string)
RT_TR_NAME  equ RT_TR + $90
rt_run:
    call rt_hl24
; HL(U) = the name (an LZ80N string anywhere in memory)
rt_run_24:
    ld.lil a,(hl)           ; the name, as a C string
    or a
    ret z
    inc.lil hl
    ld.lil bc,0
    ld c,a
    ld.lil de,RT_TR_NAME
    ldir.lil
    xor a
    ld.lil (de),a
    ld.lil (RT_TR_ARGS),a
    ld.lil hl,(rt_mos_sp)
    ld.lil (RT_TR_SP),hl
    ld.lil hl,rt_tr_code
    ld.lil de,RT_TR
    ld.lil bc,rt_tr_end - rt_tr_code
    ldir.lil
    call rt_lk_irqr
    call rt_kbv_off
    ld a,23                 ; the text cursor back on
    call rt_vdu
    ld a,1
    call rt_vdu
    ld a,1
    call rt_vdu
    jp RT_TR
; (runs at RT_TR: no labels inside)
rt_tr_code:
    ld.lil sp,(RT_TR_SP)    ; the stack as this program found it, with the
    xor a                   ; registers it saved still on it: MOS's calls
    ld mb,a                 ; below may change IX / IY (MOS 3 returns
    ld.lil hl,RT_TR_NAME    ; through IY)
    ld c,1
    ld a,$0A                ; mos_fopen
    rst.lis $08
    or a
    jr z,.err
    ld c,a
    push bc
    ld.lil hl,$040000
    ld.lil de,RT_TR - $040000
    ld a,$1A                ; mos_fread
    rst.lis $08
    pop bc
    ld a,$0B                ; mos_fclose
    rst.lis $08
    pop af                  ; now as at the start: MOS's registers
    ld mb,a
    pop iy
    pop ix
    pop de
    pop bc
    pop af
    ld.lil hl,RT_TR_ARGS
    jp $040000              ; (relative jumps only above: this code is moved)
.err:
    pop af
    ld mb,a
    pop iy
    pop ix
    pop de
    pop bc
    pop af
    ld.lil hl,4             ; "Could not find file"
    ret
rt_tr_end:

; no keyboard event handler (mos_setkbvector) any more: a program may
; have set one, and its code is gone after the exit
rt_kbv_off:
    ld.lil hl,0
    ld c,0
    ld a,$1D
    jp rt_mos

; MOS API call: A = function, other registers as it takes them (24-bit
; pointers, see rt_hl24). MB is 0 during the call. Returns what MOS returns.
rt_mos:
    call rt_vb_flush
    ld (rt_mos_fn),a
    xor a
    ld mb,a
    ld.lil a,(rt_mos_fn)    ; (MB is 0 now: a 24-bit address)
    rst.lis $08
    push af
    ld a,$04
    ld mb,a
    pop af
    ret

; HL (a 16-bit address in the data segment) -> HL(U) = 24-bit address
rt_hl24:
    ld (rt_p24),hl
    ld.lil hl,(rt_p24)
    ret
; DE likewise
rt_de24:
    ld (rt_p24),de
    ld.lil de,(rt_p24)
    ret

rt_agon_init:
    ld a,$08                ; mos_sysvars -> IX(U)
    call rt_mos
    ld.lil (rt_sysvars),ix
    ld.lil a,(ix+$27)       ; sysvar_scrMode: the mode MOS was in (before
    ld (rt_mos_mode),a      ; the program changes it)
    ld a,$1E                ; mos_getkbmap -> IX(U)
    call rt_mos
    ld.lil (rt_kbmap),ix
    call rt_nocursor
    ld a,15                 ; white ink
    call rt_set_ink
    jp rt_cls

; VDU 23,1,0: no text cursor
rt_nocursor:
    ld a,23
    call rt_vdu
    ld a,1
    call rt_vdu
    xor a
    call rt_vdu
    ret

; ---- VDU output ----
; A to the VDP at once, also while the output is batched
rt_vdu_now:
    db $49,$D7              ; rst.lis $10
    ret

; A to the VDP: at once (MOS RST $10), or into the batch (vdu_batch) that
; rt_vb_flush sends as one VDP buffer and runs there: the VDP then does not
; do its keyboard and event work between the commands. All registers kept.
rt_vdu:
    push af
    ld a,(rt_vb_on)
    or a
    jr nz,.b
    pop af
    db $49,$D7              ; rst.lis $10
    ret
.b:
    pop af
    push hl
    ld hl,(rt_vb_p)         ; (the next free byte)
    ld (hl),a
    inc hl
    ld (rt_vb_p),hl
    push af
    ld a,l                  ; full?
    cp RT_VB_END_L
    jr z,.f
.n:
    pop af
    pop hl
    ret
.f:
    ld a,h
    cp RT_VB_END_H
    jr nz,.n
    push bc
    push de
    call rt_vb_part
    pop de
    pop bc
    jr .n

; HL = the number of bytes collected (A kept)
rt_vb_count:
    push de
    ld hl,(rt_vb_p)
    ld de,rt_vb_buf
    or a
    sbc hl,de
    pop de
    ret

; the batch to the VDP: 23,0,&A0,id;0,n; and the n bytes (RST $18) for each
; part, then 23,0,&A0,id;1 (call) and 23,0,&A0,id;2 (clear). A full batch is
; sent as a part, without the call: the VDP runs the parts as one stream, so
; a command may go on in the next part. All registers kept.
RT_VB_SIZE  equ 2048
RT_VB_ID    equ $7E00
RT_VB_CB    equ $7E01       ; called by the VDP at its VSYNC: call, clear
rt_vb_flush:
    push af
    ld a,(rt_vb_open)
    push hl
    call rt_vb_count
    or h
    or l
    jr z,.e
    push bc
    push de
    call rt_vb_part
    ld hl,rt_vb_cc          ; call, clear
    ld bc,12
    call rt_vb_send
    xor a
    ld (rt_vb_open),a
    pop de
    pop bc
.e:
    pop hl
    pop af
    ret

; vsync()'s flush: with vdp_sync(false) the batch is only written; the VDP
; runs it at its next VSYNC (buffer RT_VB_CB, set up the first time), so
; every frame shows one whole batch. All registers kept.
rt_vb_frame:
    push af
    ld a,(rt_swapped)       ; a swap this frame (double-buffered): it waited
    or a                    ; for the VSYNC itself; a VSYNC call could run
    jr nz,.sw               ; a swap written but not yet called, and wait
    ld a,(rt_vs_wait)       ; for one more
    or a
    jr nz,.now
    ld a,(rt_vb_on)
    or a
    jr z,.now
    push bc
    push de
    push hl
    ld a,(rt_vb_cb)
    or a
    jr nz,.w
    inc a
    ld (rt_vb_cb),a
    ld hl,rt_vb_cbset
    ld bc,34
    call rt_vb_send
.w:
    call rt_vb_part
    xor a
    ld (rt_vb_open),a
    pop hl
    pop de
    pop bc
    pop af
    ret
.now:
    pop af
    jp rt_vb_flush
.sw:
    pop af
    jp rt_vb_nocb

; the VSYNC call off (vdp_sync(true), vdu_batch(false), the end): what was
; written goes, and is run now. All registers kept.
rt_vb_nocb:
    push af
    ld a,(rt_vb_cb)
    or a
    jr z,.e
    push bc
    push de
    push hl
    call rt_vb_part
    ld hl,rt_vb_cbdel       ; no callback; call, clear
    ld bc,20
    call rt_vb_send
    xor a
    ld (rt_vb_open),a
    ld (rt_vb_cb),a
    pop hl
    pop de
    pop bc
.e:
    pop af
    jp rt_vb_flush

; the collected bytes as a part of the batch (AF BC DE HL changed)
rt_vb_part:
    call rt_vb_count
    ld a,h
    or l
    ret z
    ld a,1
    ld (rt_vb_open),a
    ld a,l
    ld (rt_vb_hdr+6),a
    ld a,h
    ld (rt_vb_hdr+7),a
    ld hl,rt_vb_hdr         ; write n
    ld bc,8
    call rt_vb_send
    call rt_vb_count
    push hl
    pop bc
    ld hl,rt_vb_buf
    call rt_vb_send
    ld hl,rt_vb_buf
    ld (rt_vb_p),hl
    ret

; batching off for a while (a command whose data follows by RST $18), and
; back on; all registers kept
rt_vb_off:
    call rt_vb_flush
    push af
    ld a,(rt_vb_on)
    ld (rt_vb_was2),a
    xor a
    ld (rt_vb_on),a
    pop af
    ret
rt_vb_back:
    push af
    ld a,(rt_vb_was2)
    ld (rt_vb_on),a
    pop af
    ret

; HL = address in the data segment, BC = count: RST $18
rt_vb_send:
    call rt_hl24
    ld a,c                  ; BC(U) = 0:B:C
    ld e,b
    ld bc,0
    ld c,a
    ld b,e
    xor a
    ld mb,a                 ; (MOS takes all 24 bits of HL only with MB = 0)
    rst.lis $18
    ld a,$04
    ld mb,a
    ret

rt_space:
    ld a,' '
; A = character (10 = new line); the VDU control codes are not printable
rt_putc:
    cp 10
    jr z,rt_newline
    cp 32
    jr c,.bad
    cp 127
    jr c,.ok
.bad:
    ld a,'?'
.ok:
    ld (rt_tsh_ch),a
    ld a,(rt_tsh_on)
    or a
    call nz,rt_tsh_put
    ld a,(rt_tsh_ch)
    call rt_vdu
    ret

rt_newline:
    ld a,(rt_tsh_on)
    or a
    call nz,rt_tsh_nl
    ld a,13
    call rt_vdu
    ld a,10
    call rt_vdu
    ret

rt_cls:
    ld a,12
    call rt_vdu
    call rt_lk_spr        ; (VDU 12 turns the sprites off: on again)
    xor a
    ld (rt_row),a
    ld (rt_col),a
    ld (rt_tcx),a
    ld (rt_tcy),a
    ld a,(rt_tsh_on)
    or a
    ret z
    jp rt_tsh_cls

; A = row (the column follows with rt_set_col)
rt_set_row:
    ld (rt_row),a
    ret

; A = column: VDU 31, column, row (the graphics modes have 30 rows: a
; row below the last one is the last one)
rt_set_col:
    ld (rt_col),a
    ld (rt_tcx),a
    ld a,(rt_gfx)
    or a
    jr z,.r
    push hl
    ld hl,rt_trows
    ld a,(rt_row)
    cp (hl)
    jr c,.r0
    ld a,(hl)               ; the last row
    dec a
    ld (rt_row),a
.r0:
    pop hl
.r:
    ld a,(rt_row)
    ld (rt_tcy),a
    ld a,31
    call rt_vdu
    ld a,(rt_col)
    call rt_vdu
    ld a,(rt_row)
    call rt_vdu
    ret

; A = ink 0..15 (LZ80N's colour order) -> VDU 17, colour
rt_set_ink:
    and 15
    ld e,a
    ld d,0
    ld hl,rt_ink_map
    ld a,(rt_gfx)
    or a
    jr z,.t
    ld hl,rt_ink_rgb
.t:
    add hl,de
    ld a,17
    call rt_vdu
    ld a,(hl)
    ld (rt_tink),a
    call rt_vdu
    ret
; LZ80N's colours (black, blue, red, magenta, green, cyan, yellow, white)
; -> the Agon's default palette (black, red, green, yellow, blue, magenta, cyan, white)
rt_ink_map: db 0,4,1,5,2,6,3,7, 8,12,9,13,10,14,11,15
; the same in the graphics modes' RGB222 palette
rt_ink_rgb: db 0,2,32,34,8,10,40,42, 21,3,48,51,12,15,60,63

; HL = string: print it
rt_print_pstr:
    ld a,(hl)
    or a
    ret z
    ld b,a
    inc hl
; HL = text, B = length (1..255)
rt_print_n:
    ld a,(hl)
    push hl
    push bc
    call rt_emit
    pop bc
    pop hl
    inc hl
    djnz rt_print_n
    ret

; ---- frames and keys ----
; IX(U) = MOS system variables
rt_sysix:
    ld.lil ix,(rt_sysvars)
    ret

; wait for the next frame (sysvar_time grows by 2 every VBLANK)
rt_vsync:
    call rt_vb_frame
    ld a,(rt_tsh_on)
    or a
    call nz,rt_tsh_idle
    push ix
    call rt_sysix
    ld a,(rt_vs_wait)       ; (vdp_sync(false): no)
    or a
    jr z,.t
    ld a,(rt_gfx)           ; graphics: first let the VDP catch up (a cursor
    or a                    ; position request is answered after everything
    jr z,.t                 ; sent before it), so what is drawn after the
    ld.lil a,(ix+4)         ; frame starts is drawn at once, not while the
    and $FE                 ; frame is being shown
    ld.lil (ix+4),a
    ld a,23                 ; (a question to the VDP goes at once, not
    call rt_vdu_now         ; batched)
    xor a
    call rt_vdu_now
    ld a,$82
    call rt_vdu_now
    ld bc,0
.s:
    ld.lil a,(ix+4)
    rrca
    jr c,.c
    dec bc
    ld a,b
    or c
    jr nz,.s
    jr .t
.c:
    ld a,(rt_swapped)       ; the VDP has caught up with a swap (VDU 23,0,
    or a                    ; $C3), which waited for a VSYNC itself: the
    jr z,.t                 ; frame has begun, waiting for one more would
    xor a                   ; show every picture for two frames
    ld (rt_swapped),a
    jr .d
.t:
    xor a
    ld (rt_swapped),a
    ld.lil a,(ix+0)
.w:
    cp.lil (ix+0)
    jr z,.w
.d:
    pop ix
    ld a,(rt_spr_dirty)
    or a
    jp z,rt_lk_snd
    xor a
    ld (rt_spr_dirty),a
    ld a,23                 ; VDU 23,27,15: the sprites' changes on screen
    call rt_vdu
    ld a,27
    call rt_vdu
    ld a,15
    call rt_vdu
    jp rt_lk_snd

; `far` arrays: HL = offset (16 bits), DE = the array (24 bits) -> HL =
; the element's 24-bit address. (No memory in between: the frame interrupt
; may use far arrays too.) A is kept.
rt_far_addr:
    push de
    ld.lil de,0
    ld e,l
    ld d,h
    pop hl
    add.lil hl,de
    ret

; HL = 24-bit address, BC = length (1..65536): clear
rt_zero24:
    ld.lil (hl),0
    push hl
    pop de
    inc.lil de
    dec.lil bc
    ld a,b
    or c
    ret z
    ldir.lil
    ret

; HL = source, DE = destination, BC = length (dma_copy)
rt_dma_copy:
    ld a,b
    or c
    ret z
    ldir
    ret

; DE = destination, BC = length, A = value
rt_dma_fill:
    ld h,a
    ld a,b
    or c
    ret z
    ld a,h
    ld (de),a
    dec bc
    ld a,b
    or c
    ret z
    ld h,d
    ld l,e
    inc de
    ldir
    ret

; HL = frames since the start (sysvar_time / 2, 16 bits)
rt_frames_get:
    push ix
    call rt_sysix
    ld.lil a,(ix+2)
    ld.lil h,(ix+1)
    ld.lil l,(ix+0)
    pop ix
    rra
    rr h
    rr l
    ret

; HL = number of frames
rt_pause:
    ld a,h
    or l
    ret z
    push hl
    call rt_vsync
    pop hl
    dec hl
    jr rt_pause

; A = 1 if any key is held (the MOS keyboard map has a bit per key)
rt_any_key:
    ld.lil hl,(rt_kbmap)
    xor a
    ld b,16
.l:
    or.lil (hl)
    inc.lil hl
    djnz .l
    or a
    ret z
    ld a,1
    ret

; wait until all keys are released, then for a key press
rt_wait_key:
    call rt_vsync
    call rt_any_key
    or a
    jr nz,rt_wait_key
.p:
    call rt_vsync
    call rt_any_key
    or a
    jr z,.p
    ret

; A = key code (KEY_ constant: row*8 + bit) -> A = 1 if pressed
rt_key:
    and 63
    ld e,a
    ld d,0
    ld hl,rt_key_map
    add hl,de
    ld a,(hl)               ; key number in the MOS map, $FF = none
    cp $FF
    jr z,.no
    call rt_key_bit
    ret z
    ld a,1
    ret
.no:
    xor a
    ret

; A = MOS key number -> NZ if the key is held
rt_key_bit:
    ld c,a
    rrca
    rrca
    rrca
    and 15
    ld e,a                  ; byte of the map
    ld.lil hl,(rt_kbmap)
    ld a,l
    add a,e
    ld l,a
    ld a,h
    adc a,0
    ld h,a
    ld.lil b,(hl)
    ld a,c
    and 7
    ld e,a
    ld d,0
    ld hl,rt_bitmask
    add hl,de
    ld a,(hl)
    and b
    ret
rt_bitmask: db 1,2,4,8,16,32,64,128

; C = the joystick bits (0 right, 1 left, 2 down, 3 up, 4 fire, 5 second
; button, which sets bit 4 too) of joystick port D + 1 of the Console8,
; D = 0 / 1. Port 1: up PC1, down PC3, left PC5, right PC7, the buttons PD5
; and PD7; port 2 the pin before each; low when pressed
rt_joy:
    ld bc,$009E             ; PC_DR
    in a,(c)
    cpl
    bit 0,d
    jr z,.p1
    add a,a                 ; port 2: its pins to the places of port 1's
.p1:
    ld c,0
    rla                     ; PC7: right
    rl c
    rla                     ; (PC6)
    rla                     ; PC5: left
    jr nc,.l
    set 1,c
.l:
    rla                     ; (PC4)
    rla                     ; PC3: down
    jr nc,.d
    set 2,c
.d:
    rla                     ; (PC2)
    rla                     ; PC1: up
    jr nc,.u
    set 3,c
.u:
    push bc
    ld bc,$00A2             ; PD_DR
    in a,(c)
    pop bc
    cpl
    bit 0,d
    jr z,.p2
    add a,a
.p2:
    bit 5,a
    jr z,.f
    set 4,c
.f:
    rla                     ; PD7
    ret nc
    set 4,c
    set 5,c
    ret

; A = 0: the first joystick, else the second -> A = its bits
rt_kempston_n:
    or a
    jr z,rt_kempston
rt_kempston2:
    ld d,1
    call rt_joy
    ld a,c
    ret

; A = the bits of the first joystick, the cursor keys and space
rt_kempston:
    ld d,0
    call rt_joy
    ld hl,rt_kj_keys
    ld b,5
.k:
    ld a,(hl)
    inc hl
    push bc
    push hl
    call rt_key_bit
    pop hl
    pop bc
    jr z,.n
    ld a,c
    or (hl)
    ld c,a
.n:
    inc hl
    djnz .k
    ld a,c
    ret
; MOS key number, the joystick bit: right, left, down, up, space
rt_kj_keys: db 121,1, 25,2, 41,4, 57,8, 98,16
; KEY_ constants -> MOS keyboard map bit (-INKEY - 1)
rt_key_map:
    db 0,97,66,82,99,$FF,$FF,$FF        ; CAPS(Shift) Z X C V
    db 65,81,50,67,83,$FF,$FF,$FF       ; A S D F G
    db 16,33,34,51,35,$FF,$FF,$FF       ; Q W E R T
    db 48,49,17,18,19,$FF,$FF,$FF       ; 1 2 3 4 5
    db 39,38,21,36,52,$FF,$FF,$FF       ; 0 9 8 7 6
    db 55,54,37,53,68,$FF,$FF,$FF       ; P O I U Y
    db 73,86,70,69,84,$FF,$FF,$FF       ; ENTER L K J H
    db 98,1,101,85,100,$FF,$FF,$FF      ; SPACE SYM(Ctrl) M N B
"#;

/// `interrupt frame` on the Agon: the handler is put in front of MOS's
/// VBLANK handler (vector $32, GPIO port B pin 1) with mos_setintvector, and
/// MOS's handler (which acknowledges the interrupt) runs after it. The
/// handler runs with every register saved and the data segment selected.
/// The generated code follows with `call i_frame / jp rt_isr_end`.
pub const IRQ: &str = r#"
; ---- frame interrupt ----
rt_irq_install:
    ld e,$32
    ld.lil hl,rt_isr
    ld a,$14                ; mos_setintvector: HL = the previous handler
    call rt_mos
    ld.lil (rt_isr_old+1),hl
    ret
rt_irq_restore:
    ld.lil hl,(rt_isr_old+1)
    ld.lil de,0
    or a
    sbc.lil hl,de
    ret z                   ; not installed
    ld e,$32
    ld a,$14
    call rt_mos
    ld.lil hl,0
    ld.lil (rt_isr_old+1),hl
    ret
rt_isr_end:
    pop af
    ld mb,a
    exx
    ex af,af'
    pop hl
    pop de
    pop bc
    pop af
    ex af,af'
    exx
    pop iy
    pop ix
    pop hl
    pop de
    pop bc
    pop af
rt_isr_old:
    jp 0                    ; MOS's handler (patched)
rt_isr:
    push af
    push bc
    push de
    push hl
    push ix
    push iy
    exx
    ex af,af'
    push af
    push bc
    push de
    push hl
    ex af,af'
    exx
    ld a,mb
    push af
    ld a,$04
    ld mb,a
"#;

/// Graphics through the VDP (`plot`, `hline`, `point`, `layer2_*`). The
/// screen is a 64-colour mode with pixel coordinates (origin top left) and a
/// palette where colour n is RGB222 n, so RRRGGGBB colours map
/// by dropping their low bits. L2_256 draws 256x192 in the middle of the
/// 320x240 screen; with `layer2_flip` the mode is double-buffered.
pub const GFX: &str = r#"
; ---- graphics (VDP) ----
; HL = a 16-bit value to the VDP, low byte first
rt_vdu16:
    ld a,l
    call rt_vdu
    ld a,h
    call rt_vdu
    ret

; A = RRRGGGBB -> A = 00RRGGBB (TRANSPARENT $E3 -> black)
rt_rgb222:
    cp $E3
    jr nz,.c
    xor a
    ret
.c:
    push bc
    ld b,a
    and 3
    ld c,a
    ld a,b
    rrca
    and $0C
    or c
    ld c,a
    ld a,b
    rrca
    rrca
    and $30
    or c
    pop bc
    ret

; A = colour (RRRGGGBB): GCOL 0, colour (B, C, D, E, HL preserved); not
; sent again while the colour stays the same (rt_gcol_c)
rt_gcol:
    call rt_rgb222
    push hl
    ld hl,rt_gcol_c
    cp (hl)
    pop hl
    ret z
    ld (rt_gcol_c),a
    push af
    ld a,18
    call rt_vdu
    xor a
    call rt_vdu
    pop af
    call rt_vdu
    ret

; the graphics viewport (rt_vp_l), (rt_vp_t) .. (rt_vp_r), (rt_vp_b): two
; moves and VDU 23,0,&9D (VDU 24 would make the VDP send its mode packet)
rt_vp_set:
    xor a
    ld (rt_vp_nar),a
    ld hl,(rt_vp_l)
    ld de,(rt_vp_t)
    ld a,4
    call rt_plot_xy
    ld hl,(rt_vp_r)
    ld de,(rt_vp_b)
    ld a,4
    call rt_plot_xy
    ld a,23
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$9D
    jp rt_vdu
; the whole screen again
rt_vp_full:
    ld hl,0
    ld (rt_vp_l),hl
    ld (rt_vp_t),hl
    ld hl,(rt_l2wid)
    dec hl
    ld (rt_vp_r),hl
    ld a,(rt_l2hmax)
    ld l,a
    ld h,0
    ld (rt_vp_b),hl
    jp rt_vp_set

; the graphics viewport the whole screen again, if a band operation left
; it narrow. All registers but AF kept.
rt_vp_chk:
    ld a,(rt_vp_nar)
    or a
    ret z
    push hl
    push de
    call rt_vp_full
    pop de
    pop hl
    ret

; A = PLOT code, HL = x, DE = y: VDU 25, code, x; y; (registers preserved but A)
rt_plot_xy:
    push af
    ld a,(rt_vp_nar)        ; a narrow graphics viewport left by a band
    or a                    ; operation: the whole screen first
    jr z,.go
    push hl
    push de
    call rt_vp_full
    pop de
    pop hl
.go:
    ld a,(rt_vb_on)         ; batched: the 6 bytes straight into the batch
    or a
    jr z,.slow
    pop af
    push af
    push bc
    ld b,a
    push de
    push hl
    ld hl,(rt_vb_p)
    ld de,(rt_vb_buf + RT_VB_SIZE - 6) & $FFFF
    or a
    sbc hl,de
    jr nc,.sl2
    ld hl,(rt_vb_p)
    ld (hl),25
    inc hl
    ld (hl),b
    inc hl
    pop de
    ld (hl),e
    inc hl
    ld (hl),d
    inc hl
    pop bc
    ld (hl),c
    inc hl
    ld (hl),b
    inc hl
    ld (rt_vb_p),hl
    ex de,hl
    ld d,b
    ld e,c
    pop bc
    pop af
    ret
.sl2:                       ; the batch is (nearly) full: byte by byte
    pop hl
    pop de
    pop bc
.slow:                      ; (a block with RST $18 is no faster: MOS sends
                            ; it byte by byte too)
    ld a,25
    call rt_vdu
    pop af
    call rt_vdu
    call rt_vdu16
    ex de,hl
    call rt_vdu16
    ex de,hl
    ret

; HL = x, D = y, A = colour
rt_plot:
    call rt_gcol
    ld e,d
    ld d,0
    ld a,69                 ; plot a point, absolute
    jp rt_plot_xy

; HL = x, D = y, BC = length, A = colour
rt_hline:
    push af
    ld a,b
    or c
    jr nz,.go
    pop af
    ret
.go:
    pop af
    call rt_gcol
    ld e,d
    ld d,0
    ld a,4                  ; move
    call rt_plot_xy
    add hl,bc
    dec hl
    ld a,5                  ; line to
    jp rt_plot_xy

; HL = x, D = y -> A = colour (RRRGGGBB) of the pixel; 0 if the VDP does
; not answer
rt_point:
    call rt_vb_flush        ; (a question to the VDP: not batched)
    ld a,(rt_vb_on)
    push af
    xor a
    ld (rt_vb_on),a
    call .q
    ld b,a
    pop af
    ld (rt_vb_on),a
    ld a,b
    ret
.q:
    push ix
    call rt_sysix
    ld.lil a,(ix+4)         ; sysvar_vpd_pflags: clear the "point" flag
    and $FB
    ld.lil (ix+4),a
    ld a,23
    call rt_vdu_now
    xor a
    call rt_vdu_now
    ld a,$84
    call rt_vdu_now
    call rt_vdu16
    ld l,d
    ld h,0
    call rt_vdu16
    ld bc,0
.w:
    ld.lil a,(ix+4)
    and 4
    jr nz,.got
    dec bc
    ld a,b
    or c
    jr nz,.w
    pop ix
    xor a
    ret
.got:
    ld.lil a,(ix+$16)       ; sysvar_scrpixelIndex: RGB222 (our palette)
    pop ix
    ; 00RRGGBB -> RRRGGGBB (the top bit of R and G repeated below them)
    ld b,a
    and 3
    ld c,a
    ld a,b
    and $0C
    add a,a
    ld e,a
    ld a,b
    and $08
    rrca
    or e
    or c
    ld c,a
    ld a,b
    and $30
    add a,a
    add a,a
    ld e,a
    ld a,b
    and $20
    or e
    or c
    ret

; A = colour: clear the graphics area (background GCOL, CLG)
rt_l2_clear:
    call rt_rgb222
    ld (rt_l2bg),a          ; (layer2_scroll fills with it)
    push af
    ; double-buffered 256x192: the border too (the VDP draws software
    ; sprites into the buffer, where only a clear takes them away again;
    ; hardware sprites are not in it)
    ld a,(rt_tsh_on)
    or a
    jr z,.v
    ld a,(rt_l2mode)
    or a
    jr nz,.v
    ld a,(rt_spr_hw)
    or a
    jr nz,.v
    ld a,2                  ; (the text outside the picture too)
    ld (rt_tsh_bd),a
    xor a
    ld (rt_vp_nar),a
    ld hl,rt_l2_full
    ld b,17
.f:
    ld a,(hl)
    call rt_vdu
    inc hl
    djnz .f
    ld a,16                 ; CLG (black)
    call rt_vdu
    ld a,(rt_l2mode)
    call rt_l2_view
.v:
    ld a,18
    call rt_vdu
    xor a
    call rt_vdu
    call rt_vp_chk
    pop af
    or $80
    call rt_vdu
    ld a,16
    call rt_vdu
    ret

; show the buffer drawn into (double-buffered modes; else wait for VSYNC)
rt_l2_flip:
    ld a,(rt_tsh_on)
    or a
    jr z,rt_l2_swap
    call rt_tsh_draw
    ld a,1
    ld (rt_flipped),a
    xor a
    ld (rt_tsh_dirty),a
rt_l2_swap:
    ld a,1
    ld (rt_swapped),a
    ; double-buffered: the VDP draws every visible sprite into the buffer
    ; again after each drawing command while sprites are active, so they are
    ; active only for the swap: switched on just before it (which draws them
    ; once, over the graphics and the text), and right after it only
    ; sprite 0 stays active. (Not none: VDU 23,27,7,0 removes the sprite
    ; list, and the VDP's scanline interrupt may still be walking it on the
    ; other core: switching it off and on every frame crashed the VDP after
    ; a few seconds. With 1 the list stays, only its length changes.)
    ld a,(rt_tsh_on)
    or a
    jr z,.s
    ld a,(rt_spr_gate)
    cp 2
    call nc,rt_spr_count
.s:
    ld a,23
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$C3
    call rt_vdu
    call rt_vb_flush        ; (the picture is complete: batched, it goes now)
    ld a,(rt_tsh_on)
    or a
    ret z
    ld a,(rt_spr_gate)
    cp 2
    ret c
    ld a,1
; VDU 23,27,7,A: the first A sprites active on the VDP
rt_spr_count:
    push af
    ld a,23
    call rt_vdu
    ld a,27
    call rt_vdu
    ld a,7
    call rt_vdu
    pop af
    call rt_vdu
    ret

; A = L2_256 / L2_320 / L2_640: screen mode, pixel coordinates, palette
rt_l2_setmode:
    cp 4
    ret nc
    call rt_vb_flush        ; (a mode change is not batched)
    push af
    ld a,(rt_vb_on)
    ld (rt_vb_was),a
    xor a
    ld (rt_vb_on),a
    pop af
    call .m0
    ld a,(rt_vb_was)
    ld (rt_vb_on),a
    ret
.m0:
    ld (rt_l2mode),a
    ld b,a
    ld a,$FF                ; a new mode: the graphics colour is not known
    ld (rt_gcol_c),a
    ld a,b
    ld c,8                  ; 320x240, 64 colours
    cp 2
    jr nz,.m2
    ld c,3                  ; 640x240, 64 colours
.m2:
    cp 3
    jr nz,.m
    ld c,12                 ; 320x200, 64 colours
.m:
    ld a,(rt_lk_dbl)
    or a
    jr z,.s
    ld a,(rt_l2mode)
    cp 2
    jr z,.s                 ; (640x240x64 has no double-buffered mode)
    set 7,c
.s:
    ld a,22
    call rt_vdu
    ld a,c
    call rt_vdu
    push bc                 ; (the sprites, activated before: the new mode
    call rt_lk_spr        ; draws them only when told again)
    pop bc
    ld a,23                 ; VDU 23,0,&C0,0: pixel coordinates
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$C0
    call rt_vdu
    xor a
    call rt_vdu
    ld b,0                  ; VDU 19, n, n, 0, 0, 0: colour n = RGB222 n
.pal:
    ld a,19
    call rt_vdu
    ld a,b
    call rt_vdu
    ld a,b
    call rt_vdu
    xor a
    call rt_vdu
    xor a
    call rt_vdu
    xor a
    call rt_vdu
    inc b
    ld a,b
    cp 64
    jr c,.pal
    ld a,1
    ld (rt_gfx),a           ; text colours from the RGB222 palette now
    ld a,23                 ; VDU 23,16,1,&FE: scroll protection (no scroll
    call rt_vdu             ; before a character in the last column)
    ld a,16
    call rt_vdu
    ld a,1
    call rt_vdu
    ld a,$FE
    call rt_vdu
    ld a,c                  ; double-buffered: the text is redrawn at each flip
    rlca
    and 1
    ld (rt_tsh_on),a
    ld a,(rt_l2mode)        ; 16 bytes a mode in rt_l2_modes
    add a,a
    add a,a
    add a,a
    add a,a
    ld e,a
    ld d,0
    ld hl,rt_l2_modes
    add hl,de
    ld e,(hl)
    inc hl
    ld d,(hl)
    inc hl
    ld (rt_l2wid),de
    ld a,(rt_l2mode)        ; 40 or 80 columns
    cp 2
    ld a,40
    jr nz,.c
    ld a,80
.c:
    ld (rt_tcols),a
    ld a,(hl)
    inc hl
    ld (rt_l2hmax),a
    ld a,(hl)               ; text rows
    inc hl
    ld (rt_trows),a
    dec a                   ; the kept text scrolls (rows - 1) * 80 bytes
    ld d,a
    ld e,80
    mlt de
    ld (rt_tsh_scn),de
    xor a                   ; the screen is cleared: black
    ld (rt_l2bg),a
    call rt_l2_view0
    call rt_nocursor
    ld a,15
    call rt_set_ink
    jp rt_cls
; A = mode: its graphics origin and viewport
rt_l2_view:
    add a,a
    add a,a
    add a,a
    add a,a
    add a,4
    ld e,a
    ld d,0
    ld hl,rt_l2_modes
    add hl,de
rt_l2_view0:
    xor a                   ; (VDU 24 below)
    ld (rt_vp_nar),a
    ld a,29                 ; VDU 29, x; y;: graphics origin
    call rt_vdu
    ld b,4
.o:
    ld a,(hl)
    call rt_vdu
    inc hl
    djnz .o
    ld a,24                 ; VDU 24, left; bottom; right; top;: graphics viewport
    call rt_vdu
    ld b,8
.v:
    ld a,(hl)
    call rt_vdu
    inc hl
    djnz .v
    ret
; the whole 320x240 screen, a black background
rt_l2_full:
    db 29
    dw 0,0
    db 24
    dw 0,239,319,0
    db 18,0,$80

; ---- the text of a double-buffered screen ----
; The VDP draws text into the buffer being drawn, so in a double-buffered
; mode the text is kept in rt_tsh_chars / rt_tsh_inks (80x30 each) and
; drawn again before every flip, over the graphics. rt_tcx / rt_tcy follow the text cursor; rt_tcx = columns means
; "wrap before the next character" (scroll protection).

; HL = rt_tcy * 80 + rt_tcx (rows are 80 bytes apart in every mode)
rt_tsh_off:
    ld a,(rt_tcy)
    call rt_tsh_row
    ld d,0
    ld a,(rt_tcx)
    ld e,a
    add hl,de
    ret
; HL = row B * 80
rt_tsh_off0:
    ld a,b
; HL = row A * 80
rt_tsh_row:
    ld l,a
    ld h,0
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl               ; * 16
    ld d,h
    ld e,l
    add hl,hl
    add hl,hl               ; * 64
    add hl,de               ; * 80
    ret

; the character in rt_tsh_ch, in ink rt_tink, at the cursor
rt_tsh_put:
    push bc
    push de
    push hl
    ld a,(rt_tcols)
    ld b,a
    ld a,(rt_tcx)
    cp b
    call nc,rt_tsh_nl0
    ld a,(rt_tcy)           ; (the rows with text: rt_tsh_lo .. rt_tsh_hi)
    ld hl,rt_tsh_lo
    cp (hl)
    jr nc,.lo
    ld (hl),a
.lo:
    inc hl
    cp (hl)
    jr c,.hi
    ld (hl),a
.hi:
    call rt_tsh_off
    ld de,(rt_lk_tsh)
    add hl,de
    ld a,(rt_tsh_ch)
    ld (hl),a
    ld de,RT_TSH_SIZE
    add hl,de
    ld a,(rt_tink)
    ld (hl),a
    ld hl,rt_tcx
    inc (hl)
    ld a,1
    ld (rt_tsh_dirty),a
    inc a                   ; the border rows: into both buffers
    ld (rt_tsh_bd),a
    pop hl
    pop de
    pop bc
    ret

; a new line: column 0, the next row; the text scrolls below the last row
rt_tsh_nl:
    push bc
    push de
    push hl
    call rt_tsh_nl0
    pop hl
    pop de
    pop bc
    ret
rt_tsh_nl0:
    xor a
    ld (rt_tcx),a
    ld a,(rt_tcy)
    inc a
    ld hl,rt_trows
    cp (hl)
    jr nc,.scroll
    ld (rt_tcy),a
    ret
.scroll:
    ld hl,rt_tsh_lo         ; (the rows with text move up too)
    ld a,(hl)
    or a
    jr z,.l0
    dec (hl)
.l0:
    inc hl
    ld a,(hl)
    or a
    jr z,.h0
    dec (hl)
.h0:
    ld hl,(rt_lk_tsh)       ; the characters, then the inks, up a row
    call .up
    ld hl,(rt_lk_tsh)
    ld de,RT_TSH_SIZE
    add hl,de
    call .up
    ld hl,(rt_lk_tsh)       ; the last row: spaces
    ld de,(rt_tsh_scn)
    add hl,de
    ld b,80
.sp:
    ld (hl),' '
    inc hl
    djnz .sp
    ret
; HL = a block of rows: rows 1.. move up one row
.up:
    ld d,h
    ld e,l
    ld bc,80
    add hl,bc
    ld bc,(rt_tsh_scn)
    ldir
    ret

; vsync without a layer2_flip since the last one (a program waiting, e.g.
; for a key): text written since then goes into both buffers (draw, swap,
; draw), else it would not be seen until the next flip
rt_tsh_idle:
    ld a,(rt_flipped)
    or a
    jr nz,.f
    ld a,(rt_tsh_dirty)
    or a
    ret z
    xor a
    ld (rt_tsh_dirty),a
    call rt_tsh_draw
    call rt_l2_swap
    jp rt_tsh_draw
.f:
    xor a
    ld (rt_flipped),a
    ret

rt_tsh_cls:
    ld a,2
    ld (rt_tsh_bd),a
    ld a,1
    ld (rt_tsh_dirty),a
    ld a,$FF                ; no row has text
    ld (rt_tsh_lo),a
    xor a
    ld (rt_tsh_hi),a
    ld hl,(rt_lk_tsh)
    ld d,h
    ld e,l
    inc de
    ld bc,RT_TSH_SIZE - 1
    ld (hl),' '
    ldir
    ret

; draw the kept text (VDU 31 at the start of every run, VDU 17 when the
; ink changes), then put the cursor and the ink back
rt_tsh_draw:
    ld a,$FF
    ld (rt_tsh_ink),a
    ld a,(rt_tsh_lo)        ; only the rows that may have text
    ld b,a
    ld a,(rt_tsh_hi)
    ld c,a
    ; L2_256: rows 0..2 and 27..29 are outside the picture, where no
    ; drawing reaches (the graphics viewport): drawn into each buffer once
    ; after a change (rt_tsh_bd), then only the rows over the picture
    ld hl,rt_tsh_bd
    ld a,(hl)
    or a
    jr z,.pic
    dec (hl)
    jr .rng
.pic:
    ld a,(rt_l2mode)
    or a
    jr nz,.rng
    ld a,b
    cp 3
    jr nc,.lo3
    ld b,3
.lo3:
    ld a,c
    cp 27
    jr c,.rng
    ld c,26
.rng:
    ld a,c
    cp b
    ret c                   ; (nothing drawn: the cursor and ink as they are)
    inc a
    ld (rt_tsh_end),a
    call rt_tsh_off0        ; HL = row B
    ld de,(rt_lk_tsh)
    add hl,de
.row:
    ld c,0                  ; column
    ld a,1
    ld (rt_tsh_run),a       ; 1: a new run starts at the next character
.col:
    ld a,(hl)
    cp ' '
    jr nz,.ch
    ld a,1
    ld (rt_tsh_run),a
    push bc                 ; pass over the spaces after it
    ld a,(rt_tcols)
    dec a
    sub c
    jr z,.last              ; (this was the last column)
    ld b,a
    ld a,' '
.sk:
    inc hl
    cp (hl)
    jr nz,.found
    djnz .sk
    inc b                   ; none: at the last column, a space
.found:
    ld a,(rt_tcols)
    sub b
    pop bc
    ld c,a
    ld a,(hl)
    cp ' '
    jr z,.next
    jr .ch
.last:
    pop bc
    jr .next
.ch:
    push hl
    ld de,RT_TSH_SIZE
    add hl,de
    ld a,(rt_tsh_ink)
    cp (hl)
    jr z,.ink
    ld a,(hl)
    ld (rt_tsh_ink),a
    ld a,17
    call rt_vdu
    ld a,(hl)
    call rt_vdu
.ink:
    pop hl
    ld a,(rt_tsh_run)
    or a
    jr z,.put
    xor a
    ld (rt_tsh_run),a
    ld a,31
    call rt_vdu
    ld a,c
    call rt_vdu
    ld a,b
    call rt_vdu
.put:
    ld a,(hl)
    call rt_vdu
.next:
    inc hl
    inc c
    ld a,(rt_tcols)
    cp c
    jp nz,.col
    push de                 ; skip the unused part of a 40-column row
    ld de,80
    sub e
    neg
    ld e,a
    add hl,de
    pop de
    inc b
    ld a,(rt_tsh_end)
    cp b
    jp nz,.row
.end:
    ld a,17
    call rt_vdu
    ld a,(rt_tink)
    call rt_vdu
    ld a,31
    call rt_vdu
    ld a,(rt_tcols)
    ld b,a
    ld a,(rt_tcx)
    cp b
    jr c,.x
    ld a,b
    dec a
.x:
    call rt_vdu
    ld a,(rt_tcy)
    call rt_vdu
    ret

; ---- bitmaps and buffers (sprites, pictures) ----
; HL = width = height: VDU 23,27,&21,w;h;1: a bitmap from the buffer, RGBA2222
rt_bmp_create:
    ld a,23
    call rt_vdu
    ld a,27
    call rt_vdu
    ld a,$21
    call rt_vdu
    call rt_vdu16
    call rt_vdu16
    ld a,1
    call rt_vdu
    ret

; VDU 23,27,&20,HL;: select bitmap HL
rt_bmp_select:
    ld a,23
    call rt_vdu
    ld a,27
    call rt_vdu
    ld a,$20
    call rt_vdu
    jp rt_vdu16

; VDU 23,0,&A0,(rt_spr_buf);: a buffer command
rt_buf_cmd:
    ld a,23
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$A0
    call rt_vdu
    ld hl,(rt_spr_buf)
    jp rt_vdu16

rt_l2_modes:                ; width, height - 1, text rows, origin, viewport
    dw 256
    db 191,30
    dw 32,24                ; 256x192 in the middle of 320x240
    dw 0,191,255,0
    dw 320
    db 239,30
    dw 0,0
    dw 0,239,319,0
    dw 640
    db 239,30
    dw 0,0
    dw 0,239,639,0
    dw 320                  ; 320x200
    db 199,25
    dw 0,0
    dw 0,199,319,0
"#;

/// Sprites through the VDP. A pattern is a 16x16 RGBA2222 bitmap (the
/// compiler converts the sheet); mirroring, rotation and scaling are made
/// into extra bitmaps on first use, in buffer $4000 + variant * 64 +
/// pattern (variant = scale << 3 | mirror_x << 2 | mirror_y << 1 | rotate).
/// Changes show at the next `vsync` (VDU 23,27,15).
pub const SPR: &str = r#"
; ---- sprites (VDP) ----
SPR_BLANK equ $3FFF         ; a 16x16 transparent bitmap: sprites with no pattern

; A = pattern, HL = an image descriptor: the pattern is that picture, of
; any size (sprite_picture); uploaded on first use as an RGBA2222 bitmap.
; Mirroring, rotation and scaling do not apply to it.
rt_sprite_picture:
    and 63
    ex de,hl
    ld l,a
    ld h,0
    add hl,hl
    push hl
    ld bc,rt_spr_img
    add hl,bc
    ld (hl),e
    inc hl
    ld (hl),d
    pop hl
    ld bc,rt_spr_pat        ; (a loaded pattern: not 0)
    add hl,bc
    ld (hl),e
    inc hl
    ld (hl),d
    ret

; A = first pattern, HL = RGBA2222 data (256 bytes a pattern), D = count
rt_sprite_upload:
    ld b,a
.n:
    ld a,b
    and 63
    ld b,a
    push de
    push hl
    ex de,hl
    ld l,b                  ; rt_spr_pat[b] = the data
    ld h,0
    add hl,hl
    push bc
    ld bc,rt_spr_pat
    add hl,bc
    pop bc
    ld (hl),e
    inc hl
    ld (hl),d
    ld l,b                  ; not a picture
    ld h,0
    add hl,hl
    push bc
    ld bc,rt_spr_img
    add hl,bc
    pop bc
    xor a
    ld (hl),a
    inc hl
    ld (hl),a
    ld l,b                  ; no variant uploaded yet
    ld h,0
    add hl,hl
    add hl,hl
    push bc
    ld bc,rt_spr_up
    add hl,bc
    pop bc
    xor a
    ld (hl),a
    inc hl
    ld (hl),a
    inc hl
    ld (hl),a
    inc hl
    ld (hl),a
    push bc
    ld c,0
    call rt_spr_ensure      ; the plain bitmap now
    pop bc
    pop hl
    inc h                   ; next 256 bytes
    pop de
    inc b
    dec d
    jr nz,.n
    ret

; B = pattern, C = variant -> HL = buffer id of its bitmap, made if needed
rt_spr_ensure:
    ld l,b                  ; a picture (sprite_picture)?
    ld h,0
    add hl,hl
    ld de,rt_spr_img
    add hl,de
    ld e,(hl)
    inc hl
    ld d,(hl)
    ld a,d
    or e
    jr z,.pat
    ex de,hl                ; HL = its image descriptor: uploaded once,
    ld a,(hl)               ; the variant is not used
    and 1                   ; (flags: 1 loaded)
    call z,rt_spr_picup     ; (in the pictures' runtime)
.img:
    inc hl                  ; its buffer id
    ld a,(hl)
    inc hl
    ld h,(hl)
    ld l,a
    ret
.pat:
    ld l,c
    ld h,0
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    ld a,l
    or b
    ld l,a
    ld a,h
    or $40
    ld h,a
    push hl
    ld a,c                  ; the flag: rt_spr_up + b*4 + c/8, bit c&7
    rrca
    rrca
    rrca
    and 3
    ld e,a
    ld d,0
    ld l,b
    ld h,0
    add hl,hl
    add hl,hl
    add hl,de
    ld de,rt_spr_up
    add hl,de
    ld a,c
    and 7
    ld e,a
    inc e
    ld a,$80
.sh:
    rlca
    dec e
    jr nz,.sh
    ld e,a
    and (hl)
    jr nz,.have
    ld a,(hl)
    or e
    ld (hl),a
    pop hl
    push hl
    call rt_spr_make
.have:
    pop hl
    ret

; HL = buffer id, B = pattern, C = variant: make the bitmap
rt_spr_make:
    ld (rt_spr_buf),hl
    ld a,c
    ld (rt_spr_var),a
    ld l,b
    ld h,0
    add hl,hl
    ld de,rt_spr_pat
    add hl,de
    ld e,(hl)
    inc hl
    ld d,(hl)               ; DE = the pattern's pixels
    ld hl,rt_spr_tmp
    ld b,0                  ; row
.row:
    ld c,0                  ; column
.col:
    push hl
    ld a,(rt_spr_var)
    bit 2,a
    ld a,c
    jr z,.nx
    xor 15                  ; mirror x
.nx:
    ld l,a
    ld a,(rt_spr_var)
    bit 1,a
    ld a,b
    jr z,.ny
    xor 15                  ; mirror y
.ny:
    ld h,a
    ld a,(rt_spr_var)
    rrca
    jr c,.rot
    ld a,h                  ; sy * 16 + sx
    add a,a
    add a,a
    add a,a
    add a,a
    or l
    jr .idx
.rot:
    ld a,l                  ; rotated 90 degrees clockwise: (15 - sx) * 16 + sy
    xor 15
    add a,a
    add a,a
    add a,a
    add a,a
    or h
.idx:
    push de
    add a,e
    ld e,a
    adc a,d
    sub e
    ld d,a
    ld a,(de)
    pop de
    pop hl
    ld (hl),a
    inc hl
    inc c
    bit 4,c
    jr z,.col
    inc b
    bit 4,b
    jr z,.row
    ld a,(rt_spr_var)       ; scale: each pixel 1 << scale times
    rrca
    rrca
    rrca
    and 3
    ld b,a
    ld a,1
    ld hl,16
    inc b
.s1:
    dec b
    jr z,.s2
    add a,a
    add hl,hl
    jr .s1
.s2:
    ld (rt_spr_rep),a
    ld (rt_spr_size),hl
    call rt_buf_cmd      ; VDU 23,0,&A0,buf;2: clear the buffer
    ld a,2
    call rt_vdu
    call rt_buf_cmd      ; VDU 23,0,&A0,buf;0,len;data: write a block
    xor a
    call rt_vdu
    ld a,(rt_spr_var)       ; length: 256 << (2 * scale)
    rrca
    rrca
    and 6
    ld b,a
    inc b
    ld hl,256
.len:
    dec b
    jr z,.lend
    add hl,hl
    jr .len
.lend:
    call rt_vdu16
    ld hl,rt_spr_tmp
    ld d,16
.prow:
    ld a,(rt_spr_rep)
    ld e,a
.prep:
    push hl
    ld c,16
.pcol:
    ld a,(rt_spr_rep)
    ld b,a
.pp:
    ld a,(hl)
    call rt_vdu
    djnz .pp
    inc hl
    dec c
    jr nz,.pcol
    pop hl
    dec e
    jr nz,.prep
    ld bc,16
    add hl,bc
    dec d
    jr nz,.prow
    ld hl,(rt_spr_buf)
    call rt_bmp_select
    ld hl,(rt_spr_size)
    jp rt_bmp_create

; VDU 23,27,A
rt_spr_cmd:
    push af
    ld a,23
    call rt_vdu
    ld a,27
    call rt_vdu
    pop af
    call rt_vdu
    ret

; A = sprite: VDU 23,27,4,n
rt_spr_select:
    push af
    ld a,4
    call rt_spr_cmd
    pop af
    call rt_vdu
    ret

; HL = a bitmap, rt_spr_fid = the sprite (selected on the VDP): show that
; bitmap. Every sprite keeps the bitmaps it had as frames on the VDP (up to
; 16, rt_spr_fr / rt_spr_fn): one it had before is shown again with VDU
; 23,27,10,k. (Clearing the frames and adding the bitmap on every change
; made the VDP slower and slower: its list of the sprites using a bitmap
; only grows, and clearing a sprite's frames walks all of it.)
; A = 1 when the frames were cleared (that hides the sprite on the VDP).
rt_spr_frame:
    ld (rt_spr_fb),hl
    xor a
    ld (rt_spr_fc),a
    ld a,(rt_spr_fid)
    ld e,a
    ld d,0
    ld hl,rt_spr_fn
    add hl,de
    ld b,(hl)               ; B = its frames on the VDP (0: not known)
    ex de,hl
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    ld de,rt_spr_fr
    add hl,de               ; HL = its bitmaps
    ld de,(rt_spr_fb)
    ld c,0
    ld a,b
    or a
    jr z,.clr
.f:
    ld a,(hl)
    inc hl
    cp e
    jr nz,.n
    ld a,(hl)
    cp d
    jr z,.show              ; frame C
.n:
    inc hl
    inc c
    djnz .f
    ld a,c                  ; not there: HL = the next free place
    cp 16
    jr c,.add
    ld de,-32               ; full: start again
    add hl,de
.clr:
    ld a,5                  ; clear frames
    call rt_spr_cmd
    ld a,1
    ld (rt_spr_fc),a
    ld c,0
    ld de,(rt_spr_fb)
.add:
    ld (hl),e
    inc hl
    ld (hl),d
    ld a,c
    ld (rt_spr_fk),a
    ld a,(rt_spr_fid)
    ld e,a
    ld d,0
    ld hl,rt_spr_fn
    add hl,de
    ld a,c
    inc a
    ld (hl),a
    ld a,$26                ; add bitmap
    call rt_spr_cmd
    ld hl,(rt_spr_fb)
    call rt_vdu16
    ld a,(rt_spr_fk)
    ld c,a
.show:
    ld a,c
    ld (rt_spr_fk),a
    ld a,10                 ; frame k
    call rt_spr_cmd
    ld a,(rt_spr_fk)
    call rt_vdu
    ld a,(rt_spr_fc)
    ret

; define the sprites rt_spr_n .. A (hidden, blank), then activate them
rt_spr_define:
    ld c,a
    ld a,(rt_spr_n)
    or a
    jr nz,.def
    push bc
    ld hl,SPR_BLANK         ; the blank bitmap
    ld (rt_spr_buf),hl
    call rt_buf_cmd
    ld a,2
    call rt_vdu
    call rt_buf_cmd
    xor a
    call rt_vdu
    ld hl,256
    call rt_vdu16
    ld b,0
.z:
    xor a
    call rt_vdu
    djnz .z
    ld hl,SPR_BLANK
    call rt_bmp_select
    ld hl,16
    call rt_bmp_create
    ld a,(rt_spr_hw)
    or a
    call nz,rt_spr_flag
    pop bc
.def:
    ld a,(rt_spr_n)
    ld b,a
    ld (rt_spr_fid),a
    push bc
    call rt_spr_select
    ld a,(rt_spr_hw)        ; a hardware sprite (VDU 23,27,19)
    or a
    ld a,19
    call nz,rt_spr_cmd
    ld hl,SPR_BLANK
    call rt_spr_frame
    ld a,12                 ; hidden
    call rt_spr_cmd
    pop bc
    ld l,b                  ; rt_spr_cur[n] = blank
    ld h,0
    add hl,hl
    ld de,rt_spr_cur
    add hl,de
    ld (hl),low(SPR_BLANK)
    inc hl
    ld (hl),high(SPR_BLANK)
    ld a,b
    inc a
    ld (rt_spr_n),a
    cp c
    jr c,.def
    jr z,.def
    ld a,$FF                ; (another sprite is selected now)
    ld (rt_spr_selid),a
    ; fall into rt_spr_activate

; VDU 23,27,7,n: the first n sprites drawn (none when sprites are off)
rt_spr_activate:
    ld a,7
    call rt_spr_cmd
    ld a,(rt_spr_on)
    or a
    jr z,.a
    ld a,(rt_spr_n)
.a:
    call rt_vdu
    ld b,a
    ld a,(rt_spr_hw)        ; (hardware sprites cost nothing while drawing:
    or a                    ; they stay active, no gate)
    ld a,b
    jr z,.g
    xor a
.g:
    ld (rt_spr_gate),a
    ld a,1
    ld (rt_spr_dirty),a
    ret

; after a mode change or VDU 12 (which turns the sprites off): VDU
; 23,27,7,0, then the sprites again (the VDP takes them only when their
; number changes)
rt_spr_remode:
    call rt_spr_forget
    ld a,7
    call rt_spr_cmd
    xor a
    call rt_vdu
    jp rt_spr_activate

; VDU 23,0,&F8,2;1;: the VDP's test flag 2, hardware sprites
rt_spr_flag:
    ld a,23
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$F8
    call rt_vdu
    ld a,2
    call rt_vdu
    xor a
    call rt_vdu
    ld a,1
    call rt_vdu
    xor a
    call rt_vdu
    ret

; A = 0 / 1: software / hardware sprites. Hardware sprites (VDP 2.13.1+,
; test flag 2) are put on the picture by the VDP as it sends it out, line
; by line: nothing to save, put back or draw again. The sprites defined so
; far change too.
rt_spr_sethw:
    ld (rt_spr_hw),a
    or a
    call nz,rt_spr_flag
    ld a,(rt_spr_n)
    or a
    ret z
    ld b,a
    ld c,0
.l:
    push bc
    ld a,c
    call rt_spr_select
    ld a,(rt_spr_hw)
    or a
    ld a,20                 ; VDU 23,27,20: software
    jr z,.s
    dec a                   ; VDU 23,27,19: hardware
.s:
    call rt_spr_cmd
    pop bc
    inc c
    djnz .l
    ld a,$FF
    ld (rt_spr_selid),a
    ld a,1
    ld (rt_spr_dirty),a
    jp rt_spr_activate

; A = 0 / 1: sprites off / on
rt_spr_show:
    ld (rt_spr_on),a
    jp rt_spr_activate

; IX = a Sprite (x 0, y 2, id 4, pattern 5, palette 6, visible 7,
; mirror_x 8, mirror_y 9, rotate 10, scale 11): show it as it is now
rt_spr_update:
    ld a,(ix+4)
    and 127
    ld (rt_spr_id),a
    ld hl,rt_spr_n
    cp (hl)                 ; defined already?
    call nc,rt_spr_define
.def:
    ld a,(ix+11)            ; the variant
    and 3
    rlca
    rlca
    rlca
    ld c,a
    ld a,(ix+8)
    and 1
    add a,a
    add a,a
    or c
    ld c,a
    ld a,(ix+9)
    and 1
    add a,a
    or c
    ld c,a
    ld a,(ix+10)
    and 1
    or c
    ld c,a
    ld a,(ix+5)
    and 63
    ld b,a
    ld l,a                  ; a loaded pattern?
    ld h,0
    add hl,hl
    ld de,rt_spr_pat
    add hl,de
    ld a,(hl)
    inc hl
    or (hl)
    ld hl,SPR_BLANK
    call nz,rt_spr_ensure
    ex de,hl
    ld a,(rt_spr_id)
    ld l,a
    ld h,0
    add hl,hl
    ld bc,rt_spr_cur
    add hl,bc
    ld a,(hl)
    cp e
    jr nz,.chg
    inc hl
    ld a,(hl)
    cp d
    jr z,.same
    dec hl
.chg:
    ld (hl),e
    inc hl
    ld (hl),d
    ex de,hl
    call rt_spr_sel
    ld a,(rt_spr_id)
    ld (rt_spr_fid),a
    call rt_spr_frame
    ld e,a
    ld a,1
    ld (rt_spr_dirty),a
    ld a,e
    or a
    jr z,.same
    ld a,(rt_spr_id)        ; (clearing the frames hid it: its
    ld e,a                  ; visibility is sent again)
    ld d,0
    ld hl,rt_spr_st
    add hl,de
    res 1,(hl)
.same:
    ; only what changed goes to the VDP: rt_spr_st[id] bit 7 = the position
    ; in rt_spr_pos is the VDP's, bit 1 = its visibility is known, bit 0 =
    ; shown
    ld a,(rt_spr_id)
    ld e,a
    ld d,0
    ld hl,rt_spr_st
    add hl,de
    ld (rt_spr_stp),hl
    ld a,(ix+7)
    or a
    jp z,.hide
    ld l,(ix+0)             ; the position, as the VDP takes it
    ld h,(ix+1)
    call rt_spr_coord
    ld a,(rt_l2mode)
    cp 2
    jr nz,.x
    add hl,hl               ; L2_640: twice as wide
.x:
    ld (rt_spr_nx),hl
    ld l,(ix+2)
    ld h,(ix+3)
    call rt_spr_coord
    ld a,(rt_l2mode)
    or a
    jr nz,.y
    ld de,-8                ; L2_256: the display starts 24 pixels down, not 32
    add hl,de
.y:
    ld (rt_spr_ny),hl
    ld a,(rt_spr_id)        ; HL = rt_spr_pos + id * 4
    ld l,a
    ld h,0
    add hl,hl
    add hl,hl
    ld de,rt_spr_pos
    add hl,de
    push hl
    ld de,(rt_spr_stp)
    ld a,(de)
    bit 7,a
    jr z,.mv
    ld de,rt_spr_nx         ; the same 4 bytes?
    ld b,4
.cmp:
    ld a,(de)
    cp (hl)
    jr nz,.mv
    inc hl
    inc de
    djnz .cmp
    pop hl
    jr .shw
.mv:
    pop de
    ld hl,rt_spr_nx
    ld bc,4
    ldir
    call rt_spr_sel
    ld a,13                 ; move to x; y;
    call rt_spr_cmd
    ld hl,(rt_spr_nx)
    call rt_vdu16
    ld hl,(rt_spr_ny)
    call rt_vdu16
    ld hl,(rt_spr_stp)
    set 7,(hl)
    ld a,1
    ld (rt_spr_dirty),a
.shw:
    ld hl,(rt_spr_stp)
    ld a,(hl)
    and 3
    cp 3
    ret z                   ; shown already
    ld a,(hl)
    or 3
    ld (hl),a
    ld a,11                 ; show
    jr .send
.hide:
    ld hl,(rt_spr_stp)
    ld a,(hl)
    and 3
    cp 2
    ret z                   ; hidden already
    ld a,(hl)
    and $FC
    or 2
    ld (hl),a
    ld a,12                 ; hide
.send:
    call rt_spr_sel
    call rt_spr_cmd
    ld a,1
    ld (rt_spr_dirty),a
    ret

; select sprite rt_spr_id (VDU 23,27,4,n) unless it is selected already
; (registers preserved)
rt_spr_sel:
    push af
    push hl
    ld a,(rt_spr_id)
    ld hl,rt_spr_selid
    cp (hl)
    jr z,.k
    ld (hl),a
    call rt_spr_select
.k:
    pop hl
    pop af
    ret

; after a mode change or VDU 12: what the VDP has is not known any more
rt_spr_forget:
    ld a,$FF
    ld (rt_spr_selid),a
    ld hl,rt_spr_st
    ld de,rt_spr_fn
    ld b,128
.z:
    ld (hl),0
    inc hl
    xor a
    ld (de),a
    inc de
    djnz .z
    ret

; HL = a 9-bit sprite coordinate: 448..511 are -64..-1
rt_spr_coord:
    ld a,(rt_spr_raw)                ; 1: HL is exact (spg_send in the prelude)
    or a
    ret nz
    ld a,h
    and 1
    ld h,a
    cp 1
    ret nz
    ld a,l
    cp 192
    ret c
    ld h,$FF
    ret

; VDU 23,27,15: show the sprites' changes
rt_spr_refresh:
    xor a
    ld (rt_spr_dirty),a
    ld a,15
    jp rt_spr_cmd
"#;

/// Sound: the registers of three three-voice sound chips on VDP audio
/// channels 0..8 (channel = group * 3 + voice). `rt_ay_write` keeps the registers and sends each
/// channel's waveform (square / noise), frequency and volume when they
/// change. The sound module's `sound_tick` runs from `vsync`, once for
/// every frame since its last run (the VDP stream cannot be used from an
/// interrupt).
pub const SND: &str = r#"
; ---- sound (VDP audio) ----
; D = chip, A = register, E = value
rt_ay_write:
    ld c,a
    ld a,(rt_ay_on)
    or a
    call z,rt_ay_init
    ld a,d
    cp 3
    ret nc
    ld a,c
    and 15
    ld c,a
    ld a,d
    add a,a
    add a,a
    add a,a
    add a,a
    add a,c
    ld l,a
    ld h,0
    push de
    ld de,rt_ay_regs
    add hl,de
    pop de
    ld (hl),e
    ld a,c
    cp 6
    jr c,.period
    cp 8
    jr c,.all               ; noise period, mixer: every voice of the chip
    cp 11
    ret nc
    sub 8
    ld b,a
    jr rt_ay_voice
.period:
    srl a
    ld b,a
    jr rt_ay_voice
.all:
    ld b,0
    call rt_ay_voice
    ld b,1
    call rt_ay_voice
    ld b,2
    ; fall through

; D = chip, B = voice (0..2): send the channel's changes (BC, DE preserved)
rt_ay_voice:
    push de
    push bc
    ld a,d
    add a,a
    add a,d
    add a,b
    ld (rt_snd_ch),a        ; channel = chip * 3 + voice
    ld a,d
    add a,a
    add a,a
    add a,a
    add a,a
    ld l,a
    ld h,0
    ld de,rt_ay_regs
    add hl,de
    push hl                 ; the chip's registers
    ld de,7
    add hl,de
    ld a,(hl)               ; mixer >> voice: bit 0 tone off, bit 3 noise off
    inc b
    jr .m2
.m1:
    rrca
.m2:
    djnz .m1
    ld c,a
    pop hl
    pop de                  ; (the saved BC: D = voice)
    push de
    push hl
    ld a,8
    add a,d
    ld e,a
    ld d,0
    add hl,de
    ld a,(hl)
    and 15
    ld e,a                  ; E = volume
    ld a,c
    and 9
    cp 9
    jr nz,.on
    ld e,0                  ; neither tone nor noise
.on:
    ld a,e
    ld (rt_snd_v),a
    ld a,c
    and 1
    ld a,4                  ; noise
    jr nz,.w
    push hl
    push de
    ld a,(rt_snd_ch)
    ld e,a
    ld d,0
    ld hl,rt_snd_tw
    add hl,de
    ld a,(hl)               ; tone: the channel's waveform (sound_wave; 0 square)
    pop de
    pop hl
.w:
    ld (rt_snd_w),a
    pop hl
    pop de
    push de
    cp 4                    ; noise (a tone's waveform is 0..3: sound_wave)
    jr z,.np
    ld a,d                  ; tone period: registers 2v, 2v+1
    add a,a
    ld e,a
    ld d,0
    add hl,de
    ld e,(hl)
    inc hl
    ld a,(hl)
    and 15
    ld d,a
    jr .fr
.np:
    ld de,6                 ; noise period
    add hl,de
    ld a,(hl)
    and 31
    ld e,a
    ld d,0
.fr:
    ld a,d                  ; frequency = 109375 / period (~ 2 * (54687 / period))
    or e
    jr nz,.p1
    inc e
.p1:
    ld hl,54687
    call rt_divu16
    add hl,hl
    ld (rt_snd_f),hl
    ld a,(rt_snd_ch)        ; waveform changed?
    ld e,a
    ld d,0
    ld hl,rt_snd_lw
    add hl,de
    ld a,(rt_snd_w)
    cp (hl)
    jr z,.sw
    ld (hl),a
    ld a,4
    call rt_snd_cmd
    ld a,(rt_snd_w)
    call rt_vdu
.sw:
    ld a,(rt_snd_ch)        ; frequency changed?
    ld l,a
    ld h,0
    add hl,hl
    ld de,rt_snd_lf
    add hl,de
    ld de,(rt_snd_f)
    ld a,(hl)
    cp e
    jr nz,.cf
    inc hl
    ld a,(hl)
    cp d
    jr z,.sf
    dec hl
.cf:
    ld (hl),e
    inc hl
    ld (hl),d
    ld a,3
    call rt_snd_cmd
    ld hl,(rt_snd_f)
    call rt_vdu16
.sf:
    ld a,(rt_snd_ch)        ; volume changed?
    ld e,a
    ld d,0
    ld hl,rt_snd_lv
    add hl,de
    ld a,(rt_snd_v)
    cp (hl)
    jr z,.sv
    ld (hl),a
    ld a,2
    call rt_snd_cmd
    ld a,(rt_snd_v)
    ld e,a
    ld d,0
    ld hl,rt_ay_vol
    add hl,de
    ld a,(hl)
    call rt_vdu
.sv:
    pop bc
    pop de
    ret

; VDU 23,0,&85,(rt_snd_ch),A: an audio command (BC, DE, HL preserved)
rt_snd_cmd:
    push af
    ld a,23
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$85
    call rt_vdu
    ld a,(rt_snd_ch)
    call rt_vdu
    pop af
    call rt_vdu
    ret

; the first AY write: channels 0..8 on, nothing sent yet (BC, DE preserved)
rt_ay_init:
    push bc
    push de
    ld a,1
    ld (rt_ay_on),a
    ld b,0
.e:
    ld a,b
    ld (rt_snd_ch),a
    ld a,8                  ; enable the channel
    call rt_snd_cmd
    inc b
    ld a,b
    cp 9
    jr c,.e
    ld hl,rt_snd_lw
    ld b,9 + 9 + 18
.u:
    ld (hl),$FE             ; (never sent: the first value always goes)
    inc hl
    djnz .u
    pop de
    pop bc
    ret

; from rt_vsync: sound_tick once for every frame since the last time (at most 8)
rt_snd_run:
    call rt_frames_get
    ld de,(rt_snd_last)
    ld (rt_snd_last),hl
    or a
    sbc hl,de
    ld a,h
    or a
    jr nz,.cap
    ld a,l
    cp 9
    jr c,.n
.cap:
    ld a,8
.n:
    or a
    ret z
.l:
    push af
    call rt_snd_tick
    pop af
    dec a
    jr nz,.l
    ret

; AY volume 0..15 (about 3 dB a step) -> VDP volume 0..127
rt_ay_vol:  db 0,1,2,2,3,4,6,8,12,17,24,34,48,68,96,127
"#;

/// Tracker music (`.pt3`, rendered by pt3::encode_agon): a step every 1/50 s
/// written to the virtual AY (`rt_ay_write`), five steps in six frames, run
/// from rt_vsync with the sound driver.
pub const MUS: &str = r#"
; ---- music ----
; HL = descriptor (dl stream; dl loop step), A = 1: loop, D = AY chip 0..2
rt_mus_play:
    push af
    push de
    push hl
    call rt_mus_stop
    pop hl
    pop de
    pop af
    ld (rt_mus_loop),a
    ld a,d
    ld (rt_mus_chip),a
    ld (rt_mus_desc),hl
    ld de,rt_mus_ptr
    ld bc,3
    ldir
    xor a
    ld (rt_mus_wait),a
    ld (rt_mus_time),a
    inc a
    ld (rt_mus_on),a
    ret

; stop and silence the chip
rt_mus_stop:
    ld a,(rt_mus_on)
    or a
    ret z
    xor a
    ld (rt_mus_on),a
rt_mus_quiet:
    ld a,(rt_mus_chip)
    ld d,a
    ld e,$3F
    ld a,7
    call rt_ay_write
    ld e,8
.v:
    push de
    ld a,(rt_mus_chip)
    ld d,a
    ld a,e
    ld e,0
    call rt_ay_write
    pop de
    inc e
    ld a,e
    cp 11
    jr nz,.v
    ret

; one 60 Hz frame (from rt_snd_run): a step in five of six
rt_mus_frame:
    ld a,(rt_mus_on)
    or a
    ret z
    ld a,(rt_mus_time)
    add a,5
    cp 6
    jr c,.k
    sub 6
    ld (rt_mus_time),a
    jr rt_mus_step
.k:
    ld (rt_mus_time),a
    ret

; one step of the song
rt_mus_step:
    ld a,(rt_mus_wait)
    or a
    jr z,.r
    dec a
    ld (rt_mus_wait),a
    ret
.r:
    call .byte
    cp 128
    jr c,.reg
    cp 255
    jr z,.end
    sub 129                 ; 128 + n: this step and n - 1 more
    ld (rt_mus_wait),a
    ret
.reg:
    push af
    call .byte
    ld e,a
    ld a,(rt_mus_chip)
    ld d,a
    pop af
    call rt_ay_write
    jr .r
.end:
    ld a,(rt_mus_loop)
    or a
    jr z,.stop
    ld hl,(rt_mus_desc)
    inc hl
    inc hl
    inc hl
    ld de,rt_mus_ptr
    ld bc,3
    ldir
    jr .r
.stop:
    xor a
    ld (rt_mus_on),a
    jp rt_mus_quiet
.byte:
    ld.lil hl,(rt_mus_ptr)
    ld.lil a,(hl)
    inc.lil hl
    ld.lil (rt_mus_ptr),hl
    ret
"#;

pub const MUS_DATA: &str = r#"
rt_mus_on:   db 0
rt_mus_loop: db 0
rt_mus_chip: db 0
rt_mus_wait: db 0
rt_mus_time: db 0
rt_mus_desc: dw 0
rt_mus_ptr:  dl 0
"#;

/// Sound work areas.
pub const SND_DATA: &str = r#"
rt_ay_on:   db 0
rt_ay_regs: ds 48           ; 3 chips x 16 registers
rt_snd_ch:  db 0
rt_snd_w:   db 0
rt_snd_v:   db 0
rt_snd_f:   dw 0
rt_snd_last: dw 0
rt_snd_tw:  ds 9            ; each channel's tone waveform (sound_wave)
rt_snd_lw:  ds 9            ; what each channel was last sent
rt_snd_lv:  ds 9
rt_snd_lf:  ds 18
"#;

/// An LZ80N colour (RRRGGGBB) as a VDP RGBA2222 pixel (bits ABBGGRR);
/// TRANSPARENT ($E3) has alpha 0.
pub fn rgba2222(b: u8) -> u8 {
    if b == 0xE3 {
        0
    } else {
        0xC0 | (b & 3) << 4 | (b >> 3 & 3) << 2 | b >> 6
    }
}

/// Pictures: VDP bitmaps made from the program's RGBA2222 data on first
/// use. A descriptor: flags (db: 1 loaded, 2 compressed, 4 opaque), buffer
/// id, width, height (dw), the pixels' 24-bit address and length (dl).
/// Compressed pixels (the VDP's compression, `compress.rs`) go to buffer
/// IMG_TMP and the VDP unpacks them into the picture's buffer.
pub const IMG: &str = r#"
; ---- pictures (VDP bitmaps) ----
; HL = descriptor: upload the picture if needed, select its bitmap
IMG_TMP equ $4FFF           ; a compressed picture, until the VDP unpacks it
rt_img_sel:
    ld a,(hl)
    ld (rt_img_flags),a
    inc hl
    ld e,(hl)
    inc hl
    ld d,(hl)
    inc hl
    ld (rt_img_buf),de
    ld e,(hl)
    inc hl
    ld d,(hl)
    inc hl
    ld (rt_img_w),de
    ld e,(hl)
    inc hl
    ld d,(hl)
    inc hl
    ld (rt_img_h),de
    and 1
    jp nz,.sel
    ld de,rt_img_p          ; address and length (6 bytes)
    ld bc,6
    ldir
    call rt_vb_off          ; (an upload is not batched: its data follows)
    ld hl,(rt_img_buf)      ; VDU 23,0,&A0,buf;2: clear the buffer
    ld (rt_spr_buf),hl
    call rt_buf_cmd
    ld a,2
    call rt_vdu
    ld a,(rt_img_flags)     ; compressed: the data into IMG_TMP (cleared)
    and 2
    jr z,.raw
    ld hl,IMG_TMP
    ld (rt_spr_buf),hl
    call rt_buf_cmd
    ld a,2
    call rt_vdu
.raw:
    call rt_buf_cmd         ; VDU 23,0,&A0,buf;0,length;data
    xor a
    call rt_vdu
    ld hl,(rt_img_n)
    call rt_vdu16
    ld.lil hl,(rt_img_p)    ; the pixels, in one stream (RST $18)
    ld.lil bc,(rt_img_n)
    xor a                   ; (MOS takes all 24 bits of HL only with MB = 0)
    ld mb,a
    rst.lis $18
    ld a,$04
    ld mb,a
    call rt_vb_back
    ld a,(rt_img_flags)
    and 2
    jr z,.made
    ld hl,(rt_img_buf)      ; VDU 23,0,&A0,buf;&41,IMG_TMP;: unpack
    ld (rt_spr_buf),hl
    call rt_buf_cmd
    ld a,$41
    call rt_vdu
    ld hl,IMG_TMP
    call rt_vdu16
    ld hl,IMG_TMP           ; VDU 23,0,&A0,IMG_TMP;2: free it
    ld (rt_spr_buf),hl
    call rt_buf_cmd
    ld a,2
    call rt_vdu
.made:
    ld hl,(rt_img_buf)
    call rt_bmp_select
    call rt_img_opaque      ; A = the format
    push af
    ld hl,(rt_img_h)        ; VDU 23,27,&21,w;h;format
    push hl
    ld hl,(rt_img_w)
    ld a,23
    call rt_vdu
    ld a,27
    call rt_vdu
    ld a,$21
    call rt_vdu
    call rt_vdu16
    pop hl
    call rt_vdu16
    pop af
    call rt_vdu
    ld hl,(rt_img_desc)
    set 0,(hl)              ; loaded
    ret
.sel:
    ld hl,(rt_img_buf)
    jp rt_bmp_select

; the picture's format: 3 (the VDP's native format) when it has no
; transparent pixel, else 1 (RGBA2222). In the 64-colour modes an opaque
; RGBA2222 byte (alpha 3) is the native byte as it is (the sync bits of
; -HSync -VSync are the top two bits, set), and the VDP copies native
; pixels straight, without the alpha test and the call per pixel: about
; 2-3 times faster. (Native bitmaps cannot be sprite frames: pictures only.)
rt_img_opaque:
    ld a,(rt_img_spr)       ; a sprite's frame: never native
    or a
    ld a,1
    ret nz
    ld a,(rt_img_flags)     ; compressed: the compiler said (flag 4)
    bit 1,a
    jr z,.scan
    and 4
    ld a,1
    ret z
    ld a,3
    ret
.scan:
    ld.lil hl,(rt_img_p)
    ld bc,(rt_img_n)        ; (at most 256 x 255 pixels: 16 bits)
    ld.lil de,1
.l:
    ld.lil a,(hl)
    cp $C0
    ld a,1
    ret c                   ; a transparent pixel
    add.lil hl,de
    dec bc
    ld a,b
    or c
    jr nz,.l
    ld a,3
    ret

; HL = a picture's descriptor: upload it as a sprite's frame (sprite_picture;
; RGBA2222 even when it has no transparent pixel); HL kept
rt_spr_picup:
    push hl
    ld (rt_img_desc),hl
    ld a,1
    ld (rt_img_spr),a
    call rt_img_sel
    xor a
    ld (rt_img_spr),a
    pop hl
    ret

; HL = descriptor; (rt_img_x), (rt_img_y): draw the picture (PLOT &ED)
rt_draw_image:
    ld (rt_img_desc),hl
    call rt_img_sel
    ld hl,(rt_img_x)
    ld de,(rt_img_y)
    ld a,$ED
    jp rt_plot_xy

; HL = descriptor: the part (rt_img_px), (rt_img_py), (rt_img_pw) x
; (rt_img_ph) at (rt_img_x), (rt_img_y): the whole picture drawn through
; a graphics viewport around the part (clipped to the screen)
rt_draw_part:
    ld (rt_img_desc),hl
    call rt_img_sel
    ld hl,(rt_img_x)        ; left = max(x, 0)
    call rt_smax0
    ld (rt_vp_l),hl
    ld hl,(rt_img_y)        ; top = max(y, 0)
    call rt_smax0
    ld (rt_vp_t),hl
    ld hl,(rt_img_x)        ; right = min(x + w - 1, width - 1)
    ld de,(rt_img_pw)
    add hl,de
    dec hl
    ld de,(rt_l2wid)
    dec de
    call rt_smin
    ld (rt_vp_r),hl
    ld hl,(rt_img_y)        ; bottom = min(y + h - 1, height - 1)
    ld de,(rt_img_ph)
    add hl,de
    dec hl
    ld a,(rt_l2hmax)
    ld e,a
    ld d,0
    call rt_smin
    ld (rt_vp_b),hl
    ld de,(rt_vp_t)         ; nothing to draw?
    call rt_slt
    ret c
    ld hl,(rt_vp_r)
    ld de,(rt_vp_l)
    call rt_slt
    ret c
    call rt_vp_set
    ld hl,(rt_img_x)        ; the picture at (x - px, y - py)
    ld de,(rt_img_px)
    or a
    sbc hl,de
    push hl
    ld hl,(rt_img_y)
    ld de,(rt_img_py)
    or a
    sbc hl,de
    ex de,hl
    pop hl
    ld a,$ED
    call rt_plot_xy
    ld a,1                  ; (the viewport stays: the next drawing that
    ld (rt_vp_nar),a        ; needs the whole screen sets it, rt_plot_xy)
    ret

; signed: HL = max(HL, 0)
rt_smax0:
    bit 7,h
    ret z
    ld hl,0
    ret

; signed: carry if HL < DE
rt_slt:
    ld a,h
    xor $80
    ld h,a
    ld a,d
    xor $80
    ld d,a
    or a
    sbc hl,de
    ret

; signed: HL = min(HL, DE)
rt_smin:
    push hl
    push de
    call rt_slt
    pop de
    pop hl
    ret c
    ex de,hl
    ret
"#;

/// Picture work areas.
pub const IMG_DATA: &str = r#"
rt_img_desc: dw 0
rt_img_flags: db 0          ; the picture's descriptor flags
rt_img_spr: db 0            ; 1: uploading a sprite picture (RGBA2222 even when opaque)
rt_img_buf: dw 0
rt_img_w:   dw 0
rt_img_h:   dw 0
rt_img_p:   dl 0            ; (address and length: copied together)
rt_img_n:   dl 0
rt_img_x:   dw 0
rt_img_y:   dw 0
rt_img_px:  dw 0
rt_img_py:  dw 0
rt_img_pw:  dw 0
rt_img_ph:  dw 0
"#;

/// What the core (STARTUP, the runtime, DATA) takes from the program: a
/// table right after the core, in this fixed layout, made by the program.
/// The core is assembled once (`lib/rt_core.bin` for the self-hosted
/// compiler); only this table differs from program to program.
pub const LINK: &str = r#"
; ---- the runtime's links to the program ----
rt_link:
rt_lk_start:
    ld sp,__stack_top
    call rt_agon_init
    jp __main
rt_lk_irqr:
    jp rt_irq_restore
rt_lk_spr:
    jp rt_spr_hook
rt_lk_snd:
    jp rt_snd_hook
rt_lk_dbl:
    db RT_L2_DBL
rt_lk_tsh:
    dw rt_tsh_chars & $FFFF      ; (an address in the data segment)
"#;

/// The core: the same bytes at $040000 in every program.
pub fn core() -> String {
    format!("{STARTUP}{}{DATA}", runtime())
}

/// Variables of the runtime (in the data segment).
pub const DATA: &str = r#"
RT_TSH_SIZE equ 80 * 30     ; the kept text of a double-buffered screen
rt_s_true:  db "true",0
rt_s_false: db "false",0
rt_sdest:   dw 0
rt_rnd:     dw $ACE1
rt_row:     db 0
rt_col:     db 0
rt_mos_fn:  db 0
rt_mos_sp:  dl 0
rt_sysvars: dl 0
rt_mos_mode: db 0           ; the screen mode at the start (sysvar_scrMode)
rt_kbmap:   dl 0
rt_p24:     dw 0
            db $04          ; the data segment: upper byte of rt_hl24's result
rt_vb_on:   db 0            ; vdu_batch: the VDU output is batched
rt_vb_was:  db 0
rt_vb_open: db 0
rt_vb_was2: db 0            ; parts of the batch are on the VDP
rt_vb_p:    dw rt_vb_buf & $FFFF   ; the next free byte of rt_vb_buf
rt_vb_cb:   db 0            ; the VSYNC call is set up
rt_vb_hdr:  db 23,0,$A0,RT_VB_ID & $FF,RT_VB_ID >> 8,0,0,0     ; write n
rt_vb_cbdel: db 23,0,$A0,RT_VB_CB & $FF,RT_VB_CB >> 8,$51,0,0 ; no VSYNC call
rt_vb_cc:   db 23,0,$A0,RT_VB_ID & $FF,RT_VB_ID >> 8,1         ; call
            db 23,0,$A0,RT_VB_ID & $FF,RT_VB_ID >> 8,2         ; clear
rt_vb_cbset: db 23,0,$A0,RT_VB_CB & $FF,RT_VB_CB >> 8,2        ; 34 bytes
            db 23,0,$A0,RT_VB_CB & $FF,RT_VB_CB >> 8,0,12,0
            db 23,0,$A0,RT_VB_ID & $FF,RT_VB_ID >> 8,1
            db 23,0,$A0,RT_VB_ID & $FF,RT_VB_ID >> 8,2
            db 23,0,$A0,RT_VB_CB & $FF,RT_VB_CB >> 8,$50,0,0
rt_vb_buf:  ds RT_VB_SIZE
RT_VB_END_L equ (rt_vb_buf + RT_VB_SIZE) & $FF   ; (its end, for rt_vdu)
RT_VB_END_H equ ((rt_vb_buf + RT_VB_SIZE) >> 8) & $FF
rt_vs_wait: db 1            ; vsync() lets the VDP catch up first (vdp_sync)
rt_gfx:     db 0            ; 1: a graphics mode with the RGB222 palette
rt_l2mode:  db 0
rt_l2wid:   dw 0
rt_l2hmax:  db 0
rt_l2bg:    db 0            ; the colour of the last layer2_clear (RRGGBB)
rt_gcol_c:  db $FF          ; the last GCOL 0 colour (RRGGBB), $FF: not known
rt_spr_raw: db 0            ; 1: rt_spr_coord takes exact coordinates
rt_spr_dirty: db 0          ; sprites changed since the last VDU 23,27,15
rt_spr_buf: dw 0            ; the VDP buffer of rt_buf_cmd
rt_tsh_on:  db 0            ; 1: the text is kept for a double-buffered screen
rt_tsh_dirty: db 0          ; the kept text changed since the last flip
rt_flipped: db 0            ; a layer2_flip since the last vsync
rt_swapped: db 0            ; a VDU 23,0,$C3 since the last vsync
rt_spr_hw:  db 1            ; hardware sprites (sprites_hardware)
rt_spr_gate: db 0           ; sprites active (0: none): only for a swap
rt_tsh_ch:  db 0
rt_tsh_ink: db 0
rt_tsh_run: db 0
rt_tsh_lo:  db $FF          ; the rows with text: lo .. hi (none: lo > hi)
rt_tsh_hi:  db 0
rt_tsh_end: db 0
rt_tsh_bd:  db 2            ; flips that still draw the border rows (L2_256)
rt_vp_l:    dw 0
rt_vp_t:    dw 0
rt_vp_r:    dw 0
rt_vp_b:    dw 0
rt_vp_nar:  db 0            ; 1: the graphics viewport is a band's, not the
                            ; whole screen (rt_vp_chk)
rt_tink:    db 15
rt_tcx:     db 0
rt_tcy:     db 0
rt_tcols:   db 40
rt_trows:   db 30           ; text rows of the graphics mode
rt_tsh_scn: dw 29 * 80      ; (rt_trows - 1) * 80
"#;

/// The text of a double-buffered screen (programs that use `layer2_flip`).
pub const TSH_DATA: &str = r#"
rt_tsh_chars: ds RT_TSH_SIZE, ' '
rt_tsh_inks:  ds RT_TSH_SIZE
"#;

/// Without `layer2_flip` the text is never kept.
pub const TSH_NONE: &str = r#"
rt_tsh_chars equ 0
"#;

/// Sprite work areas (only in programs that use sprites).
pub const SPR_DATA: &str = r#"
rt_spr_n:   db 0            ; sprites defined (0 .. n-1)
rt_spr_on:  db 0
rt_spr_id:  db 0
rt_spr_var: db 0
rt_spr_rep: db 0
rt_spr_size: dw 0
rt_spr_pat: ds 128          ; a pointer for every pattern (0: not loaded)
rt_spr_img: ds 128          ; a picture pattern's image descriptor (0: a 16x16 one)
rt_spr_up:  ds 256          ; uploaded variants: 32 bits a pattern
rt_spr_cur: ds 256          ; every sprite's bitmap
rt_spr_fn:  ds 128          ; every sprite's frames on the VDP (0: not known)
rt_spr_fr:  ds 4096         ; ... and their bitmaps, 16 a sprite
rt_spr_fb:  dw 0            ; rt_spr_frame: the bitmap,
rt_spr_fid: db 0            ; the sprite,
rt_spr_fk:  db 0            ; the frame,
rt_spr_fc:  db 0            ; 1: the frames were cleared
rt_spr_selid: db $FF        ; the sprite selected on the VDP ($FF: not known)
rt_spr_stp: dw 0
rt_spr_nx:  dw 0            ; the position being sent (x, then y)
rt_spr_ny:  dw 0
rt_spr_st:  ds 128          ; what the VDP has of every sprite (rt_spr_update)
rt_spr_pos: ds 512          ; every sprite's position on the VDP (x, y)
rt_spr_tmp: ds 256
"#;

/// Samples (`asset x = "file.wav"`): a descriptor in the data segment
/// (loaded flag, VDP buffer, rate, 24-bit address and length of the bytes,
/// length in frames) for 8-bit unsigned PCM above the data segment. The
/// first play uploads it into the buffer (blocks of 32K, RST $18) and makes
/// it a sample; it plays on audio channel SMP_CH, out of the sound
/// module's way. `sample_playing` counts the frames (no VDP round trip).
pub const SMP: &str = r#"
; ---- samples: three voices on audio channels SMP_CH .. SMP_CH + 2 ----
SMP_CH equ 9

; A = voice 0..2 (more: 2): the channel of the next calls
rt_smp_voice:
    cp 3
    jr c,.ok
    ld a,2
.ok:
    ld (rt_smp_v),a
    add a,SMP_CH
    ld (rt_smp_ch),a
    ret

; HL = the state of the voice: loop flag (db), end (dw)
rt_smp_st:
    ld a,(rt_smp_v)
    ld l,a
    add a,a
    add a,l
    ld l,a
    ld h,0
    ld de,rt_smp_vs
    add hl,de
    ret

; A = command: VDU 23,0,&85,channel,A
rt_smp_cmd:
    push af
    ld a,23
    call rt_vdu
    xor a
    call rt_vdu
    ld a,$85
    call rt_vdu
    ld a,(rt_smp_ch)
    call rt_vdu
    pop af
    call rt_vdu
    ret

; the first sample: enable the three channels
rt_smp_enable:
    ld a,1
    ld (rt_smp_on),a
    ld a,(rt_smp_ch)
    push af
    ld a,SMP_CH
.e:
    ld (rt_smp_ch),a
    ld a,8
    call rt_smp_cmd
    ld a,(rt_smp_ch)
    inc a
    cp SMP_CH + 3
    jr nz,.e
    pop af
    ld (rt_smp_ch),a
    ret

; HL = descriptor, A = 1: loop, 0: once (on the voice of rt_smp_voice)
rt_smp_play:
    ld (rt_smp_lf),a
    ld (rt_smp_d),hl
    ld a,(rt_smp_on)
    or a
    call z,rt_smp_enable
    ld hl,(rt_smp_d)
    ld a,(hl)
    or a
    call z,rt_smp_up
    call rt_smp_silence
    ld a,4                  ; the sample on the channel: 4,8,buffer;
    call rt_smp_cmd
    ld a,8
    call rt_vdu
    ld hl,(rt_smp_d)
    inc hl
    ld e,(hl)
    inc hl
    ld d,(hl)
    ex de,hl
    call rt_vdu16
    xor a                   ; play: 0,volume,frequency;duration;
    call rt_smp_cmd
    ld a,127
    call rt_vdu
    ld hl,523
    call rt_vdu16
    ld hl,0                 ; 0: the whole sample once
    ld a,(rt_smp_lf)
    or a
    jr z,.d
    dec hl                  ; -1: until stopped (it repeats)
.d:
    call rt_vdu16
    ld hl,(rt_smp_d)        ; the end: frames() + its length in frames
    ld de,11
    add hl,de
    ld e,(hl)
    inc hl
    ld d,(hl)
    push de
    call rt_frames_get
    pop de
    add hl,de
    push hl
    call rt_smp_st
    pop de
    ld a,(rt_smp_lf)
    ld (hl),a
    inc hl
    ld (hl),e
    inc hl
    ld (hl),d
    ret

; stop the voice
rt_smp_stop:
    call rt_smp_st
    ld (hl),0
    push hl
    call rt_frames_get
    ex de,hl
    pop hl
    inc hl
    ld (hl),e
    inc hl
    ld (hl),d
    ld a,(rt_smp_on)
    or a
    ret z
rt_smp_silence:
    ld a,2                  ; volume 0: the channel stops
    call rt_smp_cmd
    xor a
    call rt_vdu
    ret

; stop all three
rt_smp_stopall:
    xor a
.l:
    push af
    call rt_smp_voice
    call rt_smp_stop
    pop af
    inc a
    cp 3
    jr nz,.l
    ret

; A = 1 while the voice plays
rt_smp_playing:
    call rt_smp_st
    ld a,(hl)
    or a
    jr z,.t
    ld a,1
    ret
.t:
    inc hl
    ld e,(hl)
    inc hl
    ld d,(hl)
    push de
    call rt_frames_get      ; end - now > 0 (signed: frames wrap)
    ex de,hl
    pop hl
    or a
    sbc hl,de
    ld a,0
    ret z
    bit 7,h
    ret nz
    inc a
    ret

; A = 1 while any voice plays
rt_smp_any:
    xor a
.l:
    push af
    call rt_smp_voice
    call rt_smp_playing
    or a
    jr nz,.yes
    pop af
    inc a
    cp 3
    jr nz,.l
    xor a
    ret
.yes:
    pop af
    ld a,1
    ret

; HL = descriptor of a sample not yet on the VDP: upload it (not batched:
; the data follows its commands)
rt_smp_up:
    call rt_vb_off
    call .up
    jp rt_vb_back
.up:
    ld (hl),1
    inc hl
    ld e,(hl)
    inc hl
    ld d,(hl)
    inc hl
    ld (rt_spr_buf),de
    ld e,(hl)               ; the rate
    inc hl
    ld d,(hl)
    inc hl
    ld (rt_smp_rate),de
    ld de,rt_smp_p          ; address and length (6 bytes)
    ld bc,6
    ldir
    call rt_buf_cmd         ; VDU 23,0,&A0,buf;2: clear the buffer
    ld a,2
    call rt_vdu
.blk:
    ld.lil hl,(rt_smp_n)
    ld.lil de,0
    or a
    sbc.lil hl,de
    jr z,.made
    ld.lil de,$8000         ; a block: at most 32K
    or a
    sbc.lil hl,de
    jr c,.last
    ld.lil (rt_smp_n),hl
    ld.lil bc,$8000
    jr .send
.last:
    ld.lil bc,(rt_smp_n)
    ld.lil hl,0
    ld.lil (rt_smp_n),hl
.send:
    push bc
    call rt_buf_cmd         ; VDU 23,0,&A0,buf;0,length;data
    xor a
    call rt_vdu
    pop bc
    push bc
    ld l,c
    ld h,b
    call rt_vdu16
    pop bc
    ld.lil hl,(rt_smp_p)
    push hl
    add.lil hl,bc
    ld.lil (rt_smp_p),hl
    pop hl
    xor a                   ; (MOS takes all 24 bits of HL only with MB = 0)
    ld mb,a
    rst.lis $18
    ld a,$04
    ld mb,a
    jr .blk
.made:
    ld a,5                  ; a sample from the buffer: 5,2,buf;9,rate;
    call rt_smp_cmd         ; (format 9: 8-bit unsigned, the rate follows)
    ld a,2
    call rt_vdu
    ld hl,(rt_spr_buf)
    call rt_vdu16
    ld a,9
    call rt_vdu
    ld hl,(rt_smp_rate)
    jp rt_vdu16
"#;

/// The sample player's variables.
pub const SMP_DATA: &str = r#"
rt_smp_d:    dw 0           ; the descriptor of the sample being started
rt_smp_lf:   db 0           ; its loop flag
rt_smp_v:    db 0           ; the voice (0..2) and its channel
rt_smp_ch:   db SMP_CH
rt_smp_on:   db 0           ; the channels are enabled
rt_smp_vs:   ds 9           ; each voice: loop flag, frames() when it ends
rt_smp_rate: dw 0
rt_smp_p:    dl 0           ; uploading: the next bytes, how many are left
rt_smp_n:    dl 0
"#;

/// Recursion too deep (Agon): a message, then back to MOS.
pub const RECURSION: &str = r#"
rt_stack_overflow:
    ld sp,__stack_top
    ld hl,.msg
.l:
    ld a,(hl)
    or a
    jp z,rt_exit
    push hl
    call rt_putc
    pop hl
    inc hl
    jr .l
.msg:
    db 10,"stack overflow (recursion too deep)",10,0
"#;

/// The runtime routines after the startup code.
pub fn runtime() -> String {
    let mut s = String::from(AGON);
    s.push_str(GFX);
    s.push_str("\n; ---- generic routines (runtime.rs) ----\n");
    s.push_str(&generic());
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn generic_parts_found() {
        let g = super::generic();
        for label in ["rt_random:", "rt_mul16:", "rt_divu16:", "rt_emit:", "rt_scopy:", "rt_fmul:", "rt_print_u16:"] {
            assert!(g.contains(label), "{label}");
        }
        // no hardware access of another machine
        for hw in ["nextreg", "rt_esx", "TEXT_MAP", "in a,($fe)", "rt_pp_addr"] {
            assert!(!g.contains(hw), "{hw}");
        }
    }
}
