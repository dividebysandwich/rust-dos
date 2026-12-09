; ticks.com: program PIT channel 0 with divisor DIV (mode 3), count IRQ 0s in a
; 32-bit counter at CS:0102, and idle forever (HLT; with -DBUSY a JMP loop).
;   nasm -f bin -DDIV=5041 -o t5041.com ticks.asm
;   nasm -f bin -DDIV=5041 -DBUSY -o b5041.com ticks.asm
        org 100h
        jmp short start
count:  dd 0                    ; CS:0102
start:  cli
        xor ax, ax
        mov es, ax
        mov word [es:8*4], irq0
        mov [es:8*4+2], cs
        mov al, 36h             ; channel 0, lobyte/hibyte, mode 3
        out 43h, al
        mov ax, DIV
        out 40h, al
        mov al, ah
        out 40h, al
        sti
.idle:
%ifdef BUSY
        jmp .idle               ; busy: never HLT
%else
        hlt
        jmp .idle
%endif
irq0:   add word [cs:count], 1
        adc word [cs:count+2], 0
        push ax
        mov al, 20h             ; EOI
        out 20h, al
        pop ax
        iret
