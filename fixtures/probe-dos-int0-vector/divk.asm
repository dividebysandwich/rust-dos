; DIVK.COM: what DOS does as it ends a program for a divide overflow.
; Without an argument it starts itself as a child (DIVK k) with the
; standard output in a file. The child hooks INT 23h, sets a block aside,
; writes to a file that it leaves open, and divides by zero. Then it makes
; a PSP with INT 21h AH=55h, whose terminate address is in its own code,
; and divides by zero as that process. It appends what it finds to
; C:\PRB\DIVK.TXT. The cursor is at row 10, column 5 as the child starts.
; With the argument 0 (DIVK 0) the cursor is at column 0 and the standard
; error is in the file too. Built with FASM.
        org     100h
        cmp     byte [82h], 'k'
        je      child
        cmp     byte [82h], '0'
        jne     .args
        mov     [column], 0
.args:  mov     sp, stack_end
        mov     bx, (stack_end + 15) / 16
        mov     ah, 4Ah
        int     21h
        mov     ax, cs
        mov     [block + 4], ax
        mov     [block + 8], ax
        mov     [block + 12], ax
        call    largest
        mov     [free], bx
        call    vec23
        mov     [old23], bx
        mov     [old23 + 2], es
        push    cs
        pop     es
        xor     ax, ax
        mov     ds, ax
        mov     [4F0h], al
        push    cs
        pop     ds
        mov     dx, n_out               ; the standard output to a file
        xor     cx, cx
        mov     ah, 3Ch
        int     21h
        mov     [hout], ax
        mov     bx, 1
        mov     ah, 45h
        int     21h
        mov     [hold], ax
        mov     bx, [hout]
        mov     cx, 1
        mov     ah, 46h
        int     21h
        cmp     [column], 0
        jne     .out
        mov     bx, 2
        mov     ah, 45h
        int     21h
        mov     [hold2], ax
        mov     bx, [hout]
        mov     cx, 2
        mov     ah, 46h
        int     21h
.out:
        mov     ax, 3
        int     10h
        mov     dh, 0Ah
        mov     dl, [column]
        xor     bx, bx
        mov     ah, 2
        int     10h
        mov     dx, n_self
        mov     bx, block
        mov     ax, 4B00h
        int     21h
        push    cs
        pop     ds
        push    cs
        pop     es
        pushf
        pop     [flags]
        mov     [r_ax], ax
        mov     ah, 3
        xor     bx, bx
        int     10h
        mov     [cursor], dx
        mov     bx, [hold]
        mov     cx, 1
        mov     ah, 46h
        int     21h
        cmp     [column], 0
        jne     .back
        mov     bx, [hold2]
        mov     cx, 2
        mov     ah, 46h
        int     21h
.back:  mov     bx, [hout]
        mov     ah, 3Eh
        int     21h

        cmp     [column], 0
        jne     .log
        mov     dx, t_zero
        call    say
.log:   mov     dx, t_exec
        call    say
        mov     ax, [r_ax]
        call    hex
        mov     dx, t_carry
        call    say
        mov     ax, [flags]
        and     ax, 1
        call    hex
        mov     dx, t_4d
        call    say
        mov     ah, 4Dh
        int     21h
        call    hex
        mov     dx, t_23
        call    say
        xor     ax, ax
        mov     es, ax
        mov     al, [es:4F0h]
        call    hex
        mov     dx, t_vec
        call    say
        call    vec23
        mov     ax, es
        cmp     bx, [old23]
        mov     dx, t_no
        jne     .v
        cmp     ax, [old23 + 2]
        jne     .v
        mov     dx, t_yes
.v:     call    say
        push    cs
        pop     es
        mov     dx, t_mem
        call    say
        call    largest
        cmp     bx, [free]
        call    yesno
        mov     dx, t_file
        call    say
        mov     dx, n_tmp
        call    size
        call    hex
        mov     dx, t_msg
        call    say
        mov     dx, n_out
        call    size
        call    hex
        mov     dx, t_row
        call    say
        mov     ax, 0B800h
        mov     es, ax
        xor     di, di
        cld
.cell:  mov     si, msg
        mov     bx, di
.char:  lodsb
        or      al, al
        jz      .found
        cmp     al, [es:bx]
        lea     bx, [bx + 2]
        je      .char
        inc     di
        inc     di
        cmp     di, 4000
        jb      .cell
.found: mov     ax, di
        shr     ax, 1
        mov     bl, 80
        div     bl
        xchg    al, ah
        push    cs
        pop     es
        call    hex
        mov     dx, t_cur
        call    say
        mov     ax, [cursor]
        call    hex

        mov     ah, 51h                 ; the PSP it makes
        int     21h
        mov     [self], bx
        mov     dx, cs
        add     dx, (made + 15) / 16
        mov     [new], dx
        mov     si, [2]
        mov     ah, 55h
        int     21h
        mov     es, [new]
        mov     word [es:0Ah], back
        mov     [es:0Ch], cs
        mov     bx, [new]
        mov     ah, 50h
        int     21h
        xor     cx, cx
        div     cx
        mov     dx, t_on
        call    say
back:   cli
        mov     ax, cs
        mov     ds, ax
        mov     es, ax
        mov     ss, ax
        mov     sp, stack_end
        sti
        mov     dx, t_back
        call    say
        mov     ah, 51h
        int     21h
        cmp     bx, [self]
        call    yesno
        mov     dx, t_4d
        call    say
        mov     ah, 4Dh
        int     21h
        call    hex
        mov     dx, t_crlf
        call    say
        mov     ax, 4C00h
        int     21h

child:  mov     sp, stack_end
        mov     bx, (stack_end + 15) / 16
        mov     ah, 4Ah
        int     21h
        mov     bx, 100h
        mov     ah, 48h
        int     21h
        mov     dx, hook
        mov     ax, 2523h
        int     21h
        mov     dx, n_tmp
        xor     cx, cx
        mov     ah, 3Ch
        int     21h
        mov     bx, ax
        mov     dx, n_tmp
        mov     cx, 5
        mov     ah, 40h
        int     21h
        xor     cx, cx
        div     cx
        int     20h

hook:   push    ds
        push    ax
        xor     ax, ax
        mov     ds, ax
        inc     byte [4F0h]
        pop     ax
        pop     ds
        iret

largest:
        mov     bx, 0FFFFh
        mov     ah, 48h
        int     21h
        ret
vec23:  mov     ax, 3523h
        int     21h
        ret
; AX: the size of the file DX names, whose start it reads to buf.
size:   mov     ax, 3D00h
        int     21h
        mov     bx, ax
        mov     dx, buf
        mov     cx, 64
        mov     ah, 3Fh
        int     21h
        push    ax
        mov     ah, 3Eh
        int     21h
        pop     ax
        ret
yesno:  mov     dx, t_yes
        je      say
        mov     dx, t_no
; Appends the text at DX, which ends with a zero, to the log.
say:    push    ax
        push    bx
        push    cx
        push    dx
        push    si
        mov     si, dx
.len:   lodsb
        or      al, al
        jnz     .len
        sub     si, dx
        dec     si
        push    dx
        mov     dx, n_log
        mov     ax, 3D01h
        int     21h
        jnc     .open
        xor     cx, cx
        mov     ah, 3Ch
        int     21h
.open:  mov     bx, ax
        xor     cx, cx
        xor     dx, dx
        mov     ax, 4202h
        int     21h
        pop     dx
        mov     cx, si
        mov     ah, 40h
        int     21h
        mov     ah, 3Eh
        int     21h
        pop     si
        pop     dx
        pop     cx
        pop     bx
        pop     ax
        ret
hex:    mov     di, digits
        mov     cx, 4
        push    cs
        pop     es
        cld
.one:   rol     ax, 4
        push    ax
        and     al, 0Fh
        add     al, '0'
        cmp     al, '9'
        jbe     .put
        add     al, 7
.put:   stosb
        pop     ax
        loop    .one
        mov     dx, digits
        jmp     say

n_self  db      'C:\PRB\DIVK.COM', 0
n_log   db      'C:\PRB\DIVK.TXT', 0
n_out   db      'C:\PRB\DIVK.OUT', 0
n_tmp   db      'C:\PRB\DIVK.TMP', 0
t_zero  db      'the cursor at column 0, the standard error in the file too:'
        db      13, 10, 0
t_exec  db      'a child divides by zero: AX after EXEC ', 0
t_carry db      13, 10, '  carry ', 0
t_4d    db      13, 10, '  AH=4Dh gives ', 0
t_23    db      13, 10, '  its INT 23h handler ran, times: ', 0
t_vec   db      13, 10, '  INT 23h is as before: ', 0
t_mem   db      13, 10, '  the largest free block is as before: ', 0
t_file  db      13, 10, '  bytes in the file it left open (5 written): ', 0
t_msg   db      13, 10, '  bytes on its redirected standard output: ', 0
t_row   db      13, 10, '  "Divide overflow" is on the screen at row, column ', 0
t_cur   db      13, 10, '  the cursor is then at ', 0
t_on    db      13, 10, 'the made process went on', 0
t_back  db      13, 10, 'a made PSP divides by zero: back in the maker'
        db      13, 10, '  the maker is the current process: ', 0
t_crlf  db      13, 10, 0
t_yes   db      'yes', 0
t_no    db      'no', 0
msg     db      'Divide overflow', 0
column  db      5
digits  db      '0000', 0
tail    db      2, ' k', 13
fcb     db      10h dup 0
block   dw      0, tail, 0, fcb, 0, fcb, 0
free    dw      ?
old23   dw      ?, ?
hout    dw      ?
hold    dw      ?
hold2   dw      ?
flags   dw      ?
r_ax    dw      ?
cursor  dw      ?
self    dw      ?
new     dw      ?
buf     rb      64
made:   rb      120h
        rb      300h
stack_end:
