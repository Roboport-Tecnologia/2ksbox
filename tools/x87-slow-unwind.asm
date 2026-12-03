; A fault inside an x87 slow block (QEMU patch 105), for test.sh's
; x87-slow-unwind check. Patch 06 emits a slow block after its TB's last
; instruction, so a fault in one used to unwind to that last instruction:
; the guest resumed there and every instruction between was skipped (Age
; of Mythology: The Titans on Windows 98 returned through its `fstps m32;
; add $4,%esp; ret` with ESP 4 short).
;
; The boot sector enters protected mode with paging, the page at 4 MiB
; not present, and a #PF handler that maps it on first touch, as Windows
; 98 does. At PC=53 (the shadow's inline mode) an x80 that is no double
; (1 + 2^-60) is loaded, which leaves its slot to the helper, and `fstp
; dword` to the unmapped page takes its slow block, where the store
; faults. Two `inc ecx` follow it in the same TB. The guest must come back
; at the fstp: one fault, ecx 2, 1.0f stored, the stack empty. The verdict
; goes to SeaBIOS's debug port (0x402).
;
;   nasm -f bin -o t.img tools/x87-slow-unwind.asm
;   qemu-system-i386 -cpu pentium3 -drive file=t.img,format=raw,if=floppy \
;     -device isa-debugcon,iobase=0x402,chardev=... (x87-fast=off: the control)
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
    dq 0x00cf92000000ffff       ; 0x10 data
gdtr:
    dw gdtr - gdt - 1
    dd gdt

    times 510 - ($ - $$) db 0
    dw 0xaa55

bits 32
PD      equ 0x10000
PT0     equ 0x11000             ; 0..4 MiB, identity
PT1     equ 0x12000             ; 4..8 MiB, not present until touched
IDT     equ 0x13000
TARGET  equ 0x400000

pm32:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov esp, 0x90000

    mov edi, PD                 ; clear PD, PT0, PT1, IDT
    xor eax, eax
    mov ecx, 4 * 1024
    rep stosd
    mov edi, PT0
    mov eax, 3
.map:
    stosd
    add eax, 0x1000
    cmp edi, PT0 + 4096
    jne .map
    mov dword [PD], PT0 + 3
    mov dword [PD + 4], PT1 + 3
    mov eax, pf_handler         ; IDT entry 14: 32-bit interrupt gate
    mov word [IDT + 14 * 8], ax
    mov word [IDT + 14 * 8 + 2], 0x08
    mov word [IDT + 14 * 8 + 4], 0x8e00
    shr eax, 16
    mov word [IDT + 14 * 8 + 6], ax
    lidt [idtr]
    mov eax, PD
    mov cr3, eax
    mov eax, cr0
    or eax, 0x80000022          ; PG, NE, MP
    and eax, ~4                 ; no EM
    mov cr0, eax

    fninit
    fldcw [cw53]                ; PC=53, round nearest, all masked: inline mode
    jmp t1                      ; fldcw ends the TB; start a new one
t1:
    xor ecx, ecx
    fld tword [x80]             ; a helper: the slot is the x80 itself
    fstp dword [TARGET]         ; not a double: slow block; the page faults
    inc ecx                     ; skipped when the fault unwound to the jmp
    inc ecx
    jmp t2
t2:
    mov esi, bad
    cmp ecx, 2
    jne .out
    cmp dword [faults], 1
    jne .out
    cmp dword [TARGET], 0x3f800000
    jne .out
    fnstsw ax
    and ax, 0x3800              ; TOP back to 0
    jnz .out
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

pf_handler:                     ; map the page CR2 names, count, retry
    push eax
    mov eax, cr2
    and eax, 0xfffff000
    or eax, 3
    push ebx
    mov ebx, cr2
    shr ebx, 12
    and ebx, 0x3ff
    mov [PT1 + ebx * 4], eax
    pop ebx
    mov eax, cr2
    invlpg [eax]
    inc dword [faults]
    pop eax
    add esp, 4                  ; the error code
    iret

align 4
idtr:
    dw 15 * 8 - 1
    dd IDT
cw53:
    dw 0x027f
faults:
    dd 0
x80:
    dq 0x8000000000000010       ; 1 + 2^-60: no double holds it
    dw 0x3fff
good:
    db "X87 SLOW UNWIND OK", 10, 0
bad:
    db "X87 SLOW UNWIND BAD", 10, 0
end:
    times 2048 - ($ - $$) db 0
