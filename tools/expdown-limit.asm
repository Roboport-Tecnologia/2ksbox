; An expand-down data segment's limit (QEMU patch 106), for test.sh's
; expdown-limit check. Windows 9x's Win32 DS, ES and SS are expand-down
; 32-bit segments with base 0 and limit 0xffff: offsets 0 to 0xffff fault,
; which is the null-pointer protection there (page 0 stays mapped). TCG
; checked no segment limit, so SecuROM's `movb $0,(0)` went through and
; Master of Olympus: Zeus waited for ever on Windows 98.
;
; A prefetch is never checked: the hardware never faults one, and 3DMark
; 99's demo prefetches a null pointer (2026-12-16).
;
; The boot sector enters protected mode (no paging) and loads DS with such
; a segment. Reads at 0 and 0xffff must raise #GP; a prefetch of 0 and a
; read at 0x10000 must not, and SS (flat) and ES (flat) stay unchecked.
; The #GP handler counts and steps over the 2-byte `mov al,[eax]`. The
; verdict goes to SeaBIOS's debug port (0x402): EXPDOWN OK (two faults,
; the first at offset 0), or
; EXPDOWN NONE (no fault: what -cpu ...,expand-down-limits=off and QEMU
; before the patch give), or EXPDOWN BAD.
;
;   nasm -f bin -o t.img tools/expdown-limit.asm
;   qemu-system-i386 -cpu pentium3 -drive file=t.img,format=raw,if=floppy \
;     -device isa-debugcon,iobase=0x402,chardev=...
bits 16
org 0x7c00

    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7c00
    mov ah, 2                   ; read the rest: sectors 2.., to 0x7e00
    mov al, (end - pm32 + 511) / 512
    mov cx, 2
    xor dh, dh
    mov bx, 0x7e00
    int 0x13
    in al, 0x92                 ; A20
    or al, 2
    out 0x92, al
    lgdt [gdtr]
    mov eax, cr0
    or al, 1
    mov cr0, eax
    jmp 0x08:pm32

align 8
gdt:
    dq 0
    dq 0x00cf9a000000ffff       ; 0x08 code, flat 32-bit
    dq 0x00cf92000000ffff       ; 0x10 data, flat
    dq 0x004096000000ffff       ; 0x18 data, expand-down, base 0, limit 0xffff, B=1
gdtr:
    dw gdtr - gdt - 1
    dd gdt

    times 510 - ($ - $$) db 0
    dw 0xaa55

bits 32
IDT     equ 0x13000

pm32:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov esp, 0x90000

    mov edi, IDT                ; an empty IDT but for #GP (13)
    xor eax, eax
    mov ecx, 32 * 2
    rep stosd
    mov eax, gp_handler
    mov word [IDT + 13 * 8], ax
    mov word [IDT + 13 * 8 + 2], 0x08
    mov word [IDT + 13 * 8 + 4], 0x8e00
    shr eax, 16
    mov word [IDT + 13 * 8 + 6], ax
    lidt [idtr]

    mov ax, 0x18                ; DS expand-down; the counters stay on ES
    mov ds, ax
    xor eax, eax
    mov al, [eax]               ; offset 0: #GP
    prefetchnta [eax]           ; offset 0, but a prefetch: no fault (3DMark 99)
    mov eax, 0xffff
    mov al, [eax]               ; the limit itself: #GP
    mov eax, 0x10000
    mov al, [eax]               ; above the limit: no fault
    mov ax, 0x10
    mov ds, ax

    mov esi, none
    mov eax, [faults]
    test eax, eax
    jz .out
    mov esi, bad
    cmp eax, 2
    jne .out
    cmp dword [first_off], 0
    jne .out
    mov esi, good
.out:
    mov dx, 0x402
.puts:
    lodsb
    test al, al
    jz .halt
    out dx, al
    jmp .puts
.halt:
    hlt
    jmp .halt

gp_handler:                     ; [esp] error code, [esp+4] eip
    push ebx
    mov ebx, [es:faults]
    test ebx, ebx
    jnz .counted
    mov [es:first_off], eax     ; the offset the first fault was at
.counted:
    inc dword [es:faults]
    pop ebx
    add dword [esp + 4], 2      ; over the 2-byte mov al,[eax]
    add esp, 4                  ; the error code
    iret

align 4
idtr:
    dw 32 * 8 - 1
    dd IDT
faults:
    dd 0
first_off:
    dd 0xffffffff
good:
    db "EXPDOWN OK", 10, 0
none:
    db "EXPDOWN NONE", 10, 0
bad:
    db "EXPDOWN BAD", 10, 0
end:
    times 2048 - ($ - $$) db 0
