; SELFPRB.EXE's segment 2, where the program starts. The loader puts a
; far pointer to its entry_log at 2 and one to KERNEL's Yield at 6 as
; it loads the segment. Assembled with fasm into code.bin.

use16
org 0

        jmp short start
log_ptr         dd 0                    ; 02h entry_log
yield_ptr       dd 0                    ; 06h Yield

; The registers as Windows starts the program. SP and the limit of SS
; go to DS:12h and DS:14h first, without using the stack, which may lie
; outside SS; then SP moves to the end of SS if it does, so that the
; log can be written.
start:
        mov [10h], ax
        mov [12h], sp
        mov ax, ss
        lsl ax, ax
        mov [14h], ax
        mov ax, sp
        sub ax, 2
        cmp ax, [14h]
        jbe .fits
        mov ax, [14h]
        and ax, 0FFFEh
        mov sp, ax
.fits:  mov ax, [10h]
        call far dword [cs:log_ptr]

; Give the turn to other tasks 100 times, so that the program that
; started this one can look at it while it runs, then end.
        mov si, 100
.again: call far dword [cs:yield_ptr]
        dec si
        jnz .again
        mov ax, 4C00h
        int 21h
