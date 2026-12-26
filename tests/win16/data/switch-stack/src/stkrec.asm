; The recorder of STKPRB (issue 2520): what SwitchStackTo and
; SwitchStackBack change on Windows 98. ../PLAN.md describes the cases.
;
; RUNCASE runs one case: snapshot 0, SwitchStackTo, snapshot 1, the case's
; own steps, snapshot 2, SwitchStackBack, snapshot 3. A control goes
; through the same code without the arguments and the two calls.
;
; A snapshot is taken with MOV, LEA, LOOP and JMP, which leave the flags
; alone, and without the stack. Only its last step uses the stack, to read
; the flags: one PUSHF and one POP. It then puts back the word below SP
; that PUSHF wrote. FS is the recorder's own segment, so FS isn't recorded.
;
; It writes only to its own data, the snapshots, its own stack and its own
; block. It reads no code but the word rec_sel below, which is its own.

        .386p

        extrn SWITCHSTACKTO:far
        extrn SWITCHSTACKBACK:far

FILL    equ 300h                ; bytes of the old stack filled below SP
ROOM    equ 0C00h               ; bytes that must be free below SP
MOST    equ 2000h               ; most bytes above SP to record

V_FAR     equ 1                 ; the frame of a far Windows function
V_OUTSIDE equ 2                 ; BP outside any frame
V_WRITE   equ 4                 ; writes while switched

; The same layout as `struct rec` in stkprb.c, up to the line that says so.
PROBE_DATA segment para public use16 'FAR_DATA'
rec_base  label word
blk_sel   dw 0                  ; set by the C code
blk_words dw 0
arg_ptr   dw 0
arg_top   dw 0
variant   dw 0
with_calls dw 0
snap0     dw 0                  ; the four snapshots' selectors
snap1     dw 0
snap2     dw 0
snap3     dw 0
status    dw 0                  ; results: 0 done, 1 no room (nothing ran)
old_sel   dw 0
stk_top   dw 0                  ; SS:0Ah and SS:0Eh, read before anything
stk_bot   dw 0
win_lo    dw 0                  ; the old stack's recorded part
win_words dw 0
case_sp   dw 0
case_bp   dw 0
read0_ok  dw 0                  ; BP-6 to BP+10 through SS, before...
read0     dw 9 dup (0)
read1_ok  dw 0                  ; ...and while switched
read1     dw 9 dup (0)
write_ok  dw 0
; The end of what stkprb.c knows.
save_sp   dw 0                  ; LSS reads these two together
save_ss   dw 0
pad_at    dw 0
go1       dw 0
go2       dw 0
ret_off   dw 0
cur       dw 0
tmp       dw 0
r_ax      dw 0                  ; the registers, in the snapshot's order
r_bx      dw 0
r_cx      dw 0
r_dx      dw 0
r_si      dw 0
r_di      dw 0
r_bp      dw 0
r_sp      dw 0
r_fl      dw 0
r_cs      dw 0
r_ds      dw 0
r_es      dw 0
r_ss      dw 0
r_gs      dw 0
r_none    dw 2 dup (0)
PROBE_DATA ends

; Takes a snapshot into the one whose selector is at `where`.
SNAP    macro where
        local back
        mov     fs, word ptr cs:rec_sel
        mov     word ptr fs:ret_off, offset back
        mov     word ptr fs:cur, offset where
        jmp     capture
back:
        endm

PROBE_TEXT segment para public use16 'CODE'
        assume cs:PROBE_TEXT, ds:nothing, es:nothing, ss:nothing
        assume fs:nothing, gs:nothing

rec_sel dw seg rec_base         ; filled in by the loader

; struct rec __far * __far __pascal GETREC(void)
        public GETREC
GETREC  label far
        mov     dx, word ptr cs:rec_sel
        mov     ax, offset rec_base
        retf

; The snapshot: 16 words of registers, the old segment's first 16 bytes,
; the old stack's recorded part and the whole block, in that order.
capture:
        mov     word ptr fs:r_ax, ax
        mov     word ptr fs:r_bx, bx
        mov     word ptr fs:r_cx, cx
        mov     word ptr fs:r_dx, dx
        mov     word ptr fs:r_si, si
        mov     word ptr fs:r_di, di
        mov     word ptr fs:r_bp, bp
        mov     word ptr fs:r_sp, sp
        mov     word ptr fs:r_cs, cs
        mov     word ptr fs:r_ds, ds
        mov     word ptr fs:r_es, es
        mov     word ptr fs:r_ss, ss
        mov     word ptr fs:r_gs, gs

        mov     bx, word ptr fs:cur
        mov     es, word ptr fs:[bx]
        mov     di, 20h

        mov     ds, word ptr fs:old_sel
        mov     si, 0
        mov     cx, 8
