; What the BIOS's INT 10h text, scroll and pixel calls leave in the
; VGA's sequencer and graphics controller in planar modes, and which
; page AH=09h draws on (#3517). Run it with
;
;     python tools/bios_probe.py \
;         fixtures/probe-vga-int10-registers/vgaregs.asm \
;         --rust-dos RUST_DOS --record 9
;
; Each test but the last stores 9 bytes, read after the call: the
; sequencer index, the graphics controller index, the Map Mask
; (sequencer 02h), then graphics controller registers 00h (Set/Reset),
; 01h (Enable Set/Reset), 03h (Data Rotate), 04h (Read Map Select),
; 05h (Mode) and 08h (Bit Mask). Before each call they hold values no
; BIOS sets: indexes 00h and 07h, Map Mask 08h, then 05h, 0Ah, 1Bh,
; 02h, 02h (write mode 2) and 3Ch.

%include "boot.inc"

%macro scramble 0
    set_indexed 3C4h, 02h, 08h
    set_indexed 3CEh, 00h, 05h
    set_indexed 3CEh, 01h, 0Ah
    set_indexed 3CEh, 03h, 1Bh
    set_indexed 3CEh, 04h, 02h
    set_indexed 3CEh, 05h, 02h
    set_indexed 3CEh, 08h, 3Ch
    mov dx, 3CEh
    mov al, 07h
    out dx, al
    mov dx, 3C4h
    mov al, 00h
    out dx, al
%endmacro

%macro registers 0
    save_port 3C4h
    save_port 3CEh
    save_indexed 3C4h, 02h
    save_indexed 3CEh, 00h
    save_indexed 3CEh, 01h
    save_indexed 3CEh, 03h
    save_indexed 3CEh, 04h
    save_indexed 3CEh, 05h
    save_indexed 3CEh, 08h
%endmacro

; Set mode %1, scramble the registers, make the call in AX, BX, CX, DX
; and store the registers. Not named `test`, which would shadow the
; instruction.
%macro probe_call 5
    mov ax, %1
    int 10h
    scramble
    mov ax, %2
    mov bx, %3
    mov cx, %4
    mov dx, %5
    int 10h
    registers
%endmacro

probe:
    probe_call 0012h, 0941h, 0007h, 1, 0     ; 0: mode 12h, AH=09h
    probe_call 0012h, 0A41h, 0007h, 1, 0     ; 1: mode 12h, AH=0Ah
    probe_call 0012h, 0E41h, 0007h, 0, 0     ; 2: mode 12h, AH=0Eh
    probe_call 0012h, 0601h, 0000h, 0, 1D4Fh ; 3: mode 12h, AH=06h, scroll up
    probe_call 0012h, 0701h, 0000h, 0, 1D4Fh ; 4: mode 12h, AH=07h, scroll down
    probe_call 0012h, 0C0Fh, 0000h, 5, 5     ; 5: mode 12h, AH=0Ch, a pixel
    probe_call 000Dh, 0941h, 0007h, 1, 0     ; 6: mode 0Dh, AH=09h

    ; 7: mode 0Dh, AH=09h with BH=1 while page 0 shows. Stores the OR of
    ; the glyph's first 8 rows in plane 0 of page 0, then of page 1,
    ; then 7 bytes of 0 to fill the record. A real BIOS draws on page 1.
    mov ax, 000Dh
    int 10h
    mov ah, 02h                 ; page 1's cursor to the top left
    mov bh, 1
    xor dx, dx
    int 10h
    mov ax, 0941h
    mov bx, 010Fh
    mov cx, 1
    int 10h
    set_indexed 3CEh, 04h, 00h  ; read plane 0
    set_indexed 3CEh, 05h, 00h  ; read mode 0
    push ds
    mov ax, 0A000h
    mov ds, ax
    xor si, si
    call or_rows
    mov si, 2000h               ; page 1: the BIOS's pages are 2000h apart
    call or_rows
    pop ds
    xor al, al
    mov cx, 7
    rep stosb

    jmp finish

; Store the OR of 8 bytes 40 apart from DS:SI: a glyph's 8 rows.
or_rows:
    xor al, al
    mov cx, 8
.row:
    or al, [si]
    add si, 40
    loop .row
    stosb
    ret
