; DIV.COM: appends a line to C:\PRB\PRB.TXT, then divides by zero, which
; DOS ends it for. A line after that would say that it went on. Built with
; FASM.
        org     100h
        mov     dx, before
        mov     cx, before_end - before
        call    log
        xor     cx, cx
        div     cx
        mov     dx, after
        mov     cx, after_end - after
        call    log
        int     20h

log:    push    cx
        push    dx
        mov     dx, name_log
        mov     ax, 3D01h
        int     21h
        mov     bx, ax
        xor     cx, cx
        xor     dx, dx
        mov     ax, 4202h
        int     21h
        pop     dx
        pop     cx
        mov     ah, 40h
        int     21h
        mov     ah, 3Eh
        int     21h
        ret

name_log db     'C:\PRB\PRB.TXT', 0
before  db      'DIV.COM divides by zero', 13, 10
before_end:
after   db      'DIV.COM went on', 13, 10
after_end:
