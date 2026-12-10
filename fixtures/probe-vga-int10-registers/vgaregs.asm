; What the BIOS's INT 10h text, scroll and pixel calls leave in the
; VGA's sequencer and graphics controller, and which page they use
; (#3517). Run it with
;
;     python tools/bios_probe.py \
;         fixtures/probe-vga-int10-registers/vgaregs.asm \
;         --rust-dos RUST_DOS --record 9
;
; Every test stores 9 bytes. Tests 0-6, 8-21, 36-46 and 56-59 store these, read
; after the call, and the others what their comments say: the sequencer
; index, the graphics controller index, the Map Mask (sequencer 02h),
; then graphics controller registers 00h (Set/Reset), 01h (Enable
; Set/Reset), 03h (Data Rotate), 04h (Read Map Select), 05h (Mode) and
; 08h (Bit Mask). Before each call they hold values no BIOS sets:
; indexes 00h and 07h, Map Mask 08h, then 05h, 0Ah, 1Bh, 02h, 02h (write
; mode 2) and 3Ch.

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

; Set mode %1, show page %2, put the cursor of the page in BH (%4) at the
; top left, make the call in AX (%3) and BX, and store where the glyph
; is; a row of pixels is %5 bytes. AH=13h writes `text`.
%macro page_call 5
    mov ax, %1
    int 10h
    mov ax, 0500h | %2
    int 10h
    mov ah, 02h
    mov bx, %4
    xor dx, dx
    int 10h
    mov ax, %3
    mov bx, %4
    mov cx, 1
    xor dx, dx
    mov bp, text
    int 10h
    mov bp, %5
    call find_glyph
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

    ; 8-21: the registers again, for the other modes and calls that
    ; share this code.
    probe_call 000Dh, 0A41h, 0007h, 1, 0     ; 8: mode 0Dh, AH=0Ah
    probe_call 000Dh, 0E41h, 0007h, 0, 0     ; 9: mode 0Dh, AH=0Eh
    probe_call 000Dh, 0601h, 0000h, 0, 1827h ; 10: mode 0Dh, scroll up
    probe_call 000Dh, 0701h, 0000h, 0, 1827h ; 11: mode 0Dh, scroll down
    probe_call 000Eh, 0941h, 0007h, 1, 0     ; 12: mode 0Eh, AH=09h
    probe_call 0010h, 0941h, 0007h, 1, 0     ; 13: mode 10h, AH=09h
    probe_call 0011h, 0941h, 0007h, 1, 0     ; 14: mode 11h, AH=09h
    probe_call 0012h, 0941h, 0087h, 1, 0     ; 15: mode 12h, AH=09h, XOR
    probe_call 0012h, 0600h, 0000h, 0, 1D4Fh ; 16: mode 12h, clear
    mov bp, text
    probe_call 0012h, 1301h, 0007h, 2, 0     ; 17: mode 12h, AH=13h
    probe_call 0012h, 0E0Dh, 0007h, 0, 0     ; 18: mode 12h, AH=0Eh, CR
    probe_call 0013h, 0941h, 0007h, 1, 0     ; 19: mode 13h, AH=09h
    probe_call 0013h, 0601h, 0000h, 0, 1827h ; 20: mode 13h, scroll up

    ; 21: mode 12h, AH=0Eh, a line feed on the bottom row, so it scrolls.
    mov ax, 0012h
    int 10h
    mov ah, 02h
    xor bh, bh
    mov dx, 1D00h
    int 10h
    scramble
    mov ax, 0E0Ah
    mov bx, 0007h
    int 10h
    registers

    ; Where a character lands. 22-29: pages 0, 1 and 7 of mode
    ; 12h, which has one page, and page 2 of mode 10h, which has two.
    page_call 0012h, 0, 0941h, 0007h, 80     ; 22: mode 12h, AH=09h BH=0
    page_call 0012h, 0, 0941h, 0107h, 80     ; 23: BH=1
    page_call 0012h, 0, 0941h, 0707h, 80     ; 24: BH=7
    page_call 0012h, 0, 0A41h, 0007h, 80     ; 25: AH=0Ah BH=0
    page_call 0012h, 0, 0A41h, 0107h, 80     ; 26: BH=1
    page_call 0012h, 0, 0A41h, 0707h, 80     ; 27: BH=7
    page_call 0010h, 0, 0941h, 0207h, 80     ; 28: mode 10h, AH=09h BH=2
    page_call 0010h, 0, 0A41h, 0207h, 80     ; 29: AH=0Ah BH=2
    ; 30-34: a page the mode has, with another one shown.
    page_call 0010h, 0, 0941h, 0107h, 80     ; 30: mode 10h, AH=09h BH=1
    page_call 000Dh, 0, 0A41h, 0107h, 40     ; 31: mode 0Dh, AH=0Ah BH=1
    page_call 000Dh, 0, 0E41h, 0107h, 40     ; 32: AH=0Eh BH=1, page 0 shown
    page_call 000Dh, 1, 0E41h, 0007h, 40     ; 33: AH=0Eh BH=0, page 1 shown
    page_call 000Dh, 0, 1301h, 0107h, 40     ; 34: AH=13h BH=1, page 0 shown

    ; 35: mode 0Dh, page 0 shown, "A" on page 1: what AH=08h reads (AL)
    ; with BH=1, then with BH=0.
    mov ax, 000Dh
    int 10h
    mov ah, 02h
    mov bh, 1
    xor dx, dx
    int 10h
    mov ax, 0941h
    mov bx, 0107h
    mov cx, 1
    int 10h
    mov ax, 0800h
    mov bx, 0100h
    int 10h
    stosb
    mov ax, 0800h
    xor bx, bx
    int 10h
    stosb
    xor al, al
    mov cx, 7
    rep stosb

    ; 36-42: which scrolls reset the Mode register. They scroll by the
    ; window's height, by more, or by 0, in several windows.
    probe_call 0012h, 061Eh, 0000h, 0, 1D4Fh ; 36: mode 12h, up by all 30 rows
    probe_call 0012h, 061Fh, 0000h, 0, 1D4Fh ; 37: up by 31 of 30 rows
    probe_call 0012h, 0700h, 0000h, 0, 1D4Fh ; 38: clear, AH=07h
    probe_call 000Dh, 0600h, 0000h, 0, 1827h ; 39: mode 0Dh, clear
    probe_call 0012h, 0600h, 0000h, 0101h, 0505h ; 40: clear a small window
    probe_call 0012h, 0601h, 0000h, 0, 004Fh ; 41: up by 1 in a 1-row window
    probe_call 0012h, 0701h, 0000h, 0, 004Fh ; 42: down by 1 in one

    ; 43: mode 12h, scroll up by 1 with the Mode register at 0Ah (read
    ; mode 1, write mode 2) before the call.
    mov ax, 0012h
    int 10h
    scramble
    set_indexed 3CEh, 05h, 0Ah
    mov ax, 0601h
    xor bx, bx
    xor cx, cx
    mov dx, 1D4Fh
    int 10h
    registers

    ; 44-46: the calls that read.
    probe_call 0012h, 0800h, 0000h, 0, 0     ; 44: mode 12h, AH=08h
    probe_call 000Dh, 0800h, 0000h, 0, 0     ; 45: mode 0Dh, AH=08h
    probe_call 0012h, 0D00h, 0000h, 5, 5     ; 46: mode 12h, AH=0Dh

    ; 47-50: where a pixel at 1,0 and a string land.
    page_call 000Dh, 0, 0C0Fh, 0100h, 40     ; 47: mode 0Dh, AH=0Ch BH=1
    page_call 0012h, 0, 0C0Fh, 0100h, 80     ; 48: mode 12h, AH=0Ch BH=1
    page_call 0012h, 0, 0C0Fh, 0700h, 80     ; 49: BH=7
    page_call 0012h, 0, 1301h, 0107h, 80     ; 50: mode 12h, AH=13h BH=1

    ; 51: mode 0Dh, page 0 shown, a pixel of colour 0Fh on page 1: what
    ; AH=0Dh reads (AL) with BH=1, then with BH=0.
    mov ax, 000Dh
    int 10h
    set_indexed 3C4h, 02h, 0Fh
    mov ax, 0A000h
    push ds
    mov ds, ax
    mov byte [2000h], 80h
    pop ds
    mov ax, 0D00h
    mov bx, 0100h
    xor cx, cx
    xor dx, dx
    int 10h
    stosb
    mov ax, 0D00h
    xor bx, bx
    xor cx, cx
    xor dx, dx
    int 10h
    stosb
    xor al, al
    mov cx, 7
    rep stosb

    ; 52: mode 03h, page 0 shown, AH=13h with BH=1: the first character
    ; of page 0, then of page 1.
    mov ax, 0003h
    int 10h
    mov ax, 1301h
    mov bx, 0107h
    mov cx, 1
    xor dx, dx
    mov bp, text
    int 10h
    push ds
    mov ax, 0B800h
    mov ds, ax
    mov al, [0000h]
    stosb
    mov al, [1000h]
    stosb
    pop ds
    xor al, al
    mov cx, 7
    rep stosb

    ; 53: mode 12h, AH=09h with BH=1, then AH=08h with BH=1 and BH=0
    ; (AL of each).
    mov ax, 0012h
    int 10h
    mov ax, 0941h
    mov bx, 0107h
    mov cx, 1
    int 10h
    mov ax, 0800h
    mov bx, 0100h
    int 10h
    stosb
    mov ax, 0800h
    xor bx, bx
    int 10h
    stosb
    xor al, al
    mov cx, 7
    rep stosb

    ; 54: mode 12h, AH=09h with BH=1 on the row 28 of 30, which is past
    ; 64 KB in page 1: where the character lands.
    mov ax, 0012h
    int 10h
    mov ax, 0200h
    mov bx, 0100h
    mov dx, 1C00h
    int 10h
    mov ax, 0941h
    mov bx, 0107h
    mov cx, 1
    int 10h
    mov bp, 80
    call find_glyph

    ; 55: mode 03h, page 0 shown, AH=13h with BH=1 and two characters
    ; from the bottom right corner, with "P" on row 1 of page 0 and "Q"
    ; on row 1 of page 1: the first character of rows 0 and 1 of page 0,
    ; then of page 1.
    mov ax, 0003h
    int 10h
    push es
    mov ax, 0B800h
    mov es, ax
    mov byte [es:00A0h], 'P'
    mov byte [es:10A0h], 'Q'
    pop es
    mov ax, 1301h
    mov bx, 0107h
    mov cx, 2
    mov dx, 184Fh
    mov bp, text
    int 10h
    push ds
    mov ax, 0B800h
    mov ds, ax
    mov al, [0000h]
    stosb
    mov al, [00A0h]
    stosb
    mov al, [1000h]
    stosb
    mov al, [10A0h]
    stosb
    pop ds
    xor al, al
    mov cx, 5
    rep stosb

    ; 56, 57: mode 12h, scrolls of windows that end above or left of
    ; where they start. 58, 59: AH=0Ch and 0Dh in mode 13h.
    probe_call 0012h, 0601h, 0000h, 0A00h, 054Fh ; 56
    probe_call 0012h, 0601h, 0000h, 000Ah, 0505h ; 57
    probe_call 0013h, 0C01h, 0000h, 5, 5     ; 58
    probe_call 0013h, 0D00h, 0000h, 5, 5     ; 59

    jmp finish

text: db "AB"

; Store where the character drawn in mode 0Dh-12h is: the offset of the
; first byte of plane 0 that isn't 0 (FFFFh if none is), then the OR of
; the 8 bytes from there, BP apart, then 6 bytes of 0.
find_glyph:
    set_indexed 3CEh, 04h, 00h  ; read plane 0
    set_indexed 3CEh, 05h, 00h  ; read mode 0
    push ds
    mov ax, 0A000h
    mov ds, ax
    xor si, si
.look:
    cmp byte [si], 0
    jne .found
    inc si
    jnz .look
    mov ax, 0FFFFh
    stosw
    xor al, al
    stosb
    jmp .fill
.found:
    mov ax, si
    stosw
    xor al, al
    mov cx, 8
.row:
    or al, [si]
    add si, bp
    loop .row
    stosb
.fill:
    pop ds
    xor al, al
    mov cx, 6
    rep stosb
    ret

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
