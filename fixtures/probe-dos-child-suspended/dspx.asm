; DSPX.COM: a DOS child of DOSMORE.EXE that ends at once with exit
; code 2Ah. Built with FASM.
        org     100h
        mov     ax, 4C2Ah
        int     21h
