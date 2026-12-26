; DOSDEL.COM: deletes, renames, opens and creates C:\LOCK\CHILDB.EXE,
; a program that is running, through int 21h, and writes what each call
; returned (the carry flag and AX) to C:\LOCK\DOS.TXT. LOCKP.EXE runs
; it. A critical error (int 24h) fails the call, and the line says it
; came.
; Assemble with fasm: fasm dosdel.asm dosdel.com
        org     100h

        mov     ax, 2524h               ; a critical error fails the call
        mov     dx, critical
        int     21h
        mov     ah, 3Ch                 ; create the log
        xor     cx, cx
        mov     dx, logname
        int     21h
        mov     [log], ax

        mov     si, t41                 ; 41h: delete
        mov     ah, 41h
        mov     dx, child
        int     21h
        call    show

        mov     si, t7141               ; 7141h: delete, long names
        mov     ax, 7141h
        xor     si, si
        xor     cx, cx
        mov     dx, child
        stc
        int     21h
        mov     si, t7141
        call    show

        mov     si, t56                 ; 56h: rename
        mov     ah, 56h
        mov     dx, child
        mov     di, child2
        int     21h
        call    show
        jc      @f
        mov     ah, 56h                 ; renamed: back again
        mov     dx, child2
        mov     di, child
        int     21h
@@:
        mov     si, t7156               ; 7156h: rename, long names
        mov     ax, 7156h
        mov     dx, child
        mov     di, child2
        stc
        int     21h
        call    show
        jc      @f
        mov     ax, 7156h
        mov     dx, child2
        mov     di, child
        int     21h
@@:
        mov     si, t3d00               ; 3Dh: open to read, compatibility
        mov     ax, 3D00h
        call    open
        mov     si, t3d40               ; open to read, deny none
        mov     ax, 3D40h
        call    open
        mov     si, t3d42               ; open to read and write, deny none
        mov     ax, 3D42h
        call    open
        mov     si, t3d01               ; open to write, compatibility
        mov     ax, 3D01h
        call    open
        mov     si, t6c                 ; 6Ch: open to read and write
        mov     ax, 6C00h
        mov     bx, 0042h
        xor     cx, cx
        mov     dx, 0001h               ; open, fail if missing
        mov     si, child
        int     21h
        pushf
        push    ax
        mov     si, t6c
        call    show
        pop     bx
        popf
        jc      @f
        mov     ah, 3Eh
        int     21h
@@:
        mov     si, t3c                 ; 3Ch: create, which empties it
        mov     ah, 3Ch
        xor     cx, cx
        call    open

        mov     ah, 3Eh
        mov     bx, [log]
        int     21h
        mov     ax, 4C00h
        int     21h

; Opens the child's file with AX, logs it as SI says, and closes it.
open:
        mov     dx, child
        int     21h
        pushf
        push    ax
        call    show
        pop     bx
        popf
        jc      .done
        mov     ah, 3Eh
        int     21h
.done:
        ret

; Writes the text at SI, then " = CF c, AX hhhh" and CR LF, for the
; flags and AX the call left.
show:
        pushf
        push    ax
        mov     dx, si
        mov     cx, 0
@@:
        cmp     byte [si], 0
        je      @f
        inc     si
        inc     cx
        jmp     @b
@@:
        mov     ah, 40h
        mov     bx, [log]
        int     21h
        pop     ax
        popf
        mov     byte [cf], '0'
        jnc     @f
        mov     byte [cf], '1'
@@:
        mov     bl, [c24]               ; whether int 24h was called
        mov     [crit], bl
        mov     byte [c24], '0'
        mov     di, hex
        mov     cx, 4
.digit:
        rol     ax, 4
        mov     bl, al
        and     bl, 0Fh
        add     bl, '0'
        cmp     bl, '9'
        jbe     @f
        add     bl, 'A' - '0' - 10
@@:
        mov     [di], bl
        inc     di
        loop    .digit
        mov     ah, 40h
        mov     bx, [log]
        mov     cx, tail_end - tail
        mov     dx, tail
        int     21h
        ret

; int 24h: notes the call and fails the call that raised it, as a user
; would with "Fail".
critical:
        mov     byte [cs:c24], '1'
        mov     al, 3
        iret

logname db      'C:\LOCK\DOS.TXT', 0
child   db      'C:\LOCK\CHILDB.EXE', 0
child2  db      'C:\LOCK\CHILDB2.EXE', 0
t41     db      'int 21h 41h delete CHILDB', 0
t7141   db      'int 21h 7141h delete CHILDB', 0
t56     db      'int 21h 56h rename CHILDB', 0
t7156   db      'int 21h 7156h rename CHILDB', 0
t3d00   db      'int 21h 3D00h open CHILDB', 0
t3d40   db      'int 21h 3D40h open CHILDB', 0
t3d42   db      'int 21h 3D42h open CHILDB', 0
t3d01   db      'int 21h 3D01h open CHILDB', 0
t6c     db      'int 21h 6C00h open CHILDB read+write', 0
t3c     db      'int 21h 3Ch create CHILDB', 0
tail    db      ' = CF '
cf      db      '0'
        db      ', AX '
hex     db      '0000'
        db      ', int 24h '
crit    db      '0', 13, 10
tail_end:
c24     db      '0'
log     dw      0
