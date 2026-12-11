; Probe: does INT 1Ah AH=00h enable interrupts while it runs, and what
; interrupt flag does it leave on return?
;
; 3D Hamster's Adventure (EVENTMGR.EXE) waits for the tick count to
; advance inside a delay loop that calls INT 1Ah AH=00h, from code
; entered by an INT instruction, so IF is clear in the loop. The loop
; can only finish if the timer interrupt is taken while INT 1Ah runs
; (each pass takes another tick) or if INT 1Ah returns with IF set.
;
; A counting INT 8 handler (chaining to the BIOS tick handler) and the
; PIT programmed to 1000 Hz make the question decidable: under CLI,
; count how often the counter moves across one INT 1Ah call, and read
; IF off the stack right after it returns.
;
; Tests (4 bytes each, --record 4):
;   A INT 1Ah AH=00h under CLI: deliveries during the call (word),
;     IF after the first call (0/1), 0.
;   B Control, no call under CLI: deliveries (word, expect 0), 0EEh.
;   C Control, STI window under CLI: deliveries (word, expect > 0),
;     0CCh.
;   D INT 14h AH=03h under CLI: deliveries (word), IF after (0/1), 0.
;   E INT 17h AH=02h under CLI: deliveries (word), IF after (0/1), 0.
;   F INT 1Ah AH=02h under CLI: deliveries (word), IF after (0/1), 0.
;
; Result (results.txt): every real BIOS leaves IF set after INT 1Ah
; (tests A and F) and keeps the caller's IF after INT 14h and 17h
; (tests D and E); rust-dos left IF clear after INT 1Ah.
;
; Run:
;   rust-dos-lock shared --name bios-probe-int1a-sti -- \
;       python tools/bios_probe.py fixtures/probe-int1a-sti/int1a-sti.asm \
;           --rust-dos path/to/rust-dos --record 4 \
;           --out fixtures/probe-int1a-sti/results.txt

%include "boot.inc"

probe:
    mov [cs:saved_di], di

    ; Hook INT 8 with a counting handler that chains to the BIOS tick
    ; handler, so the tick count still advances.
    mov ax, [0020h]
    mov [cs:old_off], ax
    mov ax, [0022h]
    mov [cs:old_seg], ax
    cli
    mov word [0020h], irq_handler
    mov ax, cs
    mov [0022h], ax
    sti

    ; PIT channel 0 at 1000 Hz (divisor 1193 = 04A9h), mode 3.
    mov al, 36h
    out 43h, al
    mov al, 0A9h
    out 42h, al
    mov al, 04h
    out 42h, al

    ; ---- Test A: INT 1Ah AH=00h with interrupts off ----
    mov word [cs:delivered], 0
    mov byte [cs:if_after], 0FFh
    mov word [cs:remain], 8000
.a_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    mov ah, 00h
    int 1Ah
    pushf
    pop bx
    cmp byte [cs:if_after], 0FFh
    jne .a_if_done
    mov byte [cs:if_after], 0
    test bx, 0200h
    jz .a_if_done
    mov byte [cs:if_after], 1
.a_if_done:
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .a_same
    inc word [cs:delivered]
.a_same:
    dec word [cs:remain]
    jnz .a_loop
    mov di, [cs:saved_di]
    mov ax, [cs:delivered]
    stosw
    mov al, [cs:if_after]
    stosb
    mov al, 0
    stosb

    ; ---- Test B: control, no call, interrupts off (expect 0) ----
    mov word [cs:delivered], 0
    mov word [cs:remain], 8000
.b_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    nop
    nop
    nop
    nop
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .b_same
    inc word [cs:delivered]
.b_same:
    dec word [cs:remain]
    jnz .b_loop
    mov ax, [cs:delivered]
    stosw
    mov al, 0EEh
    stosb
    mov al, 0
    stosb

    ; ---- Test C: control, an STI window (expect > 0) ----
    mov word [cs:delivered], 0
    mov word [cs:remain], 8000
.c_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    sti
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    cli
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .c_same
    inc word [cs:delivered]
.c_same:
    dec word [cs:remain]
    jnz .c_loop
    mov ax, [cs:delivered]
    stosw
    mov al, 0CCh
    stosb
    mov al, 0
    stosb
    mov [cs:di_now], di

    ; ---- Test D: INT 14h AH=03h (serial status) under CLI ----
    mov word [cs:delivered], 0
    mov byte [cs:if_after], 0FFh
    mov word [cs:remain], 2000
.d_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    mov ah, 03h
    mov dx, 0
    int 14h
    pushf
    pop bx
    cmp byte [cs:if_after], 0FFh
    jne .d_if_done
    mov byte [cs:if_after], 0
    test bx, 0200h
    jz .d_if_done
    mov byte [cs:if_after], 1
.d_if_done:
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .d_same
    inc word [cs:delivered]
.d_same:
    dec word [cs:remain]
    jnz .d_loop
    mov di, [cs:di_now]
    mov ax, [cs:delivered]
    stosw
    mov al, [cs:if_after]
    stosb
    mov al, 0
    stosb
    mov [cs:di_now], di

    ; ---- Test E: INT 17h AH=02h (printer init) under CLI ----
    mov word [cs:delivered], 0
    mov byte [cs:if_after], 0FFh
    mov word [cs:remain], 50
.e_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    mov ah, 02h
    mov dx, 0
    int 17h
    pushf
    pop bx
    cmp byte [cs:if_after], 0FFh
    jne .e_if_done
    mov byte [cs:if_after], 0
    test bx, 0200h
    jz .e_if_done
    mov byte [cs:if_after], 1
.e_if_done:
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .e_same
    inc word [cs:delivered]
.e_same:
    dec word [cs:remain]
    jnz .e_loop
    mov di, [cs:di_now]
    mov ax, [cs:delivered]
    stosw
    mov al, [cs:if_after]
    stosb
    mov al, 0
    stosb
    mov [cs:di_now], di

    ; ---- Test F: INT 1Ah AH=02h (RTC time) under CLI ----
    mov word [cs:delivered], 0
    mov byte [cs:if_after], 0FFh
    mov word [cs:remain], 2000
.f_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    mov ah, 02h
    int 1Ah
    pushf
    pop bx
    cmp byte [cs:if_after], 0FFh
    jne .f_if_done
    mov byte [cs:if_after], 0
    test bx, 0200h
    jz .f_if_done
    mov byte [cs:if_after], 1
.f_if_done:
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .f_same
    inc word [cs:delivered]
.f_same:
    dec word [cs:remain]
    jnz .f_loop
    mov di, [cs:di_now]
    mov ax, [cs:delivered]
    stosw
    mov al, [cs:if_after]
    stosb
    mov al, 0
    stosb

    jmp finish

; INT 8: count the interrupt, then chain to the BIOS tick handler.
irq_handler:
    pushf
    inc word cs:[irq_count]
    popf
    push word cs:[old_seg]
    push word cs:[old_off]
    retf

irq_count:  dw 0
old_off:    dw 0
old_seg:    dw 0
delivered:  dw 0
remain:     dw 0
if_after:   db 0
saved_di:   dw 0
di_now:     dw 0
