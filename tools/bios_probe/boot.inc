; The boot sector that every BIOS probe starts with. A probe includes
; it first and then has its code at the label `probe`:
;
;     %include "boot.inc"
;     probe:
;         ...                  ; the calls, storing bytes with stosb
;         jmp finish
;
; tools/bios_probe.py assembles the probe with NASM, puts it on a
; floppy image, boots that image in 86Box (one machine per video card)
; and in rust-dos, and reads the results back from the image.
;
; What the probe can rely on when `probe` starts:
;
; - real mode, CS = DS = ES = SS = 0, SP = 7C00h, interrupts on;
; - DI points at the result buffer (RESULT_DATA). Store results with
;   stosb or stosw, which write to ES:DI, so keep ES = 0 or restore
;   it before storing. At most RESULT_MAX bytes;
; - the BIOS has done its POST: the video card is in mode 03h.
;
; `finish` writes the results to the image, prints "K00" (or "E" and
; the INT 13h status of the write that failed) in mode 03h, and halts.
; Code for the 80286 and older only: the machine is a 286, and an 80386
; instruction hangs it. `cpu 286` below makes NASM refuse one.
;
; The macros at the end clobber DX and AL (save_port, save_indexed) or
; AX (set_indexed), and the stores advance DI.
;
; Layout of the floppy (1.44 MB, 18 sectors a track):
;   LBA 0       this boot sector
;   LBA 1-16    the rest of the probe's code, loaded at 7E00h
;   LBA 18-25   the results: "RDPROBE1", a word with the count of
;               bytes, then the bytes. LBA 18, with the header, is
;               written last, so the runner never reads the header
;               before the bytes after it are on the image.

cpu 286
bits 16
org 7C00h

RESULT          equ 0A000h      ; the sectors written back
RESULT_DATA     equ RESULT + 10
RESULT_MAX      equ 8 * 512 - 10
CODE_SECTORS    equ 16

boot_entry:
    ; Some BIOSes start a boot sector at 07C0:0000. Make CS 0, as the
    ; labels' offsets assume.
    jmp 0:.cs_zero
.cs_zero:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 7C00h
    sti
    mov [boot_drive], dl
    ; Load the rest of the code: LBA 1-16 are sectors 2-17 of
    ; cylinder 0, head 0.
    mov bp, 3
.read:
    mov ax, 0200h + CODE_SECTORS
    mov bx, 7E00h
    mov cx, 0002h
    xor dh, dh
    mov dl, [boot_drive]
    int 13h
    jnc .loaded
    xor ax, ax
    int 13h
    dec bp
    jnz .read
    mov al, 'L'                 ; the code didn't load
    mov ah, 0Eh
    int 10h
    jmp boot_halt
.loaded:
    mov di, RESULT_DATA
    jmp probe

boot_halt:
    hlt
    jmp boot_halt

boot_drive: db 0

    times 510 - ($ - $$) db 0
    dw 0AA55h

; Write the results (RESULT_DATA up to DI) to LBA 18-25, which are
; sectors 1-8 of cylinder 0, head 1: sectors 2-8 first, then sector 1
; with the header. Then show the status and halt.
finish:
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ax, di
    sub ax, RESULT_DATA
    mov [RESULT + 8], ax
    mov word [RESULT], 'RD'
    mov word [RESULT + 2], 'PR'
    mov word [RESULT + 4], 'OB'
    mov word [RESULT + 6], 'E1'
    mov ax, 0307h
    mov bx, RESULT + 512
    mov cl, 2
    call write_results
    jc .written
    mov ax, 0301h
    mov bx, RESULT
    mov cl, 1
    call write_results
.written:
    pushf
    push ax
    mov ax, 0003h
    int 10h
    pop bx                      ; BH = the INT 13h status
    popf
    mov al, 'K'
    jnc .status
    mov al, 'E'
.status:
    mov ah, 0Eh
    int 10h
    mov al, bh
    shr al, 4
    call print_hex_digit
    mov al, bh
    call print_hex_digit
    jmp boot_halt

; Write AL sectors from ES:BX to sector CL of cylinder 0, head 1, with
; AH = 03h, trying three times. Returns CF and AX as the last write left
; them, so AH is the status of the write that failed. Clobbers CH, DX,
; SI and BP.
write_results:
    mov bp, 3
.try:
    push ax
    push bx
    push cx
    xor ch, ch
    mov dh, 1
    mov dl, [boot_drive]
    int 13h
    mov si, ax                  ; the status
    pop cx
    pop bx
    pop ax
    jnc .done
    push ax
    xor ax, ax                  ; reset the drive
    int 13h
    pop ax
    dec bp
    jnz .try
    stc
.done:
    mov ax, si
    ret

; Print the low four bits of AL as a hex digit.
print_hex_digit:
    and al, 0Fh
    add al, '0'
    cmp al, '9'
    jbe .digit
    add al, 7
.digit:
    mov ah, 0Eh
    int 10h
    ret

; Store the byte read from port DX.
%macro save_port 1
    mov dx, %1
    in al, dx
    stosb
%endmacro

; Select index %2 at port %1 and store the byte read from %1 + 1, as
; for the VGA's sequencer (3C4h), graphics controller (3CEh) and CRT
; controller (3D4h).
%macro save_indexed 2
    mov dx, %1
    mov al, %2
    out dx, al
    inc dx
    in al, dx
    stosb
%endmacro

; Write %3 to index %2 at port %1.
%macro set_indexed 3
    mov dx, %1
    mov ax, (%3 << 8) | %2
    out dx, ax
%endmacro
