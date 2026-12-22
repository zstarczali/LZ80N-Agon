//! The generic runtime routines (Z80 code, run in the Agon's data segment
//! with `.SIS` memory accesses: see `runtime_agon`): random numbers,
//! multiplication and division, strings, number formatting, fixed point
//! math, the trigonometry and note tables, and the 32-bit routines.

pub const RUNTIME: &str = r#"
; xorshift16 (7, 9, 8). HL = n -> HL = 0..n-1 (n = 0: 0..65535)
rt_random:
    push hl
    ld hl,(rt_rnd)
    ld a,h
    rra
    ld a,l
    rra
    xor h
    ld h,a
    ld a,l
    rra
    ld a,h
    rra
    xor l
    ld l,a
    xor h
    ld h,a
    ld (rt_rnd),hl
    pop de
    ld a,d
    or e
    ret z
    call rt_divu16
    ex de,hl                ; remainder
    ret

; HL = seed (0 is replaced, xorshift must not be 0)
rt_seed:
    ld a,h
    or l
    jr nz,.ok
    inc hl
.ok:
    ld (rt_rnd),hl
    ret

; HL = HL * DE (low 16 bits), with 8x8 multiplications (mul d,e = eZ80 mlt de)
rt_mul16:
    ld b,d
    ld c,e
    ld d,h
    mul d,e                 ; xh*yl
    ld a,e
    ld d,l
    ld e,b
    mul d,e                 ; xl*yh
    add a,e
    ld d,l
    ld e,c
    mul d,e                 ; xl*yl
    add a,d
    ld h,a
    ld l,e
    ret

; HL = (HL * DE) >> 16 (high word of the unsigned 32-bit product)
rt_mulhi16:
    push de                 ; y
    ld b,h
    ld c,l                  ; BC = x
    ld d,l
    mul d,e                 ; xl*yl
    ld a,d                  ; its high byte
    pop de
    push de
    ld d,b
    mul d,e                 ; xh*yl
    add a,e
    ld l,a
    ld a,d
    adc a,0
    ld h,a                  ; HL = xh*yl + (xl*yl >> 8)
    pop de
    push de
    ld e,c
    mul d,e                 ; xl*yh
    add hl,de
    ld a,0
    adc a,a                 ; bit 16
    ld l,h
    ld h,a                  ; HL = middle >> 8
    pop de
    ld e,b
    mul d,e                 ; xh*yh
    add hl,de
    ret

; HL / DE -> HL = quotient, DE = remainder (unsigned)
; division by zero returns HL = $FFFF, DE = dividend
rt_divu16:
    ld a,d
    or e
    jr z,.zero
    bit 7,d
    jr nz,.big
    ld c,l                  ; low byte of the dividend
    ld a,h
    ld hl,0                 ; remainder
    or a
    jr z,.hzero             ; dividend < 256: high quotient byte is 0
    ld b,8
.l1:
    rla                     ; next dividend bit; inverted quotient bit in
    adc hl,hl
    sbc hl,de
    jr nc,.n1
    add hl,de               ; restore (sets carry: quotient bit 0)
.n1:
    djnz .l1
    rla
    cpl
.hzero:
    push af                 ; high quotient byte
    ld a,c
    ld b,8
.l2:
    rla
    adc hl,hl
    sbc hl,de
    jr nc,.n2
    add hl,de
.n2:
    djnz .l2
    rla
    cpl
    ex de,hl                ; DE = remainder
    ld l,a
    pop af
    ld h,a
    ret
.big:                       ; divisor >= $8000: quotient 0 or 1
    or a
    sbc hl,de
    jr nc,.one
    add hl,de
    ex de,hl
    ld hl,0
    ret
.one:
    ex de,hl
    ld hl,1
    ret
.zero:
    ex de,hl
    ld hl,$FFFF
    ret

; signed HL / DE -> HL = quotient (truncated), DE = remainder (sign of dividend)
rt_divs16:
    ld a,h
    push af                 ; dividend sign
    xor d
    push af                 ; quotient sign
    bit 7,h
    call nz,rt_neghl
    bit 7,d
    jr z,.p
    ex de,hl
    call rt_neghl
    ex de,hl
