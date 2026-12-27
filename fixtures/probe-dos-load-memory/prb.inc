; The probe's one program, assembled as PRB.COM (prbcom.asm) and as
; PRBX.EXE (prbexe.asm). The first letter of its command tail says what it
; does, the second one names the run in the log, C:\PRB\PRB.TXT:
;   r  stay resident: keep a copy of the memory from 0500h to the first
;      MCB, compared and taken on INT 60h, and at the first prompt compare
;      and log the vectors
;   s  compare that memory with the copy, log the vectors and the marks,
;      run INT 3, INT 1 and INT 4, write the marks and take a new copy
;   v  as s, and leave INT 1, INT 3 and INT 4 on a handler of its own
;   p  as s, then start PRB.COM and PRBX.EXE, a program that isn't there
;      and one that is too big, as children, and compare after each
;   b  as s, then start BAD.EXE, whose header is longer than its file
;   d  log "done"
; The log says which paragraphs changed, and nothing about what they hold.

MARK_LOW  = 0060h       ; 0600h, after the BIOS's data, before IO.SYS
MARK_FREE = 8000h       ; in memory that no resident program has
RANGES    = 12          ; how many ranges of paragraphs the log gives

start:  cli
        mov     ax, cs
        mov     ss, ax
        mov     sp, stack_end
        sti
        cld
        mov     [cs:psp], ds
        mov     si, 81h
.space: lodsb
        cmp     al, ' '
        je      .space
        mov     [cs:mode], al
        lodsb
        mov     [cs:run_name], al
        push    cs
        pop     ds
        push    cs
        pop     es
        cmp     [mode], 'd'
        jne     not_done
        mov     si, t_done
        call    text
        call    flush
        jmp     quit
not_done:
        cmp     [mode], 'r'
        je      resident

; The comparison comes before the first call of DOS's.
        mov     di, result
        mov     ah, 1
        int     60h
        call    header
        call    differences
        call    vectors
        mov     si, t_low
        mov     ax, MARK_LOW
        call    mark
        mov     si, t_free
        mov     ax, MARK_FREE
        call    mark
        call    run_ints
        mov     ax, MARK_LOW
        call    write_mark
        mov     ax, MARK_FREE
        call    write_mark
        cmp     [mode], 'p'
        je      parent
        cmp     [mode], 'b'
        je      bad
        cmp     [mode], 'v'
        jne     last
        mov     dx, handler
        mov     ax, 2501h
        int     21h
        mov     ax, 2503h
        int     21h
        mov     ax, 2504h
        int     21h
        mov     si, t_taken
        call    text
        call    vectors
last:   call    flush
        xor     ah, ah
        int     60h
quit:   mov     ax, 4C00h
        int     21h

handler:
        iret

; Start the children, each after a new copy.
parent: call    shrink
        mov     dx, n_com
        mov     bx, t_child6
        call    child
        mov     dx, n_exe
        mov     bx, t_child7
        call    child
        mov     dx, n_none
        mov     bx, t_child7
        call    child
        mov     dx, n_big
        mov     bx, t_child7
        call    child
        jmp     last
bad:    call    shrink
        mov     dx, n_bad
        mov     bx, t_child7
        call    child
        jmp     last

; Give back the memory after the program.
shrink: mov     ax, cs
        add     ax, (prog_end - start + BASE + 15) / 16
        mov     bx, ax
        mov     es, [psp]
        sub     bx, [psp]
        mov     ah, 4Ah
        int     21h
        push    cs
        pop     es
        ret

; EXEC the program at DX with the command tail at BX, then compare.
child:  push    dx
        call    flush
        pop     dx
        mov     [block.tail], bx
        mov     [block.tail + 2], cs
        mov     [block.fcb1], 5Ch
        mov     [block.fcb2], 6Ch
        mov     ax, [psp]
        mov     [block.fcb1 + 2], ax
        mov     [block.fcb2 + 2], ax
        push    dx
        xor     ah, ah
        int     60h
        mov     bx, block
        mov     ax, 4B00h
        int     21h
        push    cs
        pop     ds
        push    cs
        pop     es
        jc      .no
        xor     ax, ax
