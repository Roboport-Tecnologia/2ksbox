/*
 * nullpage.c: NULLPAGE.EXE, whether a Win32 program's access to address 0
 * faults, and whether a trap flag set from the exception handler single-
 * steps what follows: the sequence SecuROM 4 starts its decryption with
 * (a `movb $0,(0)` whose access violation its handler answers by setting
 * TF in the context; every single-step exception then advances the loop).
 * Master of Olympus: Zeus waited for ever on Windows 98 because that write
 * never faulted.
 *
 * Four lines to C:\2KSBOX\NULLPAGE.LOG (guestlog.h), then NULLPAGE DONE:
 *   read  0: FAULT | no fault (byte xx)
 *   write 0: FAULT | no fault      (the byte read back, so nothing changes)
 *   steps after the fault: n       (single-step exceptions from the TF the
 *                                   handler set; 32 expected)
 *   steps from popf: n             (TF set by the program itself: the
 *                                   control that single-stepping works)
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include <windows.h>
#include <stdio.h>
#include "guestlog.h"

#define STEP_LIMIT 32

extern char np_rd[], np_wr[], np_rd_end[], np_wr_end[];
static volatile LONG read_fault, write_fault, steps, arm_tf;

static LONG WINAPI filter(EXCEPTION_POINTERS *e)
{
    DWORD code = e->ExceptionRecord->ExceptionCode;
    CONTEXT *c = e->ContextRecord;

    if (code == EXCEPTION_ACCESS_VIOLATION && c->Eip == (DWORD)np_rd) {
        read_fault = 1;
        c->Eip = (DWORD)np_rd_end;
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    if (code == EXCEPTION_ACCESS_VIOLATION && c->Eip == (DWORD)np_wr) {
        write_fault = 1;
        c->Eip = (DWORD)np_wr_end;
        if (arm_tf) {
            c->EFlags |= 0x100;     /* what SecuROM's handler does */
        }
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    if (code == EXCEPTION_SINGLE_STEP) {
        if (++steps < STEP_LIMIT) {
            c->EFlags |= 0x100;
        } else {
            c->EFlags &= ~0x100;
        }
        return EXCEPTION_CONTINUE_EXECUTION;
    }
    return EXCEPTION_CONTINUE_SEARCH;
}

/* 64 nops for the trap flag to walk over */
#define NOPS16 "nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;nop;"
#define NOPS64 NOPS16 NOPS16 NOPS16 NOPS16

int main(void)
{
    FILE *f = guest_log_open("NULLPAGE.LOG", "w");
    unsigned char byte = 0xee;
    LONG after_fault, from_popf;

    SetUnhandledExceptionFilter(filter);

    /* read, then write the same byte back: the interrupt table stays as it was */
    __asm__ volatile(
        "xorl %%eax, %%eax\n"
        "movb %1, %%cl\n"
        ".globl _np_rd\n_np_rd:\n"
        "movb (%%eax), %%cl\n"
        ".globl _np_rd_end\n_np_rd_end:\n"
        "movb %%cl, %0\n"
        : "=m"(byte) : "m"(byte) : "eax", "ecx", "memory");
    arm_tf = 1;
    steps = 0;
    __asm__ volatile(
        "xorl %%eax, %%eax\n"
        "movb %0, %%cl\n"
        ".globl _np_wr\n_np_wr:\n"
        "movb %%cl, (%%eax)\n"
        ".globl _np_wr_end\n_np_wr_end:\n"
        NOPS64
        : : "m"(byte) : "eax", "ecx", "memory");
    after_fault = steps;
    arm_tf = 0;

    steps = 0;
    __asm__ volatile(
        "pushfl\n"
        "orl $0x100, (%%esp)\n"
        "popfl\n"
        NOPS64
        : : : "memory");
    from_popf = steps;

    if (f) {
        fprintf(f, "read  0: %s", read_fault ? "FAULT\n" : "no fault");
        if (!read_fault) {
            fprintf(f, " (byte %02x)\n", byte);
        }
        fprintf(f, "write 0: %s\n", write_fault ? "FAULT" : "no fault");
        fprintf(f, "steps after the fault: %ld\n", (long)after_fault);
        fprintf(f, "steps from popf: %ld\n", (long)from_popf);
        fprintf(f, "NULLPAGE DONE\n");
        fclose(f);
    }
    return 0;
}