.p:
    call rt_divu16
    pop af
    bit 7,a
    call nz,rt_neghl
    pop af
    bit 7,a
    ret z
    ex de,hl
    call rt_neghl
    ex de,hl
    ret

rt_neghl:
    xor a
    sub l
    ld l,a
    sbc a,a
    sub h
    ld h,a
    ret

; ---- strings: length byte + up to STR_CAP characters ----
STR_CAP equ 64

; the print routines output through rt_emit: normally the screen, while
; formatting (str(), "text" .. number) the end of the string at rt_sdest
rt_emit:
    jp rt_putc
; DE = destination string; preserves A, HL
rt_fmt_on:
    ld (rt_sdest),de
    push hl
    ld hl,rt_semit
    ld (rt_emit+1),hl
    pop hl
    ret
rt_fmt_off:
    ld hl,rt_putc
    ld (rt_emit+1),hl
    ret
rt_semit:
    push bc
    push de
    ld de,(rt_sdest)
    call rt_sapp_chr
    pop de
    pop bc
    ret

; A = character, DE = string (preserved): append if there is room
rt_sapp_chr:
    push hl
    ld c,a
    ld a,(de)
    cp STR_CAP
    jr nc,.full
    inc a
    ld (de),a
    ld l,a
    ld h,0
    add hl,de
    ld (hl),c
.full:
    pop hl
    ret

; HL = source, DE = destination: copy (at most STR_CAP characters)
rt_scopy:
    ld a,(hl)
    cp STR_CAP+1
    jr c,.ok
    ld a,STR_CAP
.ok:
    ld (de),a
    inc hl
    inc de
    or a
    ret z
    ld c,a
    ld b,0
    ldir
    ret

; HL = source, DE = destination: append (truncated at STR_CAP)
rt_scat:
    ld a,(de)
    ld c,a                  ; old length
    add a,(hl)
    jr c,.cap               ; a long literal can exceed 255
    cp STR_CAP+1
    jr c,.fits
.cap:
    ld a,STR_CAP
.fits:
    ld (de),a
    sub c                   ; characters to copy
    ret z
    push af
    ex de,hl
    inc hl
    ld b,0
    add hl,bc               ; end of the destination
    ex de,hl
    inc hl                  ; first source character
    pop af
    ld c,a
    ld b,0
    ldir
    ret

; HL = a, DE = b: Z if equal, C if a < b (dictionary order)
rt_scmp:
    ld b,(hl)
    ld a,(de)
    ld c,a
    inc hl
    inc de
.lp:
    ld a,b
    or a
    jr z,.aend
    ld a,c
    or a
    jr z,.bend
    ld a,(hl)
    ex de,hl
    cp (hl)
    ex de,hl
    ret nz
    inc hl
    inc de
    dec b
    dec c
    jr .lp
.aend:
    ld a,c
    or a
    ret z                   ; same length: equal
    scf                     ; a is a prefix of b
    ret
.bend:
    ld a,1
    or a                    ; b is a prefix of a: greater
    ret

; HL = source, DE = destination, B = first (0-based), C = count
rt_ssub:
    ld a,(hl)
    sub b
    jr nc,.av
    xor a
.av:
    cp c
    jr nc,.cnt
    ld c,a
.cnt:
    ld a,c
    ld (de),a
    or a
    ret z
    inc de
    inc hl
    ld a,b
    add hl,a
    ld b,0
    ldir
    ret

; HL = s, DE = t -> A = first index of t in s, or 255
rt_sfind:
    ld a,(de)
    ld c,a                  ; length of t
    ld a,(hl)
    sub c
    jr c,.no
    inc a
    ld b,a                  ; positions to try
    inc hl
    inc de
    push hl                 ; start of s
.lp:
    push hl
    push de
    push bc
    ld a,c
    or a
    jr z,.found
.cmp:
    ld a,(de)
    cp (hl)
    jr nz,.ne
    inc hl
    inc de
    dec c
    jr nz,.cmp
