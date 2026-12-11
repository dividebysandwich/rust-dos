; What SGDT and SIDT store with a 16-bit and a 32-bit operand size, and
; what LGDT and LIDT load with each, on a 386 or later in real mode under
; plain MS-DOS (no EMM386, so the probe runs at privilege level 0).
;
; Assemble: nasm -f bin -o SGDTPRB.COM sgdtprb.asm
;
; With interrupts off, the probe loads GDTR and IDTR with base 89ABCDEFh
; and limit 1234h (and 2345h), stores them both ways into buffers filled
; with 5Ah, puts the registers back as they were and prints each
; buffer's six bytes. A line is a name and the bytes in memory order:
; limit low, limit high, then the four bytes of the base field.

        cpu 386
        org 100h

start:
        mov di, bufs
        mov cx, bufs_end - bufs
        mov al, 5Ah
        rep stosb

        cli
        o32 sgdt [old_gdt]
        o32 sidt [old_idt]

        ; A 32-bit load, then both stores.
        o32 lgdt [new32]
        o32 lidt [new32b]
        o16 sgdt [g16]
        o32 sgdt [g32]
        o16 sidt [i16]
        o32 sidt [i32]

        ; A 16-bit load of the same six bytes, then a 32-bit store, which
        ; shows how much of the base the 16-bit load took.
        o16 lgdt [new32]
        o16 lidt [new32b]
        o32 sgdt [l16g]
        o32 sidt [l16i]

        o32 lgdt [old_gdt]
        o32 lidt [old_idt]
        sti

        mov si, names
        mov bx, g16
.line:
        cmp byte [si], 0
        je .done
.name:
        lodsb
        or al, al
        jz .bytes
        call putc
        jmp .name
.bytes:
        mov cx, 6
.byte:
        mov al, ' '
        call putc
        mov al, [bx]
        call puthex
        inc bx
        loop .byte
        mov al, 13
        call putc
        mov al, 10
        call putc
        jmp .line
.done:
        mov dx, done_msg
        mov ah, 9
        int 21h
        mov ax, 4C00h
        int 21h

puthex:
        push ax
        shr al, 4
        call nibble
        pop ax
        and al, 0Fh
nibble:
        add al, '0'
        cmp al, '9'
        jbe putc
        add al, 'A' - '0' - 10
putc:
        push ax
        push dx
        mov dl, al
        mov ah, 2
        int 21h
        pop dx
        pop ax
        ret

new32:  dw 1234h
        dd 89ABCDEFh
new32b: dw 2345h
        dd 89ABCDEFh

names:  db "SGDT16", 0, "SGDT32", 0, "SIDT16", 0, "SIDT32", 0
        db "LGDT16", 0, "LIDT16", 0, 0
done_msg: db "done", 13, 10, "$"

old_gdt: times 6 db 0
old_idt: times 6 db 0

bufs:
g16:    times 6 db 0
g32:    times 6 db 0
i16:    times 6 db 0
i32:    times 6 db 0
l16g:   times 6 db 0
l16i:   times 6 db 0
bufs_end:
