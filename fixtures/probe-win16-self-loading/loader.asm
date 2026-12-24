; SELFPRB.EXE's segment 1: the loader of a self-loading program. It
; logs what Windows gives it to C:\PRB\SELF.TXT, a line for each call,
; with the file closed after each line. Assembled with fasm into
; loader.bin; mkself.py puts it into the NE file with its relocations.

use16
org 0

; The loader's table, which Windows fills in part (offsets 10h, 14h
; and 24h) before it calls BootApp.
        db 'A0'
        dw 0
        dw 0FFFFh, 0            ; 04h BootApp: relocated to 1:boot_stub
        dw 0FFFFh, 0            ; 08h LoadAppSeg: relocated to 1:load_stub
        dd 0                    ; 0Ch
        dd 0                    ; 10h MyAlloc
        dd 0                    ; 14h EntryAddrProc
        dd 0                    ; 18h ExitProc
        dd 0, 0                 ; 1Ch
        dd 0                    ; 24h SetOwner
        times 40h-$ db 0

; KERNEL's functions, far pointers that Windows relocates (mkself.py
; lists the ordinals in this order).
imp_task        dw 0FFFFh, 0    ; 40h GetCurrentTask (36)
imp_seek        dw 0FFFFh, 0    ; 44h _llseek (84)
imp_read        dw 0FFFFh, 0    ; 48h _lread (82)
imp_realloc     dw 0FFFFh, 0    ; 4Ch GlobalReAlloc (16)
imp_lock        dw 0FFFFh, 0    ; 50h GlobalLock (18)
imp_unlock      dw 0FFFFh, 0    ; 54h GlobalUnlock (19)
imp_allocsel    dw 0FFFFh, 0    ; 58h AllocSelector (175)
imp_freesel     dw 0FFFFh, 0    ; 5Ch FreeSelector (176)
imp_presto      dw 0FFFFh, 0    ; 60h PrestoChangoSelector (177)
imp_yield       dw 0FFFFh, 0    ; 64h Yield (29)
imp_pdb         dw 0FFFFh, 0    ; 68h GetCurrentPDB (37)
imp_getproc     dw 0FFFFh, 0    ; 6Ch GetProcAddress (50)
        times 80h-$ db 0

; Fixed entry points, which the table's relocations and segment 2 name.
boot_stub:      jmp near boot_app       ; 80h
load_stub:      jmp near load_app_seg   ; 83h
log_stub:       jmp near entry_log      ; 86h

path            db 'C:\PRB\SELF.TXT', 0
; What BootApp loads itself with its own LoadAppSeg: bit 0 the
; automatic data segment (3), bit 1 that and the code segment (2). With
; bit 2, LoadAppSeg gives the automatic data segment the heap and the
; stack too. Bits 3 and 4 choose what BootApp returns (.done).
; mkself.py sets it, in the byte before the imports.
boot_loads = 3Fh
; With bit 5 of it, BootApp logs first what GetProcAddress gives for the
; function DUNZIP of the second module that the program imports from.
s_proc          db ' proc=', 0
s_func          db 'DUNZIP', 0
s_boot          db 'BootApp task=', 0
s_load          db 'LoadAppSeg seg=', 0
s_alloc         db 'BootApp MyAlloc seg=', 0
s_entry         db 'Entry task=', 0
s_entry2        db 'Entry2 sp0=', 0
s_task          db ' task=', 0
s_pdb           db ' pdb=', 0
s_ss            db ' ss=', 0
s_sp            db ' sp=', 0
s_bp            db ' bp=', 0
s_sslim         db ' sslim=', 0
s_ds            db ' ds=', 0
s_dslim         db ' dslim=', 0
s_es            db ' es=', 0
s_cs            db ' cs=', 0
s_mod           db ' module=', 0
s_file          db ' file=', 0
s_handle        db ' handle=', 0
s_flags         db ' flags=', 0
s_before        db ' before=', 0
s_dxax          db ' dx:ax=', 0
s_colon         db ':', 0
s_size          db ' minalloc=', 0
s_sel           db ' sel=', 0
s_lim           db ' lim=', 0
s_read          db ' read=', 0
s_ax            db ' ax=', 0
s_bx            db ' bx=', 0
s_cx            db ' cx=', 0
s_dx            db ' dx=', 0
s_si            db ' si=', 0
s_di            db ' di=', 0
s_data          db ' data=', 0

; The line buffer of each routine: 80h bytes below its locals.
BUF = -90h

; Append the string at CS:SI to SS:DI.
out_str:
        push ss
        pop es
.next:  mov al, [cs:si]
        inc si
        or al, al
        jz .done
        stosb
        jmp .next
.done:  ret

; Append AX as four hex digits to SS:DI.
out_hex4:
        push ss
        pop es
        push cx
        mov cx, 4
.digit: rol ax, 4
        push ax
        and al, 0Fh
        add al, '0'
        cmp al, '9'
        jbe .put
        add al, 7
.put:   stosb
        pop ax
        loop .digit
        pop cx
        ret

; Append the string at CS:SI, then AX in hex.
put:
        push ax
        call out_str
        pop ax
        jmp out_hex4

; Write the line from SS:SI to SS:DI, with CR LF, at the end of the log.
flush:
        push ss
        pop es
        mov ax, 0A0Dh
        stosw
        push ds
        push cs
        pop ds
        mov dx, path
        mov ax, 3D01h
        int 21h
        jnc .opened
        mov ah, 3Ch
        xor cx, cx
        int 21h
        jc .fail
.opened:
        mov bx, ax
        mov ax, 4202h
        xor cx, cx
        xor dx, dx
        int 21h
        mov dx, si
        mov cx, di
        sub cx, si
        push ss
        pop ds
        mov ah, 40h
        int 21h
        mov ah, 3Eh
        int 21h
.fail:
        pop ds
        ret

; BootApp(hModule, hFile), Pascal: hModule at [bp+8], hFile at [bp+6].
; It logs its task, stack and arguments, then gives segments 2 and 3 a
; block each with MyAlloc and a size of 0, as GeoSafari History's loader
; does, and marks them allocated, not loaded: LoadAppSeg loads them.
boot_app:
        push bp
        mov bp, sp
        push ds
        push si
        push di
        sub sp, 8Ah
        lea di, [bp+BUF]
        call far dword [cs:imp_task]
        mov si, s_boot
        call put
        mov si, s_ss
        mov ax, ss
        call put
        mov si, s_bp
        mov ax, bp
        call put
        mov si, s_sslim
        mov ax, ss
        lsl ax, ax
        call put
        mov si, s_ds
        mov ax, ds
        call put
        mov si, s_mod
        mov ax, [bp+8]
        call put
        mov si, s_file
        mov ax, [bp+6]
        call put
        test byte [cs:boot_loads], 20h
        jz .logged
        mov es, [bp+8]
        mov bx, [es:28h]
        push word [es:bx+2]             ; the second module reference
        push cs
        push s_func
        call far dword [cs:imp_getproc]
        mov [bp-0Ch], ax
        mov si, s_proc
        mov ax, dx
        call put
        mov si, s_colon
        mov ax, [bp-0Ch]
        call put
.logged:
        lea si, [bp+BUF]
        call flush

        mov word [bp-8], 2              ; the segment