.found:
    pop bc
    pop de
    pop hl
    pop de
    or a
    sbc hl,de
    ld a,l
    ret
.ne:
    pop bc
    pop de
    pop hl
    inc hl
    djnz .lp
    pop hl
.no:
    ld a,255
    ret

; HL = s -> HL = value of a leading (optionally negative) decimal number
rt_sval:
    ld b,(hl)
    inc hl
    ld de,0
    ld c,0
    ld a,b
    or a
    jr z,.done
    ld a,(hl)
    cp '-'
    jr nz,.dig
    inc c
    inc hl
    dec b
    jr z,.done
.dig:
    ld a,(hl)
    sub '0'
    jr c,.done
    cp 10
    jr nc,.done
    push hl
    ld h,d
    ld l,e
    add hl,hl
    add hl,hl
    add hl,de
    add hl,hl               ; * 10
    add hl,a
    ex de,hl
    pop hl
    inc hl
    djnz .dig
.done:
    ex de,hl
    ld a,c
    or a
    ret z
    jp rt_neghl

; HL = s, A = index -> A = character code (0 outside the string)
rt_sasc:
    cp (hl)
    jr nc,.out
    inc hl
    add hl,a
    ld a,(hl)
    ret
.out:
    xor a
    ret

; HL = s: letters to upper / lower case, in place
rt_supper:
    ld bc,'a' << 8 | ('z' + 1)
    ld d,-32
    jr rt_scase
rt_slower:
    ld bc,'A' << 8 | ('Z' + 1)
    ld d,32
rt_scase:
    ld e,(hl)
    inc e
.l:
    dec e
    ret z
    inc hl
    ld a,(hl)
    cp b
    jr c,.l
    cp c
    jr nc,.l
    add a,d
    ld (hl),a
    jr .l

; ---- fixed point (8.8) and math ----
; HL = HL * DE (signed 8.8), magnitude truncated
rt_fmul:
    ld a,h
    xor d
    push af                 ; result sign in bit 7
    bit 7,h
    call nz,rt_neghl
    ex de,hl                ; DE = |a|
    bit 7,h
    call nz,rt_neghl
    ld b,h
    ld c,l                  ; BC = |b|
    push de
    ld d,e
    ld e,c
    mul d,e                 ; al*bl
    ld l,d
    ld h,0                  ; HL = al*bl >> 8
    pop de
    push de
    ld d,b
    mul d,e                 ; al*bh
    add hl,de
    pop de
    push de
    ld e,c
    mul d,e                 ; ah*bl
    add hl,de
    pop de
    ld e,b
    mul d,e                 ; ah*bh (only the low byte fits)
    ld a,h
    add a,e
    ld h,a
    pop af
    bit 7,a
    ret z
    jp rt_neghl

; HL = HL / DE (signed 8.8), magnitude truncated; /0 -> $7FFF
rt_fdiv:
    ld a,d
    or e
    jr nz,.ok
    ld hl,$7FFF
    ret
.ok:
    ld a,h
    xor d
    push af
    bit 7,h
    call nz,rt_neghl
    ex de,hl
    bit 7,h
    call nz,rt_neghl
    ex de,hl                ; HL = |a|, DE = |b|
    push de
    call rt_divu16          ; HL = integer part, DE = remainder
    ld b,l
    ex de,hl
    pop de
    ld c,0
    ld a,8                  ; 8 fraction bits: (remainder << 8) / |b|
.lp:
    add hl,hl
    jr c,.over
    sbc hl,de               ; carry is clear here
    jr nc,.one
    add hl,de
    sla c
    jr .next
.over:
    ccf
    sbc hl,de
.one:
    scf
    rl c
.next:
    dec a
    jr nz,.lp
    ld h,b
    ld l,c
    pop af
    bit 7,a
    ret z
    jp rt_neghl

; print HL (signed 8.8) with up to two decimals: 1.5, -0.25, 3.14
rt_print_fixed:
    bit 7,h
    jr z,.pos
    call rt_neghl
    push hl
    ld a,'-'
    call rt_emit
    pop hl
.pos:
    ld d,l
    ld e,100
    mul d,e
    ld a,e
    add a,128
    ld a,d
    adc a,0                 ; A = round(fraction * 100)
    cp 100
    jr c,.nc
    inc h
    xor a
.nc:
    push af
    ld l,h
    ld h,0
    call rt_print_u16
    pop af
    or a
    ret z
    push af
    ld a,'.'
    call rt_emit
    pop af
    ld c,0
.d10:
    sub 10
    jr c,.dd
    inc c
    jr .d10
.dd:
    add a,10                ; A = units, C = tens
    push af
    ld a,c
    add a,'0'
    call rt_emit
    pop af
    or a
    ret z
    add a,'0'
    jp rt_emit

; D = floor(sqrt(HL)), 16-bit value (bit pairs, after M. Bazelides)
rt_isqrt16:
    ld de,$0040             ; $40 appends binary 01 to D
    ld a,l
    ld l,h
    ld h,d
    or a
    ld b,8
.lp:
    sbc hl,de
    jr nc,.keep
    add hl,de
.keep:
    ccf
    rl d
    add a,a
    adc hl,hl
    add a,a
    adc hl,hl
    djnz .lp
    ret

; DE = floor(sqrt(A:H:L)) (24-bit value, bit-pair method)
rt_isqrt24:
    ld c,12                 ; bit pairs
    or a
    jr nz,.full
    ld a,h                  ; 16-bit value: skip the zero top byte
    ld h,l
    ld c,8
.full:
    push hl                 ; the lower byte(s), fetched later
    ld b,a                  ; current byte
    ld hl,0                 ; remainder
    ld de,0                 ; root
.lp:
    add hl,hl
    sla b
    jr nc,.a
    inc l
.a:
    add hl,hl
    sla b
    jr nc,.b
    inc l
.b:
    ex de,hl
    add hl,hl
    ex de,hl                ; root <<= 1
    push hl
    or a
    sbc hl,de
    jr c,.rest
    or a
    sbc hl,de
    jr c,.rest
    ld a,h
    or l
    jr z,.rest
    dec hl                  ; remainder -= 2*root + 1
    pop af                  ; (drops the saved remainder: an ADL stack
                            ; entry is 3 bytes; A is not needed)
    inc e                   ; root |= 1
    jr .next
.rest:
    pop hl
.next:
    dec c
    jr z,.done
    ld a,c
    and 3
    jr nz,.lp
    ex (sp),hl              ; next byte of the value
    ld b,h
    ld h,l
    ex (sp),hl
    jr .lp
.done:
    pop hl
    ret

; carry set if HL < DE (signed); HL, DE preserved
rt_cmp_s16:
    ld a,h
    xor d
    jp m,.diff
    push hl
    or a
    sbc hl,de
    pop hl
    ret
.diff:
    ld a,h
    rla
    ret

rt_min_s16:
    call rt_cmp_s16
    ret c
    ex de,hl
    ret

rt_max_s16:
    call rt_cmp_s16
    ret nc
    ex de,hl
    ret

rt_min_u16:
    push hl
    or a
    sbc hl,de
    pop hl
    ret c
    ex de,hl
    ret

rt_max_u16:
    push hl
    or a
    sbc hl,de
    pop hl
    ret nc
    ex de,hl
    ret

; HL = zero-terminated string
rt_print_str:               ; zero-terminated: count, then the common path
    push hl
    xor a
    ld b,a
.n:
    cp (hl)
    jr z,.e
    inc hl
    inc b
    jr .n
.e:
    pop hl
    ld a,b
    or a
    ret z
    jp rt_print_n

; A = bool
rt_print_bool:
    or a
    ld hl,rt_s_true
    jr nz,rt_print_str
    ld hl,rt_s_false
    jr rt_print_str

; HL = signed 16-bit
rt_print_s16:
    bit 7,h
    jr z,rt_print_u16
    push hl
    ld a,'-'
    call rt_emit
    pop hl
    call rt_neghl
; HL = unsigned 16-bit, printed in decimal
rt_print_u16:
    ld e,0                  ; 1 once a digit has been printed
    ld bc,-10000
    call .digit
    ld bc,-1000
    call .digit
    ld bc,-100
    call .digit
    ld bc,-10
    call .digit
    ld a,l
    add a,'0'
    jp rt_emit
; one decimal digit by repeated subtraction (BC = -power of ten)
.digit:
    ld a,'0'-1
.sub:
    inc a
    add hl,bc
    jr c,.sub
    sbc hl,bc               ; one subtraction too many (carry is clear)
    cp '0'
    jr nz,.emit
    bit 0,e
    ret z                   ; no leading zeros
.emit:
    ld e,1
    push de
    push hl
    call rt_emit
    pop hl
    pop de
    ret
"#;

/// atan2 (emitted together with the sin/atan tables when used).
pub const TRIG: &str = r#"
; HL = y, DE = x (signed) -> A = angle, 256 units per turn (0 = +x, 64 = +y)
rt_atan2:
    ld c,0                  ; bit 0: x < 0, bit 1: y < 0, bit 2: swapped
    bit 7,d
    jr z,.xp
    ex de,hl
    call rt_neghl
    ex de,hl
    set 0,c
.xp:
    bit 7,h
    jr z,.yp
    call rt_neghl
    set 1,c
.yp:
    push hl
    or a
    sbc hl,de
    pop hl
    jr c,.ns                ; |y| < |x|
    ex de,hl
    set 2,c
.ns:
    ld a,d                  ; HL = smaller, DE = larger
    or e
    ret z                   ; (0, 0) -> 0
.scale:
    ld a,d
    cp 4
    jr c,.go
    srl d
    rr e
    srl h
    rr l
    jr .scale
.go:
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl
    add hl,hl               ; smaller * 64
    push bc
    call rt_divu16          ; 0..64
    pop bc
    ld de,rt_atan_tab
    add hl,de
    ld a,(hl)               ; 0..32 (0..45 degrees)
    bit 2,c
    jr z,.s1
    neg
    add a,64
.s1:
    bit 0,c
    jr z,.s2
    neg
    add a,128
.s2:
    bit 1,c
    ret z
    neg
    ret

"#;

/// Note period lookup (emitted with the note table when used).
pub const NOTES: &str = r#"
; A = note (0..107) -> HL = AY tone period
rt_note_period:
    cp 108
    jr c,.ok
    ld a,107
.ok:
    ld l,a
    ld h,0
    add hl,hl
    ld de,rt_note_tab
    add hl,de
    ld a,(hl)
    inc hl
    ld h,(hl)
    ld l,a
    ret

"#;

/// The 32-bit runtime. The multiplications and the division keep their
/// work area in a stack frame (`ix`), so an interrupt handler may use them
/// too.
pub fn long() -> String {
    let mut s = String::from(LONG_BASE);
    for (name, op) in [("and", "and"), ("or", "or"), ("xor", "xor")] {
        s.push_str(&format!(
            "rt_{name}32:\n    exx\n    push de\n    push hl\n    exx\n    pop bc\n    ld a,l\n    {op} c\n    ld l,a\n    ld a,h\n    {op} b\n    ld h,a\n    pop bc\n    ld a,e\n    {op} c\n    ld e,a\n    ld a,d\n    {op} b\n    ld d,a\n    ret\n"
        ));
    }
    s.push_str(MUL32_FAST);
    s.push_str(&mul_routine("rt_mul32_slow", 0, 3));
    s.push_str(&mul_routine("rt_umulhi32", 2, 5));
    s
}

/// Unsigned X * Y with 8x8 multiplications (`mul d,e`, the assembler's
/// eZ80 `mlt de`): product bytes `first..=last`
/// (0..3 = low 32 bits, 2..5 = bits 16..47) into DE:HL.
/// X * Y (low 32 bits); both below 65536: four 8x8 multiplications in
/// registers, else the general routine.
const MUL32_FAST: &str = r#"
rt_mul32:
    ld a,d
    or e
    jp nz,rt_mul32_slow
    exx
    ld a,d
    or e
    exx
    jp nz,rt_mul32_slow
    exx
    push hl
    exx
    pop bc                  ; BC = Y, HL = X
    ld d,l
    ld e,c
    mlt de                  ; x0 * y0
    push de
    ld d,h
    ld e,b
    mlt de                  ; x1 * y1
    push de
    ld d,h
    ld e,c
    mlt de                  ; x1 * y0
    ld h,b
    mlt hl                  ; x0 * y1
    add hl,de               ; the cross sum (carry: its bit 16)
    pop de                  ; x1 * y1: the high word
    jr nc,.nc
    inc d
