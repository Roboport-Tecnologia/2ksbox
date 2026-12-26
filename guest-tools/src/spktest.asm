; spktest.asm: the PC speaker, each way a program of the era drove it
; (doc 20 §5.4).
;
;   SPKTEST.COM        DOS real mode, a Win98 DOS box or XP's: all the
;                      parts, one after another, about 9 seconds
;   SPKTEST.COM 1..4   one part, as a 440 Hz note held for 2 seconds: what
;                      the harness records (tools/midi-guest-test.py)
;
; The speaker is two bits: the output of the timer's channel 2 and the
; data bit of port 0x61, and the cone goes where both are high. What a
; program made of that:
;
;   1  a tone: channel 2 in mode 3, a square wave the program sets up and
;      leaves alone. Every beep, and most "PC Speaker" effects.
;   2  a sample: channel 2 in mode 0, a one-shot whose length is written
;      about 16000 times a second, so the cone follows the pulse width.
;      Timed here by polling the timer, with nothing else to disturb it.
;   3  the same at 8000 a second from the timer's own interrupt, which is
;      how the games did it (they had a picture to draw meanwhile). It
;      sounds as good as the machine's interrupts are punctual.
;   4  the data bit turned over by hand, with channel 2's gate closed.
;
; 2 and 3 are a sine, so they should sound soft, like a tuning fork, where
; 1 and 4 buzz. Windows does not give a DOS box an interrupt 8000 times a
; second (98 stops the program and says it needs MS-DOS mode), so part 3 is
; for DOS itself and is skipped under Windows. Part 4 clicks in a DOS box,
; which Windows stops for milliseconds at a time.
;
; Text goes to COM1 (the harness) and to the DOS console, like PADTEST's.
;
; nasm -f bin -o SPKTEST.COM spktest.asm
;
; SPDX-License-Identifier: GPL-2.0-or-later

        cpu     386
        bits    16
        org     0x100

POLLED  equ     75                      ; clocks a sample: 15909 Hz
IRQED   equ     149                     ; 8008 Hz
STEP_P  equ     1813                    ; 440 Hz as a 16-bit phase step
STEP_I  equ     3601
A4      equ     2712                    ; 1193182 / 440
HALF    equ     1356

start:
        in      al, 0x61
        mov     [saved61], al
        mov     si, str_banner
        call    puts

        ; the argument: the first digit on the command line, or none
        mov     si, 0x81
.arg:   lodsb
        cmp     al, 13
        je      .all
        cmp     al, '1'
        jb      .arg
        cmp     al, '4'
        ja      .arg
        sub     al, '1'
        mov     [single], al
        movzx   bx, al
        shl     bx, 1
        call    clock_start
        call    [parts + bx]
        jmp     .out
.all:
        call    clock_start
        xor     bx, bx
.next:  push    bx
        call    [parts + bx]
        mov     cx, 16                  ; 0.4 s between the parts
        call    pause
        pop     bx
        add     bx, 2
        cmp     bx, 8
        jb      .next
.out:
        call    speaker_off
        call    clock_end
        mov     si, str_done
        call    puts
        mov     ax, 0x4c00
        int     0x21

; ------------------------------------------------------------- the parts

tone:
        mov     si, str_tone
        call    puts
        mov     al, 0xb6                ; channel 2, both bytes, mode 3
        out     0x43, al
        cmp     byte [single], 0xff
        je      .scale
        mov     bx, A4
        call    note
        mov     cx, 80
        call    pause
        jmp     speaker_off
.scale:
        mov     si, scale
.note:  lodsw
        test    ax, ax
        jz      speaker_off
        mov     bx, ax
        call    note
        mov     cx, 10                  ; a quarter of a second each
        call    pause
        jmp     .note

; bx = the count: the tone from here on
note:
        mov     al, bl
        out     0x42, al
        mov     al, bh
        out     0x42, al
        in      al, 0x61
        or      al, 3
        out     0x61, al
        ret

sample_polled:
        mov     si, str_polled
        call    puts
        mov     bl, POLLED - 4
        call    one_shot
        mov     cx, 31818               ; two seconds
        call    clock_mark
.next:  mov     ax, POLLED
        call    clock_wait
        call    next_pulse
        out     0x42, al
        add     word [phase], STEP_P
        loop    .next
        jmp     speaker_off

sample_irq:
        call    in_windows
        jnc     .dos
        mov     si, str_skip
        jmp     puts
