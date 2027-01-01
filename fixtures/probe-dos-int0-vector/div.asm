; DIV.COM: divides by zero, which DOS ends it for. Built with FASM.
        org     100h
        xor     cx, cx
        div     cx
        mov     dx, after
        mov     ah, 9
        int     21h
        mov     ax, 4C00h
        int     21h
after   db      'DIV.COM went on', 13, 10, '$'
