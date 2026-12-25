; TAIL.COM: adds to C:\PRB\DOSCMD.TXT, in brackets, its command tail, as
; DOS wrote it at PSP:0080h, and its path after its environment.
; Build: fasm tail.asm TAIL.COM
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
        mov si, before
        mov cx, after - before
        call write
        mov si, 81h
        mov cl, [80h]
        xor ch, ch
        call write
        mov si, after
        mov cx, path - after
        call write
        mov si, path
        mov cx, log - path
        call write
        mov es, [2Ch]
        xor di, di
        xor al, al
        mov cx, 8000h
        cld
next:   repne scasb             ; a variable's end
        scasb                   ; and the last one's
        jne next
        add di, 2
        mov si, di
        repne scasb
        mov cx, di
        sub cx, si
        dec cx
        push es
        pop ds
        call write
        push cs
        pop ds
        mov si, after
        mov cx, path - after
        call write
        mov ah, 3Eh
        int 21h
done:   mov ax, 4C00h
        int 21h
write:  jcxz empty              ; a write of no bytes would cut the file
        mov dx, si
        mov ah, 40h
        int 21h
empty:  ret
before  db '  tail ['
after   db ']', 13, 10
path    db '  path ['
log     db 'C:\PRB\DOSCMD.TXT', 0
