; DIV.COM: divides by zero, which DOS ends it for. Built with FASM.
        org     100h
        xor     cx, cx
        div     cx
        int     20h
