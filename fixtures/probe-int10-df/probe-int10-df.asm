; Does a BIOS service leave DF as the caller set it?
;
; Each test sets DF (STD), makes one BIOS call, then stores the
; flags word it left (pushf/pop) as one 2-byte record. INT 10h
; AH=10h AL=10h is the first test: Quien94's palette code sets
; DF, steps backwards through its colour table with LODS and
; calls it for each entry, so it needs DF preserved across the
; call. The rest are calls that share the BIOS's return path.
;
; CLD after recording a test, because the result store uses
; stosw through ES:DI with ES forced to 0, whatever DF the
; call left. Storing through a DS variable first keeps the
; recorded flags safe from that.

%include "boot.inc"

; Record the flags in AX (already popped) and clear DF.
%macro record_flags 0
    mov [flagsave], ax
    cld
    push es
    xor ax, ax
    mov es, ax
    mov ax, [flagsave]
    stosw
    pop es
%endmacro

probe:
    ; INT 10h AH=10h AL=10h: set one DAC register (the call
    ; Quien94 makes). BL = index, DH/CH/CL = red/green/blue.
    mov ax, 1010h
    mov bx, 000Eh
    mov cx, 3F30h
    mov dx, 3F0Eh
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=10h AL=00h: set one palette register.
    ; BL = index, BH = value.
    mov ax, 1000h
    mov bx, 3F0Eh
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=10h AL=02h: set all palette registers from
    ; ES:DX (17 bytes).
    mov ax, 1002h
    mov dx, palette17
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=10h AL=12h: set a block of DAC registers.
    ; BX = first register, CX = count, ES:DX = red/green/blue
    ; triples.
    mov ax, 1012h
    mov bx, 0000h
    mov cx, 0010h
    mov dx, dacblock
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=0Eh: teletype 'A'.
    mov ax, 0E41h
    mov bx, 0007h
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=06h: scroll up, AL=0 lines (clear window).
    mov ax, 0600h
    mov bh, 07h
    mov cx, 0000h
    mov dx, 184Fh
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=0Fh: get video mode.
    std
    mov ah, 0Fh
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=00h: set mode 13h, then back to mode 03h.
    mov ax, 0013h
    std
    int 10h
    pushf
    pop ax
    record_flags

    mov ax, 0003h
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 11h: equipment list.
    std
    int 11h
    pushf
    pop ax
    record_flags

    ; INT 12h: memory size in KB.
    std
    int 12h
    pushf
    pop ax
    record_flags

    ; INT 16h AH=01h: keyboard status (ZF says if a key waits).
    mov ah, 01h
    std
    int 16h
    pushf
    pop ax
    record_flags

    ; INT 13h AH=00h: reset the floppy drive in DL.
    mov ah, 00h
    mov dl, [boot_drive]
    std
    int 13h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=13h: write a string (AL=0: character only,
    ; ES:BP = the string, CX = length).
    mov ax, 1300h
    mov bp, msg13
    mov cx, 0001h
    mov dx, 0000h
    mov bx, 0007h
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=02h: set the cursor position (page 0, row 5,
    ; column 10).
    mov ah, 02h
    mov bh, 00h
    mov dx, 050Ah
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=03h: read the cursor position (page 0).
    mov ah, 03h
    mov bh, 00h
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 10h AH=08h: read the character and attribute at the
    ; cursor (page 0).
    mov ah, 08h
    mov bh, 00h
    std
    int 10h
    pushf
    pop ax
    record_flags

    ; INT 15h AH=88h: extended memory size in KB.
    mov ax, 8800h
    std
    int 15h
    pushf
    pop ax
    record_flags

    ; INT 1Ah AH=00h: timer ticks in CX:DX, midnight flag in AL.
    mov ah, 00h
    std
    int 1Ah
    pushf
    pop ax
    record_flags

    jmp finish

flagsave: dw 0

palette17:
    db 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16

dacblock:
    times 48 db 3Fh

msg13: db 'A'
