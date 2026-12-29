; SELFD.DLL's segment 2: the entry point of a library that loads its own
; segments, which logs itself as code.asm does. Assembled with fasm into
; libcode.bin.

use16
org 0

        jmp short start
log_ptr         dd 0                    ; 02h entry_log
yield_ptr       dd 0                    ; 06h Yield

start:
        push ds
        push ax
        mov ax, sp
        mov [12h], ax
        mov ax, ss
        lsl ax, ax
        mov [14h], ax
        pop ax
        call far dword [cs:log_ptr]
        pop ds
        mov ax, 1
        retf
