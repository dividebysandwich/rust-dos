; BAD.EXE, whose header is longer than the file. Built with FASM.
        db      'MZ'
        dw      20h, 1, 0, 100h, 0, 0FFFFh, 0, 100h, 0, 0, 0, 1Ch, 0
        dw      0, 0
