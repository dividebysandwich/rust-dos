; PRBX.EXE, built with FASM. It asks for all of the memory, as most
; linkers have programs do.
        format  MZ
        entry   main:start
        stack   100h
        heap    0FFFFh
EXE     = 1
BASE    = 0
segment main
        include 'prb.inc'
