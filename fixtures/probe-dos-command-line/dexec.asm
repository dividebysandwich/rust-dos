; DEXEC.COM: starts a Windows program with INT 21h AX=4B00h, as a DOS
; program does. Its argument, A to D, picks the path and the command tail.
; Build: fasm dexec.asm DEXEC.COM
use16
org 100h
        mov sp, stack_top
        mov bx, (stack_top - 100h + 100h + 15) / 16
        mov ah, 4Ah
        int 21h
        mov bl, [82h]
        and bx, 0DFh
        sub bx, 'A'
        cmp bx, 3
        ja done
        shl bx, 2
        mov dx, [table + bx]
        mov ax, [table + bx + 2]
        mov [block + 2], ax
        mov [block + 4], cs
        mov [block + 8], cs
        mov [block + 12], cs
        mov bx, block
        mov ax, 4B00h
        int 21h
        push cs
        pop ds
        jnc done
        mov dx, fails
        mov ah, 9
        int 21h
done:   mov ax, 4C00h
        int 21h
table   dw child, blanks, alias, plain, relative, none, folder, plain
block   dw 0, 0, 0, 5Ch, 0, 6Ch, 0
child   db 'C:\PRB\CHILD.EXE', 0
alias   db 'C:\PRB\MYTOOL~1.EXE', 0
relative db 'child.exe', 0
folder  db 'C:\PRB\AB~1\CHILD.EXE', 0
blanks  db 9, '   -a  b ', 13
plain   db 3, ' -a', 13
none    db 0, 13
fails   db 'EXEC fails', 13, 10, '$'
        align 2
        rb 256
stack_top:
