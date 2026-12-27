; DSTB.COM: the busy DOS child of DOSTURN.EXE. The first letter of its
; command tail names its files: it creates C:\DSP\<letter>1.TXT as it
; starts, waits for the BIOS tick count at 0040:006C to change, and then
; spins for 55 ticks (about 3 s) reading it, with no call to DOS or the
; BIOS, counting its passes through the loop. Each time the count
; changes it records by how much (a word) and the passes since the last
; change (a double word), for up to 80 changes. Then it writes those
; records to C:\DSP\<letter>P.TXT, creates C:\DSP\<letter>2.TXT and
; exits with code 0. Built with FASM.
        org     100h
        mov     si, 81h
skip:   lodsb
        cmp     al, ' '
        je      skip
        mov     [first + 7], al
        mov     [second + 7], al
        mov     [passes + 7], al
        mov     dx, first
        call    make
        mov     ax, 40h
        mov     es, ax
        mov     bp, [es:6Ch]
edge:   cmp     bp, [es:6Ch]
        je      edge
        mov     bp, [es:6Ch]
        mov     bx, bp
        mov     di, buf
        xor     ecx, ecx
spin:   inc     ecx
        mov     ax, [es:6Ch]
        cmp     ax, bx
        je      spin
        mov     dx, ax
        sub     dx, bx
        cmp     di, buf + 6 * 80
        jb      room
        sub     di, 6
room:   mov     [di], dx
        mov     [di + 2], ecx
        add     di, 6
        xor     ecx, ecx
        mov     bx, ax
        sub     ax, bp
        cmp     ax, 55
        jb      spin
        mov     ah, 3Ch
        xor     cx, cx
        mov     dx, passes
        int     21h
        jc      nolog
        mov     bx, ax
        mov     ah, 40h
        mov     cx, di
        sub     cx, buf
        mov     dx, buf
        int     21h
        mov     ah, 3Eh
        int     21h
nolog:  mov     dx, second
        call    make
        mov     ax, 4C00h
        int     21h

; Create the file DS:DX names, empty, and close it.
make:   mov     ah, 3Ch
        xor     cx, cx
        int     21h
        jc      made
        mov     bx, ax
        mov     ah, 3Eh
        int     21h
made:   ret

first   db      'C:\DSP\?1.TXT', 0
second  db      'C:\DSP\?2.TXT', 0
passes  db      'C:\DSP\?P.TXT', 0
buf     rb      6 * 80