cap1:   mov     ax, word ptr ds:[si]
        mov     word ptr es:[di], ax
        lea     si, [si+2]
        lea     di, [di+2]
        loop    cap1

        mov     si, word ptr fs:win_lo
        mov     cx, word ptr fs:win_words
cap2:   mov     ax, word ptr ds:[si]
        mov     word ptr es:[di], ax
        lea     si, [si+2]
        lea     di, [di+2]
        loop    cap2

        mov     ds, word ptr fs:blk_sel
        mov     si, 0
        mov     cx, word ptr fs:blk_words
cap3:   mov     ax, word ptr ds:[si]
        mov     word ptr es:[di], ax
        lea     si, [si+2]
        lea     di, [di+2]
        loop    cap3

        ; The flags. None of the instructions above changed them.
        mov     bx, sp
        mov     ax, word ptr ss:[bx-2]
        mov     word ptr fs:tmp, ax
        pushf
        pop     ax
        mov     word ptr fs:r_fl, ax
        mov     ax, word ptr fs:tmp
        mov     word ptr ss:[bx-2], ax

        mov     bx, offset r_ax
        mov     di, 0
        mov     cx, 16
cap4:   mov     ax, word ptr fs:[bx]
        mov     word ptr es:[di], ax
        lea     bx, [bx+2]
        lea     di, [di+2]
        loop    cap4

        mov     ds, word ptr fs:r_ds
        mov     es, word ptr fs:r_es
        mov     ax, word ptr fs:r_ax
        mov     bx, word ptr fs:r_bx
        mov     cx, word ptr fs:r_cx
        mov     dx, word ptr fs:r_dx
        mov     si, word ptr fs:r_si
        mov     di, word ptr fs:r_di
        jmp     word ptr fs:ret_off

; Reads the nine words from BP-6 to BP+10 through SS to FS:DI, and puts 1
; in FS:BX. It reads only if SS is the block or the old segment, and the
; words are inside it. Otherwise, it changes neither. It's jumped to, and
; jumps back to ret_off. It changes AX, CX, SI, DI and the flags.
read_bp:
        mov     ax, ss
        mov     cx, ax
        xor     cx, word ptr fs:blk_sel
        test    cx, 0FFFCh
        jz      rd_ours
        mov     cx, ax
        xor     cx, word ptr fs:old_sel
        test    cx, 0FFFCh
        jnz     rd_end
rd_ours:
        cmp     bp, 6
        jb      rd_end
        mov     cx, 0
        lsl     cx, ax
        jnz     rd_end
        mov     si, bp
        add     si, 11
        jc      rd_end
        cmp     si, cx
        ja      rd_end
        mov     word ptr fs:[bx], 1
        mov     si, bp
        sub     si, 6
        mov     cx, 9
rd_next:
        mov     ax, word ptr ss:[si]
        mov     word ptr fs:[di], ax
        add     si, 2
        add     di, 2
        loop    rd_next
rd_end:
        jmp     word ptr fs:ret_off

; void __far __pascal RUNCASE(void)
        public RUNCASE
RUNCASE label far
        push    bp
        push    si
        push    di
        push    ds
        cld
        mov     fs, word ptr cs:rec_sel
        mov     word ptr fs:save_sp, sp
        mov     word ptr fs:save_ss, ss
        mov     word ptr fs:old_sel, ss
        mov     word ptr fs:status, 1
        mov     word ptr fs:read0_ok, 0
        mov     word ptr fs:read1_ok, 0
        mov     word ptr fs:write_ok, 0

        ; The documented bounds of the task's own stack. Nothing runs
        ; unless they leave enough room.
        mov     ax, word ptr ss:[0Ah]
        mov     word ptr fs:stk_top, ax
        mov     bx, word ptr ss:[0Eh]
        mov     word ptr fs:stk_bot, bx
        mov     cx, sp
        sub     cx, ax
        jb      near_done
        cmp     cx, ROOM
        jb      near_done
        sub     bx, sp
        jbe     near_done
        cmp     bx, MOST
        jbe     room_ok
near_done:
        jmp     case_end
room_ok:
        mov     word ptr fs:status, 0

        ; 32 words above the frame, where an outside BP points.
        mov     cx, 32
        mov     ax, 0C0C0h
pad_next:
        push    ax
        inc     ax
        loop    pad_next
        mov     word ptr fs:pad_at, sp

        ; Three arguments and a far call, as a C caller makes it.
        push    0A1A1h
        push    0A2A2h
        push    0A3A3h
        push    cs
        call    near ptr frame_proc
        ; frame_proc doesn't return: it jumps to case_end.

case_end:
        lss     sp, dword ptr fs:save_sp
        cld
        mov     ax, 0
        mov     fs, ax
        pop     ds
        pop     di
        pop     si
        pop     bp
        retf

; Its frame, then the case. In a far Windows function's frame, the saved
; BP is odd, and DS is saved below it. Eight local words follow.
frame_proc:
        test    word ptr fs:variant, V_FAR
        jz      fr_plain
        inc     bp
        push    bp
        mov     bp, sp
        push    ds
        jmp     fr_locals
fr_plain:
        push    bp
        mov     bp, sp
fr_locals:
        mov     cx, 8
        mov     ax, 0D0D0h
loc_next:
        push    ax
        inc     ax
        loop    loc_next
        test    word ptr fs:variant, V_OUTSIDE
        jz      bp_set
        mov     bp, word ptr fs:pad_at
        add     bp, 20h
bp_set:
        mov     word ptr fs:case_sp, sp
        mov     word ptr fs:case_bp, bp

        ; The recorded part goes from FILL bytes below SP to the bottom
        ; of the stack. The FILL bytes get a known pattern first.
        mov     bx, sp
        sub     bx, FILL
        mov     word ptr fs:win_lo, bx
        mov     ax, word ptr fs:stk_bot
        sub     ax, bx
        shr     ax, 1
        mov     word ptr fs:win_words, ax
        mov     cx, FILL / 2
fill_next:
        mov     ax, bx
        xor     ax, 5A5Ah
        mov     word ptr ss:[bx], ax
        add     bx, 2
        loop    fill_next

        mov     word ptr fs:ret_off, offset read0_back
        mov     bx, offset read0_ok
        mov     di, offset read0
        jmp     read_bp
read0_back:

        mov     word ptr fs:go1, offset call_to
        mov     word ptr fs:go2, offset call_back
        cmp     word ptr fs:with_calls, 0
        jne     paths_set
        mov     word ptr fs:go1, offset after_to
        mov     word ptr fs:go2, offset after_back
paths_set:

        ; Known flags and registers. DS stays the program's own.
        xor     ax, ax
        stc
        mov     es, word ptr cs:rec_sel
        mov     ax, 1111h
        mov     bx, 2222h
        mov     cx, 3333h
        mov     dx, 4444h
        mov     si, 5555h
        mov     di, 6666h
        SNAP    snap0
        jmp     word ptr fs:go1
call_to:
        push    word ptr fs:blk_sel
        push    word ptr fs:arg_ptr
        push    word ptr fs:arg_top
        call    far ptr SWITCHSTACKTO
after_to:
        SNAP    snap1

        ; The case's own steps. BP stays as it is.
        mov     word ptr fs:ret_off, offset read1_back
        mov     bx, offset read1_ok
        mov     di, offset read1
        jmp     read_bp
read1_back:
        test    word ptr fs:variant, V_WRITE
        jz      steps_done
        ; Only if BP's words were readable, and SS is the block. In the
        ; control, the frame is on the old stack, and it's ours too.
        cmp     word ptr fs:read1_ok, 0
        je      steps_done
        cmp     word ptr fs:with_calls, 0
        je      write_now
        mov     ax, ss
        xor     ax, word ptr fs:blk_sel
        test    ax, 0FFFCh
        jnz     steps_done
        cmp     bp, 14h         ; not the segment's first 16 bytes
        jb      steps_done
write_now:
        push    0EEE1h          ; on the stack...
        push    0EEE2h
        add     sp, 4
        mov     word ptr ss:[bp-4], 0EEE3h ; ...a local...
        mov     word ptr ss:[bp+6], 0EEE4h ; ...and an argument
        mov     word ptr fs:write_ok, 1
steps_done:

        mov     ax, 1
        or      ax, ax          ; other known flags: CF, ZF and PF are 0
        mov     ax, 0AAA1h
        mov     bx, 7272h
        mov     cx, 7373h
        mov     dx, 0DDD2h
        mov     si, 7575h
        mov     di, 7676h
        SNAP    snap2
        jmp     word ptr fs:go2
call_back:
        call    far ptr SWITCHSTACKBACK
after_back:
        SNAP    snap3
        ; The C code compares the last snapshot's SS:SP with the first
        ; one's. case_end loads the saved SS:SP either way.
        jmp     case_end

PROBE_TEXT ends
        end
