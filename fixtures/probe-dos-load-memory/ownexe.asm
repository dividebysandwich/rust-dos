; OWNX.EXE (own.inc). It asks for all of the memory, as most linkers have
; programs do.
        format  MZ
        entry   main:start
        stack   100h
        heap    0FFFFh
segment main
        include 'own.inc'
t_name  db      'OWNX.EXE', 0
image_end:
