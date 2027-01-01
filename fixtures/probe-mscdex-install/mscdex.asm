; Probe INT 2Fh AX=1500h (MSCDEX install check) and AX=1100h (network
; redirector install check, with and without DADAh pushed), AX=150Ch.
; Every register the call could change is preset to a recognisable
; value, CF is set, and all registers and FLAGS after the call are
; logged to C:\PRB\PRB.TXT, in the order AX BX CX DX SI DI BP ES WORD
; FLAGS. For the DADA tests WORD is the pushed word popped back after
; the call; it is 0000 in the other lines. Ends with a line "done".
;
; NASM: nasm -f bin mscdex.asm -o PRB.COM

org 100h

start:
    mov ah, 3Ch                     ; create/truncate the log
    xor cx, cx
    mov dx, fname
    int 21h
    jc exit
    mov [handle], ax

    ; --- AX=1500h, BX=1234h CX=5678h DX=9ABCh SI=1111h DI=2222h
    ;     BP=3333h ES=4242h, CF set ---
    call presets
    mov bx, 1234h
    mov ax, 1500h
    stc
    int 2Fh
    call store
    lea si, [l_1500]
    call emit

    ; --- AX=1500h, BX=0 (the documented install-check entry), CF clear ---
    call presets
    mov bx, 0
    mov ax, 1500h
    clc
    int 2Fh
    call store
    lea si, [l_1500bx0]
    call emit

    ; --- AX=1100h without DADAh ---
    call presets
    mov bx, 1234h
    mov ax, 1100h
    stc
    int 2Fh
    call store
    lea si, [l_1100]
    call emit

    ; --- AX=1100h with DADAh pushed ---
    call presets
    mov bx, 1234h
    push word 0xDADA
    mov ax, 1100h
    stc
    int 2Fh
    call store
    pop ax
    mov [v_wd], ax
    lea si, [l_1100dada]
    call emit

    ; --- AX=1500h with DADAh pushed ---
    call presets
    mov bx, 1234h
    push word 0xDADA
    mov ax, 1500h
    stc
    int 2Fh
    call store
    pop ax
    mov [v_wd], ax
    lea si, [l_1500dada]
    call emit

    ; --- AX=150Ch (MSCDEX version) ---
    call presets
    mov bx, 1234h
    mov ax, 150Ch
    stc
    int 2Fh
    call store
    lea si, [l_150c]
    call emit

    lea si, [l_done]
    call emit_plain
    mov ah, 3Eh
    mov bx, [handle]
    int 21h
exit:
    mov ah, 4Ch
    int 21h

; Preset every register a call could change. BX is loaded by the
; caller after this, to keep or clear for the call.
presets:
    cld ; DF is 0 at .COM entry, but do not rely on it (lodsb/stosb below)
    mov cx, 5678h
    mov dx, 9ABCh
    mov si, 1111h
    mov di, 2222h
    mov bp, 3333h
    mov ax, 4242h
    mov es, ax
    mov word [v_wd], 0
    ret

; Store the registers and FLAGS the call left.
store:
    mov [v_ax], ax
    mov [v_bx], bx
    mov [v_cx], cx
    mov [v_dx], dx
    mov [v_si], si
    mov [v_di], di
    mov [v_bp], bp
    mov ax, es
    mov [v_es], ax
    pushf
    pop ax
    mov [v_fl], ax
    ret

; Append the zero-terminated string at SI, then the logged registers
; in the order AX BX CX DX SI DI BP ES WORD FLAGS, then CRLF, to the
; line buffer and write the line out.
emit:
    push es
    mov ax, ds
    mov es, ax
    mov di, line
.next:
    lodsb
    test al, al
    jz .regs
    stosb
    jmp .next
.regs:
    mov ax, [v_ax]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_bx]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_cx]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_dx]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_si]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_di]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_bp]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_es]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_wd]
    call hex4
    mov al, ' '
    stosb
    mov ax, [v_fl]
    call hex4
    mov al, 13
    stosb
    mov al, 10
    stosb
    mov ah, 40h
    mov bx, [handle]
    mov cx, di
    sub cx, line
    mov dx, line
    int 21h
    pop es
    ret

; Append the zero-terminated string at SI and CRLF, and write it out.
emit_plain:
    push es
    mov ax, ds
    mov es, ax
    mov di, line
.next:
    lodsb
    test al, al
    jz .writeline
    stosb
    jmp .next
.writeline:
    mov al, 13
    stosb
    mov al, 10
    stosb
    mov ah, 40h
    mov bx, [handle]
    mov cx, di
    sub cx, line
    mov dx, line
    int 21h
    pop es
    ret

; Append AX as four hex digits at DI. AX, BX, CX and DX preserved.
hex4:
    push ax
    push bx
    push cx
    push dx
    mov bx, ax
    mov cl, 12
    mov ch, 4
.digit:
    mov ax, bx
    shr ax, cl
    and al, 0Fh
    add al, '0'
    cmp al, '9'
    jbe .store
    add al, 7
.store:
    stosb
    sub cl, 4
    dec ch
    jnz .digit
    pop dx
    pop cx
    pop bx
    pop ax
    ret

fname   db 'C:\PRB\PRB.TXT', 0
l_1500  db '1500 BX1234 CX5678: AX=', 0
l_1500bx0 db '1500 BX0: AX=', 0
l_1100  db '1100 noDADA: AX=', 0
l_1100dada db '1100 DADA: AX=', 0
l_1500dada db '1500 DADA: AX=', 0
l_150c  db '150C: AX=', 0
l_done  db 'done', 0

handle dw 0
v_ax   dw 0
v_bx   dw 0
v_cx   dw 0
v_dx   dw 0
v_si   dw 0
v_di   dw 0
v_bp   dw 0
v_es   dw 0
v_wd   dw 0
v_fl   dw 0
line   times 128 db 0
