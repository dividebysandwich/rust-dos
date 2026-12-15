; Does MS-DOS leave DF as the caller set it on return from
; INT 21h (and, for comparison, from the BIOS calls DOS does
; not own)?
;
; Each test sets DF (STD), makes one call, then records the
; flags word it left as a line "id XXXX" (id letter, flags in
; hex) in a buffer. At the end the buffer is written to
; PRB.TXT on drive C: and the program exits. The buffer code
; clears DF itself before using it, so a call that clears DF
; does not corrupt the log.
;
; Build: nasm -f bin prb.asm -o prb.com

org 100h

start:
    cld

    ; A: INT 21h AH=30h, get DOS version.
    mov ax, 3000h
    std
    int 21h
    pushf
    pop ax
    mov di, 'A'
    call record

    ; B: INT 21h AH=35h, get INT 60h vector.
    mov ax, 3560h
    std
    int 21h
    pushf
    pop ax
    mov di, 'B'
    call record

    ; C: INT 21h AH=25h, set INT 60h vector to dummy (IRET).
    mov ax, 2560h
    mov dx, dummy
    std
    int 21h
    pushf
    pop ax
    mov di, 'C'
    call record

    ; D: INT 21h AH=09h, print a '$'-ended string.
    mov ah, 09h
    mov dx, msgd
    std
    int 21h
    pushf
    pop ax
    mov di, 'D'
    call record

    ; E: INT 21h AH=40h, write one byte to stdout (handle 1).
    mov ah, 40h
    mov bx, 0001h
    mov cx, 0001h
    mov dx, msgx
    std
    int 21h
    pushf
    pop ax
    mov di, 'E'
    call record

    ; F: INT 21h AH=3Ch, create PRB2.TMP. Closed at G.
    mov ah, 3Ch
    xor cx, cx
    mov dx, tmpname
    std
    int 21h
    pushf
    pop ax
    mov [saveflags], ax
    mov [handle], bx
    mov ax, [saveflags]
    mov di, 'F'
    call record

    ; G: INT 21h AH=3Eh, close the handle from F.
    mov ah, 3Eh
    mov bx, [handle]
    std
    int 21h
    pushf
    pop ax
    mov di, 'G'
    call record

    ; H: INT 21h AH=2Ah, get date.
    mov ah, 2Ah
    std
    int 21h
    pushf
    pop ax
    mov di, 'H'
    call record

    ; I: INT 10h AH=0Fh, get video mode (under DOS).
    mov ah, 0Fh
    std
    int 10h
    pushf
    pop ax
    mov di, 'I'
    call record

    ; J: INT 16h AH=01h, keyboard status.
    mov ah, 01h
    std
    int 16h
    pushf
    pop ax
    mov di, 'J'
    call record

    ; K: INT 11h, equipment list.
    std
    int 11h
    pushf
    pop ax
    mov di, 'K'
    call record

    ; L: INT 25h, read sector 0 of drive C: (AL=2) into
    ; sectorbuf. INT 25h returns by RETF with the caller's
    ; flags still on the stack, so the value to record is
    ; that stacked word, taken with pop ax.
    mov al, 02h
    mov cx, 0001h
    mov dx, 0000h
    mov bx, sectorbuf
    std
    int 25h
    pop ax
    mov di, 'L'
    call record

    ; M: INT 21h AH=47h, get the current directory of the
    ; default drive into cwdbuf (DS:SI, DL=0).
    mov ah, 47h
    mov dl, 00h
    mov si, cwdbuf
    std
    int 21h
    pushf
    pop ax
    mov di, 'M'
    call record

    ; N: INT 21h AH=3Bh, change the current directory to DOS.
    mov ah, 3Bh
    mov dx, dosdir
    std
    int 21h
    pushf
    pop ax
    mov di, 'N'
    call record

    ; O: INT 21h AH=3Bh, change back to the root directory.
    mov ah, 3Bh
    mov dx, rootdir
    std
    int 21h
    pushf
    pop ax
    mov di, 'O'
    call record

    ; Append "done" and write the buffer to PRB.TXT.
    mov si, donemsg
    call appends
    mov ah, 3Ch
    xor cx, cx
    mov dx, logname
    int 21h
    jc exit
    mov bx, ax            ; handle
    mov ah, 40h
    mov cx, [outlen]
    mov dx, outbuf
    int 21h
    mov ah, 3Eh
    int 21h
exit:
    mov ax, 4C00h
    int 21h

dummy:
    iret

; Record flags in AX with id in DI (low byte). Appends
; "id XXXX\r\n" to outbuf. Clobbers AX, CX, DX, SI. Clears DF
; first, so it works whatever the call left in DF.
record:
    cld
    mov si, outbuf
    add si, [outlen]
    mov [saveflags], ax
    mov ax, di
    mov [si], al
    inc si
    mov byte [si], ' '
    inc si
    mov ax, [saveflags]
    mov cl, 12
.hex:
    push ax
    shr ax, cl
    and al, 0Fh
    cmp al, 10
    jb .digit
    add al, 'A' - 10
    jmp .store
.digit:
    add al, '0'
.store:
    mov [si], al
    inc si
    pop ax
    sub cl, 4
    jns .hex
    mov byte [si], 13
    inc si
    mov byte [si], 10
    inc si
    mov ax, si
    sub ax, outbuf
    mov [outlen], ax
    ret

; Append the $-ended string at SI to outbuf, updating
; outlen. Clobbers AX and SI.
appends:
    cld
    mov di, outbuf
    add di, [outlen]
.al:
    lodsb
    cmp al, '$'
    je .done
    mov [di], al
    inc di
    jmp .al
.done:
    mov ax, di
    sub ax, outbuf
    mov [outlen], ax
    ret

saveflags: dw 0
handle: dw 0
outlen: dw 0
msgd: db 'D$'
msgx: db 'X'
tmpname: db 'PRB2.TMP', 0
logname: db 'PRB.TXT', 0
donemsg: db 'done$'
dosdir: db 'DOS', 0
rootdir: db '\', 0
cwdbuf: times 81 db 0
sectorbuf: times 512 db 0

outbuf: times 512 db 0