.alloc: mov es, [bp+8]
        mov bx, [es:22h]
        mov ax, [bp-8]
        dec ax
        mov cx, 10
        mul cx
        add bx, ax
        mov [bp-0Ah], bx
        mov ax, [es:bx+8]               ; the handle Windows gave it, if any
        mov [bp-10h], ax
        push word [es:bx+4]             ; its flags
        push 0                          ; no memory yet
        push 0
        call far dword [cs:10h]         ; MyAlloc
        mov [bp-0Ch], ax
        mov [bp-0Eh], dx
        mov es, [bp+8]
        mov bx, [bp-0Ah]
        mov [es:bx+8], dx               ; the handle, as size 0 gives it
        or word [es:bx+4], 2            ; allocated
        lea di, [bp+BUF]
        mov si, s_alloc
        mov ax, [bp-8]
        call put
        mov si, s_dxax
        mov ax, [bp-0Eh]
        call put
        mov si, s_colon
        mov ax, [bp-0Ch]
        call put
        mov es, [bp+8]
        mov bx, [bp-0Ah]
        mov si, s_before
        mov ax, [bp-10h]
        call put
        mov es, [bp+8]
        mov bx, [bp-0Ah]
        mov si, s_flags
        mov ax, [es:bx+4]
        call put
        mov es, [bp+8]
        mov bx, [bp-0Ah]
        mov si, s_size
        mov ax, [es:bx+6]
        call put
        lea si, [bp+BUF]
        call flush
        inc word [bp-8]
        cmp word [bp-8], 3
        jbe .alloc

        test byte [cs:boot_loads], 3
        jz .done
        push word [bp+8]                ; LoadAppSeg(hModule, hFile, 3)
        push word [bp+6]
        push 3
        push cs
        call near load_app_seg
        test byte [cs:boot_loads], 2
        jz .done
        push word [bp+8]                ; LoadAppSeg(hModule, hFile, 2)
        push word [bp+6]
        push 2
        push cs
        call near load_app_seg

; What BootApp returns, in DX until the registers are back: TRUE (1),
; or with bit 3 of boot_loads FALSE (0), or with bit 4 the handle of the
; automatic data segment.
.done:  mov dx, 1
        test byte [cs:boot_loads], 8
        jz .true
        xor dx, dx
.true:  test byte [cs:boot_loads], 10h
        jz .ret
        mov es, [bp+8]
        mov bx, [es:22h]
        mov ax, [es:0Eh]
        dec ax
        mov cx, 10
        push dx
        mul cx
        pop dx
        add bx, ax
        mov dx, [es:bx+8]
.ret:   add sp, 8Ah
        pop di
        pop si
        pop ds
        pop bp
        mov ax, dx
        retf 4

; LoadAppSeg(hModule, hFile, wSegment), Pascal: hModule at [bp+0Ah],
; hFile at [bp+8], the segment at [bp+6]. It gives the segment's block
; its minimum allocation (GlobalReAlloc), reads the segment from the
; file into it, puts the far pointers to entry_log and Yield at 2 and 6
; of segment 2, marks the segment loaded, logs, and returns its handle.
; With bit 2 of boot_loads, the automatic data segment's block takes
; the header's heap and stack as well.
load_app_seg:
        push bp
        mov bp, sp
        push ds
        push si
        push di
        sub sp, 8Ah
        mov es, [bp+0Ah]
        mov bx, [es:22h]
        mov ax, [bp+6]
        dec ax
        mov cx, 10
        mul cx
        add bx, ax
        mov [bp-8], bx                  ; the segment's entry
        mov cx, [es:bx+6]               ; the size: its minimum allocation,
        test byte [cs:boot_loads], 4    ; and with bit 2 set, for the
        jz .sized                       ; automatic data segment, the heap
        mov ax, [bp+6]                  ; and the stack the header asks for
        cmp ax, [es:0Eh]
        jne .sized
        add cx, [es:10h]
        add cx, [es:12h]
.sized: push word [es:bx+8]             ; GlobalReAlloc(handle, size, 0)
        push 0
        push cx
        push 0
        call far dword [cs:imp_realloc]
        mov [bp-0Ah], ax                ; the handle
        push ax
        call far dword [cs:imp_lock]
        mov [bp-0Ch], dx                ; its selector
        mov [bp-0Eh], dx                ; where to read it: a data selector
        mov es, [bp+0Ah]
        mov bx, [bp-8]
        test word [es:bx+4], 1
        jnz .data
        push 0
        call far dword [cs:imp_allocsel]
        push word [bp-0Ch]
        push ax
        call far dword [cs:imp_presto]
        mov [bp-0Eh], ax
.data:  mov es, [bp+0Ah]
        mov bx, [bp-8]
        mov ax, [es:bx]                 ; the sector
        xor dx, dx
        mov cx, [es:32h]                ; the alignment shift
        jcxz .seek