.no:    mov     [error], ax
        mov     di, result
        mov     ah, 1
        int     60h
        mov     si, t_after
        call    text
        pop     si
        call    text
        mov     si, t_error
        call    text
        mov     ax, [error]
        call    decimal
        call    newline
        call    differences
        call    vectors
        ret

; "run 2, EXE at the start"
header: mov     si, t_run
        call    text
        mov     al, [run_name]
        call    letter
        mov     si, t_kind
        jmp     text

; What INT 60h's comparison found, in `result`.
differences:
        mov     si, t_changed
        call    text
        mov     ax, [result]
        call    decimal
        mov     si, t_zeroed
        call    text
        mov     ax, [result + 2]
        call    decimal
        mov     si, t_of
        call    text
        mov     ax, [result + 6]
        call    decimal
        call    newline
        mov     cx, [result + 4]
        jcxz    .end
        mov     si, t_where
        call    text
        mov     bx, result + 8
.next:  mov     al, ' '
        call    letter
        mov     ax, [bx]
        call    hex
        mov     al, '-'
        call    letter
        mov     ax, [bx + 2]
        call    hex
        add     bx, 4
        loop    .next
        call    newline
.end:   ret

; Where INT 1, 3 and 4 point, and whether an IRET is there.
vectors:
        mov     bx, 1
        call    vector
        mov     bx, 3
        call    vector
        mov     bx, 4
vector: mov     si, t_int
        call    text
        mov     al, bl
        add     al, '0'
        call    letter
        mov     al, ' '
        call    letter
        shl     bx, 2
        push    es
        xor     ax, ax
        mov     es, ax
        les     di, [es:bx]
        mov     bh, [es:di]
        mov     ax, es
        pop     es
        call    hex
        mov     al, ':'
        call    letter
        mov     ax, di
        call    hex
        mov     al, bh
        mov     si, t_iret
        cmp     al, 0CFh
        je      text
        mov     [no_iret], 1
        mov     si, t_zero
        or      al, al
        jz      text
        mov     si, t_other
        jmp     text

; INT 3, INT 1 and INT 4, if each has an IRET.
run_ints:
        mov     si, t_notrun
        cmp     [no_iret], 0
        jne     text
        mov     bp, sp
        int3
        db      0CDh, 1
        db      0CDh, 4
        cmp     bp, sp
        mov     si, t_back
        je      text
        mov     si, t_stack
        jmp     text

; Whether the mark at segment AX is still there.
mark:   push    ax
        call    text
        pop     ax
        push    es
        mov     es, ax
        xor     di, di
        mov     si, mark_text
        mov     cx, 8
        repe    cmpsw
        mov     si, t_kept
        je      .say
        mov     ax, [es:0]
        or      ax, [es:4]
        or      ax, [es:8]
        or      ax, [es:14]
        mov     si, t_zeros
        jz      .say
        mov     si, t_different
.say:   pop     es
        jmp     text

write_mark:
        push    es
        mov     es, ax
        xor     di, di
        mov     si, mark_text
        mov     cx, 8
        rep     movsw
        pop     es
        ret

; ---- The resident part. ----
resident:
        mov     ah, 52h
        int     21h
        mov     ax, [es:bx - 2]
        push    cs
        pop     es
        sub     ax, 50h
        mov     [paras], ax
        mov     bx, cs
        add     bx, (prog_end - start + BASE + 15) / 16
        mov     [copy], bx
        call    header
        mov     si, t_first
        call    text
        mov     ax, [paras]
        call    decimal
        call    newline
        call    vectors
        call    flush
        mov     ax, 3521h
        int     21h
        mov     [old21], bx
        mov     [old21 + 2], es
        mov     ax, 3516h
        int     21h
        mov     [old16], bx
        mov     [old16 + 2], es
        push    cs
        pop     es
        mov     dx, int60
        mov     ax, 2560h
        int     21h
        mov     dx, int21
        mov     ax, 2521h
        int     21h
        mov     dx, int16_
        mov     ax, 2516h
        int     21h
        mov     ax, MARK_LOW
        call    write_mark
        mov     ax, MARK_FREE
        call    write_mark
        xor     ah, ah
        int     60h
        mov     dx, [copy]
        add     dx, [paras]
        sub     dx, [psp]
        mov     ax, 3100h
        int     21h

; AH=0: copy the memory. AH=1: compare it with the copy, and leave at
; ES:DI how many paragraphs differ, how many of these are all zero now,
; how many ranges follow, how many paragraphs there are, and the ranges.
int60:  pusha
        push    ds
        push    es
        cld
        or      ah, ah
        jnz     .compare
        mov     ax, 50h
        mov     bx, [cs:copy]
        mov     cx, [cs:paras]
.copy:  mov     ds, ax
        mov     es, bx
        xor     si, si
        xor     di, di
        mov     dx, cx
        mov     cx, 8
        rep     movsw
        mov     cx, dx
        inc     ax
        inc     bx
        loop    .copy
        jmp     .end
.compare:
        mov     [cs:out_at], di
        mov     [cs:out_at + 2], es
        mov     [cs:changed], 0
        mov     [cs:zeroed], 0
        mov     [cs:ranges], 0
        mov     [cs:open], 0
        mov     ax, 50h
        mov     bx, [cs:copy]
        mov     cx, [cs:paras]
.next:  mov     ds, ax
        mov     es, bx
        xor     si, si
        xor     di, di
        mov     dx, cx
        mov     cx, 8
        repe    cmpsw
        mov     cx, dx
        je      .same
        inc     [cs:changed]
        push    ax
        mov     ax, [0]
        or      ax, [2]
        or      ax, [4]
        or      ax, [6]
        or      ax, [8]
        or      ax, [10]
        or      ax, [12]
        or      ax, [14]
        pop     ax
        jnz     .not_zero
        inc     [cs:zeroed]
.not_zero:
        cmp     [cs:open], 0
        jne     .go_on
        mov     [cs:open], ax
        jmp     .go_on
.same:  call    .close
.go_on: inc     ax
        inc     bx
        loop    .next
        call    .close
        les     di, dword [cs:out_at]
        mov     ax, [cs:changed]
        stosw
        mov     ax, [cs:zeroed]
        stosw
        mov     ax, [cs:ranges]
        stosw
        mov     ax, [cs:paras]
        stosw
.end:   pop     es
        pop     ds
        popa
        iret
; End the open range before paragraph AX.
.close: cmp     [cs:open], 0
        je      .none
        cmp     [cs:ranges], RANGES
        jae     .drop
        push    es
        push    di
        les     di, dword [cs:out_at]
        mov     si, [cs:ranges]
        shl     si, 2
        add     di, si
        mov     si, [cs:open]
        mov     [es:di + 8], si
        mov     [es:di + 10], ax
        dec     word [es:di + 10]
        inc     [cs:ranges]
        pop     di
        pop     es
.drop:  mov     [cs:open], 0
.none:  ret

; The first line that the prompt asks for: MS-DOS's COMMAND.COM with
; INT 21h AH=0Ah, rust-dos's with INT 16h AH=10h.
int21:  cmp     ah, 0Ah
        jne     .old
        call    prompt
.old:   jmp     dword [cs:old21]
int16_: cmp     ah, 10h
        jne     .old
        call    prompt
.old:   jmp     dword [cs:old16]

prompt: cmp     [cs:asked], 0
        jne     .end
        mov     [cs:asked], 1
        mov     [cs:old_sp], sp
        mov     [cs:old_ss], ss
        push    cs
        pop     ss
        mov     sp, stack_end
        pusha
        push    ds
        push    es
        push    cs
        pop     ds
        push    cs
        pop     es
        cld
        sti
        mov     di, result
        mov     ah, 1
        int     60h
        mov     si, t_prompt
        call    text
        call    differences
        call    vectors
        mov     si, t_low
        mov     ax, MARK_LOW
        call    mark
        mov     si, t_done
        call    text
        call    flush
        pop     es
        pop     ds
        popa
        mov     ss, [cs:old_ss]
        mov     sp, [cs:old_sp]
.end:   ret

