; RTCESC n: stays resident and presses Escape n seconds later (once).
; It counts the RTC's update interrupt (IRQ 8, one a second) and puts the
; key's scan codes in the keyboard controller's output buffer (command
; D2h), which raises IRQ 1 as a key does. Built with OpenWatcom:
;   wasm rtcesc.asm
;   wlink format dos com name RTCESC.COM file rtcesc.obj
.286
_TEXT segment word public 'CODE'
        assume cs:_TEXT, ds:_TEXT
        org 100h
entry:  jmp start
secs    dw 0
keyup      db 0
isr:    push ax
        push cx
        push ds
        push cs
        pop ds
        mov al,0Ch
        out 70h,al
        in al,71h
        cmp byte ptr [keyup],1
        je Lrel
        cmp word ptr [secs],0
        je Ldone
        dec word ptr [secs]
        jnz Ldone
        mov ah,01h
        call send
        mov byte ptr [keyup],1
        jmp Ldone
Lrel:   mov byte ptr [keyup],2
        mov ah,81h
        call send
Ldone:  mov al,20h
        out 0A0h,al
        out 20h,al
        pop ds
        pop cx
        pop ax
        iret
send:   call ready
        mov al,0D2h
        out 64h,al
        call ready
        mov al,ah
        out 60h,al
        ret
ready:  mov cx,0FFFFh
Lw:     in al,64h
        test al,2
        loopnz Lw
        ret
resident_end:
start:  mov si,81h
        xor bx,bx
Lp:     lodsb
        cmp al,' '
        je Lp
        sub al,'0'
        cmp al,9
        ja Lend
        cbw
        xchg ax,bx
        mov cx,10
        mul cx
        add bx,ax
        jmp Lp
Lend:     mov [secs],bx
        mov ax,2570h
        mov dx,offset isr
        int 21h
        cli
        in al,0A1h
        and al,0FEh
        out 0A1h,al
        in al,21h
        and al,0FBh
        out 21h,al
        mov al,0Bh
        out 70h,al
        in al,71h
        and al,8Fh
        or al,10h
        mov ah,al
        mov al,0Bh
        out 70h,al
        mov al,ah
        out 71h,al
        mov al,0Ch
        out 70h,al
        in al,71h
        sti
        mov dx,offset resident_end
        add dx,15
        mov cl,4
        shr dx,cl
        mov ax,3100h
        int 21h
_TEXT ends
        end entry