.shift: shl ax, 1
        rcl dx, 1
        loop .shift
.seek:  push word [bp+8]
        push dx
        push ax
        push 0
        call far dword [cs:imp_seek]
        mov es, [bp+0Ah]
        mov bx, [bp-8]
        push word [bp+8]
        push word [bp-0Eh]
        push 0
        push word [es:bx+2]
        call far dword [cs:imp_read]
        mov [bp-10h], ax
        cmp word [bp+6], 2
        jne .patched
        mov es, [bp-0Eh]
        mov word [es:2], log_stub
        mov [es:4], cs
        mov ax, [cs:imp_yield]
        mov [es:6], ax
        mov ax, [cs:imp_yield+2]
        mov [es:8], ax
.patched:
        mov ax, [bp-0Eh]
        cmp ax, [bp-0Ch]
        je .aliasfree
        push ax
        call far dword [cs:imp_freesel]
.aliasfree:
        push word [bp-0Ah]
        call far dword [cs:imp_unlock]
        mov es, [bp+0Ah]
        mov bx, [bp-8]
        or word [es:bx+4], 4            ; loaded

        lea di, [bp+BUF]
        mov si, s_load
        mov ax, [bp+6]
        call put
        mov si, s_file
        mov ax, [bp+8]
        call put
        call far dword [cs:imp_task]
        mov si, s_task
        call put
        mov si, s_ss
        mov ax, ss
        call put
        mov si, s_bp
        mov ax, bp
        call put
        mov si, s_handle
        mov ax, [bp-0Ah]
        call put
        mov si, s_sel
        mov ax, [bp-0Ch]
        call put
        mov si, s_lim
        mov ax, [bp-0Ch]
        lsl ax, ax
        call put
        mov si, s_read
        mov ax, [bp-10h]
        call put
        lea si, [bp+BUF]
        call flush

        mov ax, [bp-0Ah]
        add sp, 8Ah
        pop di
        pop si
        pop ds
        pop bp
        retf 6

; Called by segment 2 at its entry point with the registers Windows gave
; it, except SP, which segment 2 saved at DS:12h with the limit of SS at
; DS:14h. Logs them and returns with all of them as they were.
entry_log:
        push bp
        mov bp, sp
        push ds                         ; bp-2
        push si                         ; bp-4
        push di                         ; bp-6
        push ax                         ; bp-8
        push bx                         ; bp-0Ah
        push cx                         ; bp-0Ch
        push dx                         ; bp-0Eh
        push es                         ; bp-10h
        sub sp, 80h
        lea di, [bp+BUF]
        call far dword [cs:imp_task]
        mov si, s_entry
        call put
        call far dword [cs:imp_pdb]
        mov si, s_pdb
        call put
        mov si, s_cs
        mov ax, [bp+4]
        call put
        mov si, s_ax
        mov ax, [bp-8]
        call put
        mov si, s_bx
        mov ax, [bp-0Ah]
        call put
        mov si, s_cx
        mov ax, [bp-0Ch]
        call put
        mov si, s_dx
        mov ax, [bp-0Eh]
        call put
        mov si, s_si
        mov ax, [bp-4]
        call put
        mov si, s_di
        mov ax, [bp-6]
        call put
        mov si, s_bp
        mov ax, [bp]
        call put
        lea si, [bp+BUF]
        call flush

        lea di, [bp+BUF]
        mov ds, [bp-2]
        mov si, s_entry2
        mov ax, [12h]
        call put
        mov si, s_sslim
        mov ax, [14h]
        call put
        mov si, s_ss
        mov ax, ss
        call put
        mov si, s_ds
        mov ax, [bp-2]
        call put
        mov si, s_dslim
        mov ax, [bp-2]
        lsl ax, ax
        call put
        mov si, s_es
        mov ax, [bp-10h]
        call put
        mov si, s_data
        mov ds, [bp-2]
        mov ax, [0]
        call put
        lea si, [bp+BUF]
        call flush

        add sp, 80h
        pop es
        pop dx
        pop cx
        pop bx
        pop ax
        pop di
        pop si
        pop ds
        pop bp
        retf