.nc:
    ld a,h
    add a,e
    ld e,a
    jr nc,.nc2
    inc d
.nc2:
    ld b,l
    pop hl                  ; x0 * y0: the low word
    ld a,h
    add a,b
    ld h,a
    ret nc
    inc e
    ret nz
    inc d
    ret
"#;

fn mul_routine(name: &str, first: usize, last: usize) -> String {
    let mut s = format!(
        "; X = bytes {first}..{last} of the unsigned product X * Y\n{name}:\n    push ix\n    ld.lil ix,-12\n    add.lil ix,sp\n    ld sp,ix                ; x at ix+0..3, y at ix+4..7, result at ix+8..11\n    ld (ix+0),l\n    ld (ix+1),h\n    ld (ix+2),e\n    ld (ix+3),d\n    exx\n    ld (ix+4),l\n    ld (ix+5),h\n    ld (ix+6),e\n    ld (ix+7),d\n    exx\n    xor a\n    ld (ix+8),a\n    ld (ix+9),a\n    ld (ix+10),a\n    ld (ix+11),a\n    ld hl,0\n    ld c,0\n"
    );
    for k in 0..=last {
        let pairs: Vec<(usize, usize)> = (0..4).filter(|i| k >= *i && k - i < 4).map(|i| (i, k - i)).collect();
        if k == last {
            s.push_str("    ld a,l\n");
            for (i, j) in &pairs {
                s.push_str(&format!("    ld d,(ix+{i})\n    ld e,(ix+{})\n    mul d,e\n    add a,e\n", 4 + j));
            }
            s.push_str(&format!("    ld (ix+{}),a\n", 8 + k - first));
        } else {
            for (i, j) in &pairs {
                s.push_str(&format!(
                    "    ld d,(ix+{i})\n    ld e,(ix+{})\n    mul d,e\n    add hl,de\n    jr nc,$+3\n    inc c\n",
                    4 + j
                ));
            }
            if k >= first {
                s.push_str(&format!("    ld (ix+{}),l\n", 8 + k - first));
            }
            s.push_str("    ld l,h\n    ld h,c\n    ld c,0\n");
        }
    }
    s.push_str("    ld l,(ix+8)\n    ld h,(ix+9)\n    ld e,(ix+10)\n    ld d,(ix+11)\n");
    s.push_str("    pop bc\n    pop bc\n    pop bc\n    pop bc\n    pop ix\n    ret\n");
    s
}

const LONG_BASE: &str = r#"
; ---- 32-bit arithmetic: X = DE:HL, Y = DE':HL' ----
rt_add32:
    exx
    push de
    push hl
    exx
    pop bc
    add hl,bc
    ex de,hl
    pop bc
    adc hl,bc
    ex de,hl
    ret

rt_sub32:
    exx
    push de
    push hl
    exx
    pop bc
    or a
    sbc hl,bc
    ex de,hl
    pop bc
    sbc hl,bc
    ex de,hl
    ret

rt_neg32:
    xor a
    sub l
    ld l,a
    ld a,0
    sbc a,h
    ld h,a
    ld a,0
    sbc a,e
    ld e,a
    ld a,0
    sbc a,d
    ld d,a
    ret

rt_cpl32:
    ld a,l
    cpl
    ld l,a
    ld a,h
    cpl
    ld h,a
    ld a,e
    cpl
    ld e,a
    ld a,d
    cpl
    ld d,a
    ret

; signed compare X with Y: Z = equal, C = X < Y
rt_cmp32:
    ld a,d
    xor $80
    ld d,a
    exx
    ld a,d
    xor $80
    ld d,a
    push de
    push hl
    exx
    pop bc
    or a
    sbc hl,bc
    ex de,hl
    pop bc
    sbc hl,bc
    ret nz
    push af
    ld a,d
    or e
    jr nz,.ne
    pop af
    ret