; ---- The log. ----
text:   lodsb
        or      al, al
        jz      text_end
        call    letter
        jmp     text
text_end:
        ret
letter: push    di
        mov     di, [line_at]
        stosb
        mov     [line_at], di
        pop     di
        ret
newline:
        mov     al, 13
        call    letter
        mov     al, 10
        jmp     letter
hex:    push    cx
        mov     cx, 4
.digit: rol     ax, 4
        push    ax
        and     al, 0Fh
        add     al, '0'
        cmp     al, '9'
        jbe     .put
        add     al, 7
.put:   call    letter
        pop     ax
        loop    .digit
        pop     cx
        ret
decimal:
        push    bx
        push    cx
        push    dx
        mov     bx, 10
        xor     cx, cx
.div:   xor     dx, dx
        div     bx
        push    dx
        inc     cx
        or      ax, ax
        jnz     .div
.out:   pop     ax
        add     al, '0'
        call    letter
        loop    .out
        pop     dx
        pop     cx
        pop     bx
        ret
; Add the text to the log file and close it.
flush:  pusha
        mov     dx, n_log
        mov     ax, 3D02h
        int     21h
        jnc     .open
        mov     dx, n_log
        xor     cx, cx
        mov     ah, 3Ch
        int     21h
.open:  mov     bx, ax
        mov     ax, 4202h
        xor     cx, cx
        xor     dx, dx
        int     21h
        mov     dx, lines
        mov     cx, [line_at]
        sub     cx, dx
        mov     ah, 40h
        int     21h
        mov     ah, 3Eh
        int     21h
        mov     [line_at], lines
        popa
        ret

n_log   db      'C:\PRB\PRB.TXT', 0
n_com   db      'C:\PRB\PRB.COM', 0
n_exe   db      'C:\PRB\PRBX.EXE', 0
n_none  db      'C:\PRB\NONE.EXE', 0
n_big   db      'C:\PRB\BIG.EXE', 0
n_bad   db      'C:\PRB\BAD.EXE', 0
t_child6 db     3, ' s6', 13
t_child7 db     3, ' s7', 13
t_run   db      'run ', 0
t_first db      '  paragraphs from 0500h to the first MCB: ', 0
t_changed db    '  paragraphs changed: ', 0
t_zeroed db     ', now zero: ', 0
t_of    db      ', of ', 0
t_where db      '  where:', 0
t_int   db      '  INT ', 0
t_iret  db      ', an IRET', 13, 10, 0
t_zero  db      ', no IRET, 00h', 13, 10, 0
t_other db      ', no IRET', 13, 10, 0
t_notrun db     '  INT 3, 1 and 4 not run', 13, 10, 0
t_back  db      '  INT 3, 1 and 4 came back', 13, 10, 0
t_stack db      '  INT 3, 1 and 4 left the stack different', 13, 10, 0
t_low   db      '  mark at 0600h', 0
t_free  db      '  mark in free memory', 0
t_kept  db      ': kept', 13, 10, 0
t_zeros db      ': zeros', 13, 10, 0
t_different db  ': other data', 13, 10, 0
t_taken db      '  after taking the vectors', 13, 10, 0
t_after db      '  after EXEC of ', 0
t_error db      ', error ', 0
t_prompt db     'the prompt', 13, 10, 0
t_done  db      'done', 13, 10, 0
mark_text db    'rust-dos probe 1'

t_kind:
if EXE
        db      ', EXE', 13, 10, 0
else
        db      ', COM', 13, 10, 0
end if
block:          dw 0
.tail           dw 0, 0
.fcb1           dw 0, 0
.fcb2           dw 0, 0
line_at dw      lines
no_iret db      0
asked   db      0

mode    rb      1
run_name rb     1
psp     rw      1
error   rw      1
paras   rw      1
copy    rw      1
old21   rw      2
old16   rw      2
old_ss  rw      1
old_sp  rw      1
out_at  rw      2
changed rw      1
zeroed  rw      1
ranges  rw      1
open    rw      1
result  rw      4 + 2 * RANGES
lines   rb      4096
        rb      1024
stack_end:
prog_end:
