; SERKEY.COM: a resident program that takes each byte arriving on COM1
; as a keyboard scan code and has the keyboard controller deliver it
; (8042 command D2h), so that it comes as IRQ 1, as from a keyboard.
org 100h
use16
  jmp start
isr:
  push ax
  push cx
  push dx
  mov dx,3FDh
  in al,dx
  test al,1
  jz done
  mov dx,3F8h
  in al,dx
  mov ah,al
  call ready
  mov al,0D2h
  out 64h,al
  call ready
  mov al,ah
  out 60h,al
done:
  mov al,20h
  out 20h,al
  pop dx
  pop cx
  pop ax
  iret
ready:
  xor cx,cx
.w:
  in al,64h
  test al,2
  jz .r
  loop .w
.r:
  ret
start:
  mov ax,250Ch
  mov dx,isr
  int 21h
  mov dx,3FBh
  mov al,80h
  out dx,al
  mov dx,3F8h
  mov al,12
  out dx,al
  inc dx
  xor al,al
  out dx,al
  mov dx,3FBh
  mov al,3
  out dx,al
  mov dx,3FAh
  xor al,al
  out dx,al
  mov dx,3F9h
  mov al,1
  out dx,al
  mov dx,3FCh
  mov al,0Bh
  out dx,al
  mov dx,3F8h
  in al,dx
  in al,21h
  and al,0EFh
  out 21h,al
  mov dx,start
  int 27h
