; BIG.EXE, whose header asks for 1 MB of memory. Built with FASM.
        db      'MZ'
        dw      30h, 1, 0, 2, 0FFFFh, 0FFFFh, 0, 100h, 0, 0, 0, 1Ch, 0
        dw      0, 0
        mov     ax, 4C00h
        int     21h
        db      30h - $ dup 0