.ne:
    pop af
    ld a,1
    jr c,.lt
    or a
    ret
.lt:
    or a
    scf
    ret

rt_min32:
    exx
    push de
    push hl
    exx
    push de
    push hl
    call rt_cmp32
    pop hl
    pop de
    jr c,.left
    pop hl
    pop de
    ret
.left:
    pop bc
    pop bc
    ret

rt_max32:
    exx
    push de
    push hl
    exx
    push de
    push hl
    call rt_cmp32
    pop hl
    pop de
    jr nc,.left
    pop hl
    pop de
    ret
.left:
    pop bc
    pop bc
    ret

; X <<= B
rt_shl32:
    ld a,b
    or a
    ret z
.l:
    add hl,hl
    rl e
    rl d
    djnz .l
    ret

; X >>= B (arithmetic)
rt_sar32:
    ld a,b
    or a
    ret z
.l:
    sra d
    rr e
    rr h
    rr l
    djnz .l
    ret

; unsigned X / Y: X = quotient, Y = remainder (X, Y < 2^31 + 1)
rt_divu32:
    ld bc,0
; the same with BC = the high part of the dividend (initial remainder)
rt_div_core:
    ; a divisor below 65536 (and a smaller initial remainder): the
    ; remainder stays below it, so it fits in HL' (bit 16 in the carry)
    exx
    ld a,d
    or e
    jp nz,.slow_alt         ; divisor >= 65536
    ld a,h
    or l
    jp z,.slow_alt          ; divisor 0
    ex de,hl                ; DE' = divisor, HL' = 0
    exx
    push bc
    exx
    pop hl                  ; HL' = initial remainder
    push hl
    or a
    sbc hl,de
    pop hl
    jp nc,.restore          ; remainder >= divisor: the general way
    ld a,h
    or l                    ; remainder 0: the dividend's leading zero
    exx                     ; bytes give quotient bits 0, skipped
    ld b,32
    jr nz,.fl
    ld a,d
    or a
    jr nz,.fl
    ld d,e
    ld e,h
    ld h,l
    ld l,0
    ld b,24
    ld a,d
    or a
    jr nz,.fl
    ld d,e
    ld e,h
    ld h,0
    ld b,16
    ld a,d
    or a
    jr nz,.fl
    ld d,e
    ld e,0
    ld b,8
.fl:
    exx
    ld a,h
    or l
    or d                    ; remainder 0 and the divisor below 256
    ld a,e
    exx
    jr nz,.fg
    ld c,a
    xor a
.b8:
    add hl,hl
    rl e
    rl d
    rla
    jr c,.b8s
    cp c
    jr c,.b8n
.b8s:
    sub c
    inc l
.b8n:
    djnz .b8
    exx
    ld l,a
    ld h,0
    ld de,0
    exx
    ret
.fg:
    add hl,hl
    rl e
    rl d                    ; next dividend bit
    exx
    adc hl,hl               ; remainder * 2 + bit (carry: bit 16)
    jr c,.fsub
    sbc hl,de               ; (carry clear)
    jr nc,.ffit
    add hl,de
    exx
    djnz .fg
    jr .fdone
.fsub:
    or a
    sbc hl,de
.ffit:
    exx
    inc l                   ; quotient bit
    djnz .fg
.fdone:
    exx
    ld de,0                 ; remainder high
    exx
    ret
.restore:
    ex de,hl
    ld de,0                 ; DE':HL' = the divisor again
.slow_alt:
    exx
    push ix
    ld.lil ix,-6
    add.lil ix,sp
    ld sp,ix                ; 6 bytes on the stack (two entries)
    exx
    ld (ix+0),l             ; divisor at ix+0..3
    ld (ix+1),h
    ld (ix+2),e
    ld (ix+3),d
    exx
    push bc
    exx
    pop hl
    ld de,0                 ; remainder
    exx
    ld b,32
.loop:
    add hl,hl
    rl e
    rl d                    ; next dividend bit
    exx
    adc hl,hl
    ex de,hl
    adc hl,hl
    ex de,hl                ; remainder = remainder * 2 + bit
    ld c,(ix+0)
    ld b,(ix+1)
    or a
    sbc hl,bc
    ex de,hl
    ld c,(ix+2)
    ld b,(ix+3)
    sbc hl,bc
    ex de,hl
    jr nc,.fits
    ld c,(ix+0)
    ld b,(ix+1)
    add hl,bc
    ex de,hl
    ld c,(ix+2)
    ld b,(ix+3)
    adc hl,bc
    ex de,hl
    exx
    djnz .loop
    jr .done
.fits:
    exx
    inc l                   ; quotient bit
    djnz .loop
.done:
    pop bc
    pop bc
    pop ix
    ret

; signed X / Y: X = quotient (truncated), Y = remainder (sign of X)
rt_divs32:
    ld a,d
    push af                 ; dividend sign
    exx
    xor d
    exx
    push af                 ; quotient sign
    bit 7,d
    call nz,rt_neg32
    exx
    bit 7,d
    call nz,rt_neg32
    exx
    call rt_divu32
    pop af
    bit 7,a
    call nz,rt_neg32
    pop af
    bit 7,a
    ret z
    exx
    call rt_neg32
    exx
    ret

rt_mods32:
    call rt_divs32
    exx
    ret

; 16.16: X = X * Y
rt_fmul32:
    ld a,d
    exx
    xor d
    exx
    push af
    bit 7,d
    call nz,rt_neg32
    exx
    bit 7,d
    call nz,rt_neg32
    exx
    call rt_umulhi32
    pop af
    bit 7,a
    ret z
    jp rt_neg32

; 16.16: X = X / Y
rt_fdiv32:
    ld a,d
    exx
    xor d
    exx
    push af
    bit 7,d
    call nz,rt_neg32
    exx
    bit 7,d
    call nz,rt_neg32
    exx
    ld b,d
    ld c,e                  ; the dividend is X << 16: X >> 16 starts the remainder
    ex de,hl
    ld hl,0
    call rt_div_core
    pop af
    bit 7,a
    ret z
    jp rt_neg32

; print X (signed 32-bit) in decimal
rt_print_s32:
    bit 7,d
    jr z,rt_print_u32
    call rt_neg32
    push de
    push hl
    ld a,'-'
    call rt_emit
    pop hl
    pop de
rt_print_u32:
    ld a,d
    or e
    jp z,rt_print_u16
    ld a,$FF
    push af                 ; sentinel
.div:
    exx
    ld hl,10
    ld de,0
    exx
    call rt_divu32
    exx
    ld a,l
    exx
    add a,'0'
    push af
    ld a,d
    or e
    or h
    or l
    jr nz,.div
.out:
    pop af
    cp $FF
    ret z
    call rt_emit
    jr .out

; print X (signed 16.16) with up to four decimals: 3.1416, -0.5
rt_print_fixed16:
    bit 7,d
    jr z,.pos
    call rt_neg32
    push de
    push hl
    ld a,'-'
    call rt_emit
    pop hl
    pop de
.pos:
    push hl                 ; fraction
    ex de,hl
    call rt_print_u16       ; integer part
    pop hl
    ld de,10000
    call rt_mulhi16         ; HL = fraction in 1/10000
    ld a,h
    or l
    ret z
    ld b,4
.trim:
    push hl
    push bc
    ld de,10
    call rt_divu16
    pop bc
    ld a,e
    or a
    jr nz,.keep
    pop af                  ; trailing zero: drop it
    dec b
    jr .trim
.keep:
    pop hl
    push hl
    push bc
    ld a,'.'
    call rt_emit
    pop bc
    pop hl
    ld c,b
.d1:
    push bc
    ld de,10
    call rt_divu16
    pop bc
    ld a,e
    add a,'0'
    push af
    djnz .d1
.d2:
    pop af
    push bc
    call rt_emit
    pop bc
    dec c
    jr nz,.d2
    ret
"#;

