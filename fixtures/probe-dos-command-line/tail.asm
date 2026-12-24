; TAIL.COM: adds its command tail, as DOS wrote it at PSP:0080h, to
; C:\PRB\DOSCMD.TXT in brackets. Build: fasm tail.asm TAIL.COM
use16
org 100h
        mov ax, 3D01h
        mov dx, log
        int 21h
        jc done
        mov bx, ax
        mov ax, 4202h
        xor cx, cx
        xor dx, dx
        int 21h
        mov dx, before
        mov cx, after - before
        mov ah, 40h
        int 21h
        mov dx, 81h
        mov cl, [80h]
        xor ch, ch
        jcxz empty              ; a write of no bytes would cut the file
        mov ah, 40h
        int 21h
empty:  mov dx, after
        mov cx, log - after
        mov ah, 40h
        int 21h
        mov ah, 3Eh
        int 21h
done:   mov ax, 4C00h
        int 21h
before  db '  tail ['
after   db ']', 13, 10
log     db 'C:\PRB\DOSCMD.TXT', 0