.dos:   mov     si, str_irq
        call    puts
        mov     bl, IRQED - 8
        call    one_shot
        mov     word [left], 16016
        mov     word [clocks], 0
        push    es
        mov     ax, 0x3508
        int     0x21
        mov     [old8], bx
        mov     [old8 + 2], es
        pop     es
        mov     dx, isr
        mov     ax, 0x2508
        int     0x21
        cli
        mov     al, 0x34
        out     0x43, al
        mov     al, IRQED
        out     0x40, al
        xor     al, al
        out     0x40, al
        sti
        ; Busy, as a game drawing its picture is, and not HLT: a throttled
        ; machine (-icount) that sleeps and wakes 8000 times a second falls
        ; behind real time, and every sound with it.
.wait:  cmp     word [left], 0
        jne     .wait
        call    speaker_off
        call    clock_start             ; the BIOS's 18.2 Hz again
        push    ds
        lds     dx, [old8]
        mov     ax, 0x2508
        int     0x21
        pop     ds
        ret

; One sample, and the BIOS's own tick each time 65536 clocks have gone by.
isr:
        push    ax
        push    bx
        push    ds
        push    cs
        pop     ds
        cmp     word [left], 0
        je      .tick
        call    next_pulse
        out     0x42, al
        add     word [phase], STEP_I
        dec     word [left]
.tick:
        add     word [clocks], IRQED
        jc      .chain
        mov     al, 0x20
        out     0x20, al
        pop     ds
        pop     bx
        pop     ax
        iret
.chain:
        pop     ds
        pop     bx
        pop     ax
        jmp     far [cs:old8]

data_bit:
        mov     si, str_data
        call    puts
        ; The cone moves only while channel 2 is high. With the gate closed a
        ; square wave rests there; the one-shot the samples leave behind may
        ; have been stopped in the middle of a pulse, and rests low.
        mov     al, 0xb6
        out     0x43, al
        in      al, 0x61
        and     al, 0xfc
        mov     bl, al
        mov     cx, 1760                ; half cycles: two seconds
        call    clock_mark
.next:  mov     ax, HALF
        call    clock_wait
        xor     bl, 2
        mov     al, bl
        out     0x61, al
        loop    .next
        jmp     speaker_off

; --------------------------------------------------------------- helpers

; Channel 2 as a one-shot on its low byte alone, the speaker on it, and
; the sine scaled to pulses of 1 to bl clocks.
one_shot:
        pusha
        mov     si, sine
        mov     di, pulses
        mov     cx, 256
.scale: lodsb
        mul     bl
        mov     al, ah
        inc     al
        mov     [di], al
        inc     di
        loop    .scale
        mov     word [phase], 0
        mov     al, 0x90
        out     0x43, al
        mov     al, 1
        out     0x42, al
        in      al, 0x61
        or      al, 3
        out     0x61, al
        popa
        ret

next_pulse:                             ; al = the pulse at `phase`
        push    bx
        movzx   bx, byte [phase + 1]
        mov     al, [pulses + bx]
        pop     bx
        ret

; Carry set in a DOS box: Windows 3.x/9x answer 2F/1600 with a version,
; and NT's DOS says its true version is 5.50.
in_windows:
        mov     ax, 0x1600
        int     0x2f
        test    al, 0x7f                ; 0 and 80h: no Windows
        jnz     .yes
        mov     ax, 0x3306
        xor     bx, bx
        int     0x21
        cmp     bx, 0x3205
        je      .yes
        clc
        ret
.yes:   stc
        ret

speaker_off:
        in      al, 0x61
        and     al, 0xfc
        out     0x61, al
        ret

; The clock is channel 0 at the BIOS's own rate, but in mode 2, where it
; counts every clock down once rather than every other one twice.
clock_start:
        cli
        mov     al, 0x34
        out     0x43, al
        xor     al, al
        out     0x40, al
        out     0x40, al
        sti
        ret

clock_end:
        cli
        mov     al, 0x36
        out     0x43, al
        xor     al, al
        out     0x40, al
        out     0x40, al
        mov     al, 0xb6                ; and channel 2 as the BIOS leaves it
        out     0x43, al
        sti
        mov     al, [saved61]
        out     0x61, al
        ret

clock_read:                             ; ax = channel 0's count
        pushf
        cli
        xor     al, al
        out     0x43, al
        in      al, 0x40
        mov     ah, al
        in      al, 0x40
        xchg    al, ah
        popf
        ret

clock_mark:
        push    ax
        call    clock_read
        mov     [mark], ax
        pop     ax
        ret

; Until ax clocks after the last mark, which moves there: the time spent
; between two calls is not added to the wait.
clock_wait:
        push    bx
        push    dx
        mov     dx, ax
.spin:  call    clock_read
        mov     bx, [mark]
        sub     bx, ax
        cmp     bx, dx
        jb      .spin
        sub     [mark], dx
        pop     dx
        pop     bx
        ret

pause:                                  ; cx = 1/40 s units
        call    clock_mark
.next:  mov     ax, 29830
        call    clock_wait
        loop    .next
        ret

putc:                                   ; al -> COM1 and the DOS console
        pushad
        mov     bl, al
        mov     dx, 0x3fd
        mov     cx, 0xffff              ; bounded: no COM1 must not hang it
.wait:  in      al, dx
        test    al, 0x20
        jnz     .send
        loop    .wait
.send:  mov     al, bl
        mov     dx, 0x3f8
        out     dx, al
        mov     dl, bl
        mov     ah, 0x02
        int     0x21
        popad
        ret

puts:                                   ; si = asciiz
        lodsb
        test    al, al
        jz      .done
        call    putc
        jmp     puts
.done:  ret

; ------------------------------------------------------------------ data

parts:       dw tone, sample_polled, sample_irq, data_bit
; C major, C5 to C6
scale:       dw 2280, 2032, 1810, 1708, 1522, 1356, 1208, 1140, 0
single:      db 0xff
saved61:     db 0
phase:       dw 0
left:        dw 0
clocks:      dw 0
mark:        dw 0
old8:        dw 0, 0

str_banner:  db "spktest: the PC speaker", 13, 10, 0
str_tone:    db "1 timer tone (a buzz)", 13, 10, 0
str_polled:  db "2 sampled sine, polled (soft, no buzz)", 13, 10, 0
str_irq:     db "3 sampled sine, from the timer interrupt (as 2)", 13, 10, 0
str_skip:    db "3 skipped: the timer interrupt needs MS-DOS mode", 13, 10, 0
str_data:    db "4 data bit by hand (a buzz)", 13, 10, 0
str_done:    db "DONE", 13, 10, 0

sine:
        db      128, 131, 134, 137, 140, 143, 146, 149, 152, 155, 158, 162, 165, 167, 170, 173
        db      176, 179, 182, 185, 188, 190, 193, 196, 198, 201, 203, 206, 208, 211, 213, 215
        db      218, 220, 222, 224, 226, 228, 230, 232, 234, 235, 237, 238, 240, 241, 243, 244
        db      245, 246, 248, 249, 250, 250, 251, 252, 253, 253, 254, 254, 254, 255, 255, 255
        db      255, 255, 255, 255, 254, 254, 254, 253, 253, 252, 251, 250, 250, 249, 248, 246
        db      245, 244, 243, 241, 240, 238, 237, 235, 234, 232, 230, 228, 226, 224, 222, 220
        db      218, 215, 213, 211, 208, 206, 203, 201, 198, 196, 193, 190, 188, 185, 182, 179
        db      176, 173, 170, 167, 165, 162, 158, 155, 152, 149, 146, 143, 140, 137, 134, 131
        db      128, 124, 121, 118, 115, 112, 109, 106, 103, 100, 97, 93, 90, 88, 85, 82
        db      79, 76, 73, 70, 67, 65, 62, 59, 57, 54, 52, 49, 47, 44, 42, 40
        db      37, 35, 33, 31, 29, 27, 25, 23, 21, 20, 18, 17, 15, 14, 12, 11
        db      10, 9, 7, 6, 5, 5, 4, 3, 2, 2, 1, 1, 1, 0, 0, 0
        db      0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 4, 5, 5, 6, 7, 9
        db      10, 11, 12, 14, 15, 17, 18, 20, 21, 23, 25, 27, 29, 31, 33, 35
        db      37, 40, 42, 44, 47, 49, 52, 54, 57, 59, 62, 65, 67, 70, 73, 76
        db      79, 82, 85, 88, 90, 93, 97, 100, 103, 106, 109, 112, 115, 118, 121, 124

pulses:                                 ; 256 bytes, past the end of the file
