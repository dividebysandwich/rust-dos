; FADEPRB: samples Bugfixed's morph fade (issue 2879) from the RTC's
; periodic interrupt at 1024 Hz.
;
; First run: installs itself (INT 70h, RTC status B PIE, IRQ 8 unmasked)
; and stays resident. Second run: turns the interrupt off, writes
; FADE.BIN in the current folder and frees the resident copy.
;
; Each sample looks at the code the interrupt stopped. When that code's
; segment holds the fade's counter read at offset 1B43h and the frame
; routine's clear at offset 036Ch, which it knows by a hash of their 10
; bytes (SIGHASH), the sample is sorted by its offset into one of these
; regions:
;   0 the fade's add loop (1B5A-1B6E), the 65,536-pass loop when CX is 0
;   1 the fade's wait for the retrace (1B6F-1B7B)
;   2 the fade's palette write (1B7C-1B92)
;   3 the rest of the fade (1B37-1B59, 1B93-1BAF)
;   4 the frame's wait for the retrace before its copy (3671-367D)
;   5 the frame's copy to video memory (367E-3680)
;   6 the frame's clear of its buffer (3681-368E)
;   7 the rest of that segment (the frame's transforms and drawing)
;   8 other code (another segment, the BIOS, the music player)
;   9 the demo's timer handler (4394-44FF)
; A record is written at the first sample in the fade (0-3) after one
; outside it, and when the fade's remaining steps (CS:1A11h) or its last
; counter read (CS:1A13h) change: the sample's number, those two words,
; the offset, the region, and the samples in each region since the last
; record.
;
; Build: wasm fadeprb.asm ; wlink format dos com file fadeprb.obj

.386
_TEXT segment use16 para public 'CODE'
assume cs:_TEXT, ds:_TEXT, es:_TEXT, ss:_TEXT
org 100h

MAXE    equ 900
; The hash of the bytes at 1B43h-1B48h and 036Ch-036Fh: each step
; multiplies by SIGMUL and takes in the next dword (word at 1B47h) by XOR.
SIGMUL  equ 9E3779B1h
SIGHASH equ 583DCC1Bh
ENTSZ   equ 32

start:
        jmp     init

sig     db      'FADEPRB1'
old70   dd      0
now     dd      0
nent    dw      0
lastfd  db      0
        db      0
lastrem dw      0FFFFh
lastcnt dw      0FFFFh
hist    dw      10 dup (0)
hdrend:

h70:
        push    ax
        push    bx
        push    cx
        push    dx
        push    si
        push    di
        push    bp
        push    ds
        push    es
        mov     bp, sp
        mov     al, 0Ch
        out     70h, al
        in      al, 71h
        push    cs
        pop     ds
        add     word ptr [now], 1
        adc     word ptr [now+2], 0
        mov     si, [bp+18]             ; interrupted IP
        mov     es, [bp+20]             ; interrupted CS
        mov     bx, 8
        push    eax                     ; the program's upper half too
        mov     eax, es:[1B43h]
        imul    eax, eax, SIGMUL
        xor     ax, es:[1B47h]
        imul    eax, eax, SIGMUL
        xor     eax, es:[036Ch]
        imul    eax, eax, SIGMUL
        cmp     eax, SIGHASH
        pop     eax
        jne     count
        mov     bx, 7
        cmp     si, 1B37h
        jb      lowpart
        cmp     si, 1BB0h
        jae     highpart
        mov     bx, 3
        cmp     si, 1B5Ah
        jb      infade
        mov     bx, 0
        cmp     si, 1B6Fh
        jb      infade
        mov     bx, 1
        cmp     si, 1B7Ch
        jb      infade
        mov     bx, 2
        cmp     si, 1B93h
        jb      infade
        mov     bx, 3
        jmp     infade
lowpart:
        cmp     si, 3671h
        jmp     framech
highpart:
        cmp     si, 3671h
        jb      notfade
        cmp     si, 367Eh
        jae     hp2
        mov     bx, 4
        jmp     notfade
hp2:
        cmp     si, 3681h
        jae     hp3
        mov     bx, 5
        jmp     notfade
hp3:
        cmp     si, 368Fh
        jae     hp4
        mov     bx, 6
        jmp     notfade
hp4:
        cmp     si, 4394h
        jb      notfade
        cmp     si, 4500h
        jae     notfade
        mov     bx, 9
        jmp     notfade
framech:
        jmp     notfade
infade:
        mov     cx, es:[1A11h]
        mov     dx, es:[1A13h]
        cmp     byte ptr [lastfd], 0
        je      rec
        cmp     cx, [lastrem]
        jne     rec
        cmp     dx, [lastcnt]
        je      fadeon
rec:
        mov     [lastrem], cx
        mov     [lastcnt], dx
        mov     di, [nent]
        cmp     di, MAXE
        jae     fadeon
        inc     word ptr [nent]
        shl     di, 5
        add     di, offset buf
        push    cs
        pop     es
        mov     ax, word ptr [now]
        mov     [di], ax
        mov     ax, word ptr [now+2]
        mov     [di+2], ax
        mov     [di+4], cx
        mov     [di+6], dx
        mov     [di+8], si
        mov     [di+10], bx
        push    si
        mov     si, offset hist
        add     di, 12
        mov     cx, 10
        cld
        rep     movsw
        mov     di, offset hist
        mov     cx, 10
        xor     ax, ax
        rep     stosw
        pop     si
fadeon:
        mov     byte ptr [lastfd], 1
        jmp     count2
notfade:
        mov     byte ptr [lastfd], 0
count:
count2:
        add     bx, bx
        inc     word ptr [hist+bx]
        mov     al, 20h
        out     0A0h, al
        out     20h, al
        pop     es
        pop     ds
        pop     bp
        pop     di
        pop     si
        pop     dx
        pop     cx
        pop     bx
        pop     ax
        iret

buf     db      MAXE*ENTSZ dup (?)
bufend:

msgins  db      'FADEPRB installed', 13, 10, '$'
msgdump db      'FADEPRB dumped to FADE.BIN', 13, 10, '$'
msgerr  db      'FADEPRB: cannot write FADE.BIN', 13, 10, '$'
fname   db      'FADE.BIN', 0

rtcset:                                 ; AL = register, AH = OR mask, CL = AND mask
        push    ax
        out     70h, al
        in      al, 71h
        and     al, cl
        or      al, ah
        mov     ah, al
        pop     dx
        mov     al, dl
        out     70h, al
        mov     al, ah
        out     71h, al
        ret

init:
        mov     ax, 3570h
        int     21h
        mov     di, offset sig
        mov     si, di
        mov     cx, 8
        cld
        repe    cmpsb
        je      dump
        mov     word ptr [old70], bx
        mov     word ptr [old70+2], es
        mov     dx, offset h70
        mov     ax, 2570h
        int     21h
        cli
        mov     al, 0Ah                 ; 1024 Hz
        mov     ah, 06h
        mov     cl, 0F0h
        call    rtcset
        mov     al, 0Bh                 ; PIE on
        mov     ah, 40h
        mov     cl, 0FFh
        call    rtcset
        mov     al, 0Ch
        out     70h, al
        in      al, 71h
        in      al, 0A1h
        and     al, 0FEh
        out     0A1h, al
        in      al, 21h
        and     al, 0FBh
        out     21h, al
        sti
        mov     dx, offset msgins
        mov     ah, 9
        int     21h
        mov     dx, offset bufend
        add     dx, 15
        shr     dx, 4
        mov     ax, 3100h
        int     21h

dump:
        cli
        mov     al, 0Bh                 ; PIE off
        mov     ah, 0
        mov     cl, 0BFh
        call    rtcset
        mov     al, 0Ch
        out     70h, al
        in      al, 71h
        sti
        push    ds
        lds     dx, es:[old70]
        mov     ax, 2570h
        int     21h
        pop     ds
        mov     ah, 3Ch
        xor     cx, cx
        mov     dx, offset fname
        int     21h
        jc      werr
        mov     bx, ax
        mov     cx, es:[nent]
        shl     cx, 5
        add     cx, offset buf - offset sig
        push    ds
        push    es
        pop     ds
        mov     dx, offset sig
        mov     ah, 40h
        int     21h
        pop     ds
        mov     ah, 3Eh
        int     21h
        mov     ah, 49h                 ; free the resident copy
        int     21h
        mov     dx, offset msgdump
        mov     ah, 9
        int     21h
        mov     ax, 4C00h
        int     21h
werr:
        mov     dx, offset msgerr
        mov     ah, 9
        int     21h
        mov     ax, 4C01h
        int     21h

_TEXT ends
end start
