; Probe: what interrupt flag does each BIOS clock service leave on
; return, called with interrupts off?
;
; 5th Fleet and 3D Hamster's Adventure wait for the tick count to
; advance inside a delay loop that calls INT 1Ah AH=00h, from code
; entered by an INT instruction, so IF is clear in the loop. The loop
; can only finish if INT 1Ah returns with IF set (the pending timer
; interrupt is then taken before the loop's next compare) -- rust-dos
; restored the caller's IF=0; the AMI BIOS probed here returns IF=1
; (below).
;
; A counting INT 8 handler (chaining to the BIOS tick handler)
; supports the "delivered" word, but the measurement itself is the
; flags word pushed immediately after the call returns, under CLI:
; how many iterations returned with IF set, and what the first one
; returned. "Delivered" counts iterations where the counter moved
; between the CLI snapshot before the call and the snapshot after
; it: an interrupt taken during the call, or at the return boundary
; before the snapshot, both count. It depends on the tick rate and
; the call's duration, and rust-dos's `run BOOT` cycles set the spin
; lengths in emulated time, so it is informational; the IF counts
; are the result.
;
; The machine is 86Box's AMI 286 (tools/bios_probe.py): one system
; BIOS behind all five VGA cards, so INT 1Ah/14h/17h answers are that
; one BIOS sampled five times, not five BIOSes.
;
; Tests (6 bytes each, --record 6: IF-set count (word), deliveries
; (word), IF after the first call, 0):
;   A INT 1Ah AH=00h          D INT 14h AH=03h (serial status)
;   B Control, no call        E INT 17h AH=02h (printer status)
;   C Control, STI spin       F INT 1Ah AH=02h
;   G INT 1Ah AH=01h          K INT 1Ah AH=06h
;   H INT 1Ah AH=03h          L INT 1Ah AH=07h
;   I INT 1Ah AH=04h          M INT 1Ah AH=08h (no such function)
;   J INT 1Ah AH=05h          N INT 1Ah AH=80h
;                             O INT 1Ah AH=81h
;                             P INT 1Ah AH=B1h AL=01h (PCI check)
; B's first-IF byte is 0EEh and C's is 0CCh, as sentinels.
;
; Result (results.txt): the AMI BIOS leaves IF set after every
; INT 1Ah function probed (A, F--P) and clear after the probed
; INT 14h/17h functions (D, E); rust-dos left IF clear after
; INT 1Ah.
;
; Run:
;   rust-dos-lock shared --name bios-probe-int1a-sti -- \
;       python tools/bios_probe.py fixtures/probe-int1a-sti/int1a-sti.asm \
;           --rust-dos path/to/rust-dos --record 6 \
;           --out fixtures/probe-int1a-sti/results.txt

%include "boot.inc"

; One call test: %1 %2 %3 = AX CX DX set before each call, %4 =
; iterations, %5 = interrupt number. Records 6 bytes.
%macro call_test 5
    mov word [cs:if_count], 0
    mov word [cs:delivered], 0
    mov byte [cs:first_if], 0FFh
    mov word [cs:remain], %4
%%loop:
    mov ax, %1
    mov cx, %2
    mov dx, %3
    cli
    mov bx, [cs:irq_count]
    push bx
    int %5
    pushf
    pop bx
    test bx, 0200h
    jz %%if_done
    inc word [cs:if_count]
%%if_done:
    cmp byte [cs:first_if], 0FFh
    jne %%cnt_done
    mov byte [cs:first_if], 0
    test bx, 0200h
    jz %%cnt_done
    mov byte [cs:first_if], 1
%%cnt_done:
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je %%same
    inc word [cs:delivered]
%%same:
    dec word [cs:remain]
    jnz %%loop
    mov di, [cs:di_now]
    mov ax, [cs:if_count]
    stosw
    mov ax, [cs:delivered]
    stosw
    mov al, [cs:first_if]
    stosb
    mov al, 0
    stosb
    mov [cs:di_now], di
%endmacro

probe:
    mov [cs:saved_di], di
    mov [cs:di_now], di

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

    ; PIT channel 0 left at the BIOS rate (18.2 Hz ticks): the
    ; spin in test C is long enough for several ticks either way.

    ; ---- Test A: INT 1Ah AH=00h with interrupts off ----
    call_test 0000h, 0, 0, 8000, 1Ah

    ; ---- Test B: control, no call, interrupts off ----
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
    mov di, [cs:di_now]
    mov ax, 0
    stosw
    mov ax, [cs:delivered]
    stosw
    mov al, 0EEh
    stosb
    mov al, 0
    stosb
    mov [cs:di_now], di

    ; ---- Test C: control, spin with interrupts on ----
    ; Each iteration enables interrupts and spins until the BIOS
    ; tick count (0040:006Ch, word at [046Ch] with DS=0) moves, then
    ; turns them off again. The first word counts iterations where
    ; the tick moved within the spin, the second where the probe's
    ; own counter moved too.
    mov word [cs:if_count], 0
    mov word [cs:delivered], 0
    mov word [cs:remain], 50
.c_loop:
    cli
    mov ax, [cs:irq_count]
    push ax
    mov ax, [046Ch]
    mov [cs:tick0], ax
    sti
    mov word [cs:spin], 60000
.c_spin:
    mov ax, [046Ch]
    cmp ax, [cs:tick0]
    jne .c_found
    dec word [cs:spin]
    jnz .c_spin
    jmp .c_done
.c_found:
    inc word [cs:if_count]
.c_done:
    cli
    mov bx, [cs:irq_count]
    pop ax
    cmp bx, ax
    je .c_same
    inc word [cs:delivered]
.c_same:
    dec word [cs:remain]
    jnz .c_loop
    mov di, [cs:di_now]
    mov ax, [cs:if_count]
    stosw
    mov ax, [cs:delivered]
    stosw
    mov al, 0CCh
    stosb
    mov al, 0
    stosb
    mov [cs:di_now], di

    ; ---- Test D: INT 14h AH=03h (serial status), DX = port 0 ----
    call_test 0300h, 0, 0, 2000, 14h

    ; ---- Test E: INT 17h AH=02h (printer status), DX = port 0 ----
    call_test 0200h, 0, 0, 2000, 17h

    ; ---- Test F: INT 1Ah AH=02h (RTC time) ----
    call_test 0200h, 0, 0, 2000, 1Ah

    ; ---- Test G: INT 1Ah AH=01h (set tick count to 1234:5678) ----
    call_test 0100h, 1234h, 5678h, 2000, 1Ah

    ; ---- Test H: INT 1Ah AH=03h (set RTC time to 12:00:00) ----
    call_test 0300h, 1200h, 0000h, 2000, 1Ah

    ; ---- Test I: INT 1Ah AH=04h (read RTC date) ----
    call_test 0400h, 0, 0, 2000, 1Ah

    ; ---- Test J: INT 1Ah AH=05h (set RTC date to 2026-01-01) ----
    call_test 0500h, 2026h, 0101h, 2000, 1Ah

    ; ---- Test K: INT 1Ah AH=06h (set alarm 23:59:58) ----
    call_test 0600h, 2359h, 5800h, 2000, 1Ah

    ; ---- Test L: INT 1Ah AH=07h (reset alarm) ----
    call_test 0700h, 0, 0, 2000, 1Ah

    ; ---- Test M: INT 1Ah AH=08h (no such function) ----
    call_test 0800h, 0, 0, 2000, 1Ah

    ; ---- Test N: INT 1Ah AH=80h AL=0 ----
    call_test 8000h, 0, 0, 2000, 1Ah

    ; ---- Test O: INT 1Ah AH=81h AL=0 ----
    call_test 8100h, 0, 0, 2000, 1Ah

    ; ---- Test P: INT 1Ah AH=B1h AL=01h (PCI installation check) ----
    call_test 0B101h, 0, 0, 2000, 1Ah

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
if_count:   dw 0
remain:     dw 0
spin:       dw 0
tick0:      dw 0
first_if:   db 0
saved_di:   dw 0
di_now:     dw 0
