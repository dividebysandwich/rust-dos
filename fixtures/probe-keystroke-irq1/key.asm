; KEY.COM: when do INT 16h and INT 21h see a key whose make code the
; keyboard controller holds, but whose IRQ 1 the processor hasn't taken?
; The keyboard controller's command D2h puts the Space bar's make code in
; its output buffer, as if the keyboard had sent it, so no key is pressed.
;
; Each line: the case and the call, "K" and AX if the call gave a key
; ("-" if not), how often the program's INT 09h handler had run as the
; call returned, whether the BIOS's buffer was empty ("e") or held a key
; ("k") as that handler began ("." if it didn't run), and the interrupt
; flag after the call. README.md says what the cases are.
	org 100h
	mov dx,name0
	xor cx,cx
	mov ah,3Ch
	int 21h
	mov [log],ax
	mov ax,3509h
	int 21h
	mov word [old9],bx
	mov word [old9+2],es
	mov ax,351Ch
	int 21h
	mov word [old1c],bx
	mov word [old1c+2],es
	mov dx,int9
	mov ax,2509h
	int 21h
	mov dx,int1c
	mov ax,251Ch
	int 21h
	mov si,cases
next:	mov di,[si]
	or di,di
	jz over
	push si
	call flush
	pop si
	mov al,[si+4]
	mov [mode],al
	mov byte [count],0
	mov byte [held],'.'
	mov byte [inner],' '
	mov word [key],0
	mov byte [got],'-'
	push si
	test byte [si+5],1	; the key comes during the call
	jnz .later
	cli
	test byte [si+5],2	; IRQ 1 masked
	jz @f
	in al,21h
	or al,2
	out 21h,al
@@:	mov al,39h
	call inject
.wait:	in al,64h
	test al,1
	jz .wait
	mov cx,2000h		; longer than the controller takes to ask
@@:	in al,61h
	loop @b
	jmp .go
.later:	sti
	mov byte [ticks],3
.go:	call di
	pushf
	pop dx
	mov cl,[count]
	mov ch,[held]
	cli
	pop si
	mov [flags],dx
	mov [line_+16],ch
	add cl,'0'
	mov [line_+14],cl
	mov al,'0'
	test dh,2
	jz @f
	inc al
@@:	mov [line_+18],al
	mov al,[inner]
	mov [line_+20],al
	mov al,[got]
	mov [line_+7],al
	mov ax,[key]
	mov di,line_+9
	call hex
	; let the key through, and its break code
	mov byte [mode],0
	in al,21h
	and al,0FDh
	out 21h,al
	sti
	mov bx,[si+2]
	push si
	mov cx,7
	mov si,bx
	mov di,line_
	push cs
	pop es
	cld
	rep movsb
	mov dx,line_
	mov cx,23
	call write
	pop si
	test byte [si+5],2
	jz .n
	; the masked key, once IRQ 1 is let in
	mov cx,3
	call delay
	mov ah,1
	int 16h
	mov al,'-'
	jz @f
	mov al,'K'
@@:	mov [unm+13],al
	mov al,[count]
	add al,'0'
	mov [unm+15],al
	push si
	mov dx,unm
	mov cx,18
	call write
	pop si
.n:	add si,6
	jmp next
over:	call flush
	push ds
	lds dx,dword [old9]
	mov ax,2509h
	int 21h
	pop ds
	push ds
	lds dx,dword [old1c]
	mov ax,251Ch
	int 21h
	pop ds
	mov dx,t_done
	mov cx,6
	call write
	mov bx,[log]
	mov ah,3Eh
	int 21h
	mov ax,4C00h
	int 21h

; Let the key waiting through, let it go, and empty the BIOS's buffer.
flush:	mov byte [mode],0
	sti
	mov cx,2
	call delay
	mov al,0B9h
	call inject
	mov cx,2
	call delay
@@:	mov ah,1
	int 16h
	jz @f
	xor ah,ah
	int 16h
	jmp @b
@@:	ret
; Wait for CX ticks.
delay:	push es
	push ax
	xor ax,ax
	mov es,ax
.p:	mov ax,[es:46Ch]
@@:	cmp ax,[es:46Ch]
	je @b
	loop .p
	pop ax
	pop es
	ret
; AL comes from the keyboard.
inject:	push ax
@@:	in al,64h
	test al,2
	jnz @b
	mov al,0D2h
	out 64h,al
@@:	in al,64h
	test al,2
	jnz @b
	pop ax
	out 60h,al
	ret
write:	mov bx,[log]
	mov ah,40h
	int 21h
	ret
hex:	mov cx,4
.h:	rol ax,4
	push ax
	and al,15
	add al,'0'
	cmp al,'9'
	jbe @f
	add al,7
@@:	mov [di],al
	inc di
	pop ax
	loop .h
	ret

; The program's INT 09h handler. Mode 0 and 2 go on to the BIOS's, 1 takes
; the key itself. Mode 2 reads the scan code and asks INT 16h AH=01h first.
int9:	push ax
	push bx
	push ds
	push cs
	pop ds
	cmp byte [count],0
	jne .no
	mov byte [held],'e'
	push es
	xor bx,bx
	mov es,bx
	mov bx,[es:41Ah]
	cmp bx,[es:41Ch]
	pop es
	je .no
	mov byte [held],'k'
.no:	inc byte [count]
	cmp byte [mode],1
	je .take
	cmp byte [mode],2
	jne .on
	in al,60h
	mov ah,1
	int 16h
	mov byte [inner],'-'
	jz .on
	mov byte [inner],'K'
.on:	pop ds
	pop bx
	pop ax
	jmp dword [cs:old9]
.take:	in al,60h
	mov al,20h
	out 20h,al
	pop ds
	pop bx
	pop ax
	iret

; The timer's: after `ticks` of them, the key comes.
int1c:	cmp byte [cs:ticks],0
	je .out
	dec byte [cs:ticks]
	jnz .out
	push ax
	mov al,39h
	call inject
	pop ax
.out:	jmp dword [cs:old1c]

; The calls.
none:	ret
c1601:	mov ah,1
	int 16h
	jmp status
c1611:	mov ah,11h
	int 16h
status:	pushf
	jz @f
	mov [key],ax
	mov byte [got],'K'
@@:	popf
	ret
c1600:	mov ah,0
	int 16h
	jmp read
c1610:	mov ah,10h
	int 16h
read:	mov [key],ax
	mov byte [got],'K'
	ret
c210b:	mov ah,0Bh
	int 21h
	pushf
	cmp al,0
	je @f
	mov ah,0
	mov [key],ax
	mov byte [got],'K'
@@:	popf
	ret
c2106:	mov ah,6
	mov dl,0FFh
	int 21h
	pushf
	jz @f
	mov ah,0
	mov [key],ax
	mov byte [got],'K'
@@:	popf
	ret
c2107:	mov ah,7
	jmp dosread
c2108:	mov ah,8
dosread: int 21h
	mov ah,0
	jmp read

; The call, its name, the handler's mode, and how the key comes: bit 0
; during the call, bit 1 with IRQ 1 masked.
cases	dw none,a0
	db 0,0
	dw c1601,a1
	db 0,0
	dw c1611,a2
	db 0,0
	dw c1600,a3
	db 0,0
	dw c1610,a4
	db 0,0
	dw c210b,a5
	db 0,0
	dw c2106,a6
	db 0,0
	dw c2107,a7
	db 0,0
	dw c2108,a8
	db 0,0
	dw c1601,b1
	db 0,2
	dw c1611,b2
	db 0,2
	dw c210b,b3
	db 0,2
	dw c2106,b4
	db 0,2
	dw c1601,n1
	db 1,0
	dw c1611,n2
	db 1,0
	dw c210b,n3
	db 1,0
	dw c2106,n4
	db 1,0
	dw c1600,w1
	db 0,1
	dw c1610,w2
	db 0,1
	dw c2107,w3
	db 0,1
	dw c2108,w4
	db 0,1
	dw c1601,h1
	db 2,0
	dw c1600,h2
	db 2,0
	dw 0
a0	db 'off -- '
a1	db 'off 01 '
a2	db 'off 11 '
a3	db 'off 00 '
a4	db 'off 10 '
a5	db 'off 0B '
a6	db 'off 06 '
a7	db 'off 07 '
a8	db 'off 08 '
b1	db 'msk 01 '
b2	db 'msk 11 '
b3	db 'msk 0B '
b4	db 'msk 06 '
n1	db 'own 01 '
n2	db 'own 11 '
n3	db 'own 0B '
n4	db 'own 06 '
w1	db 'dur 00 '
w2	db 'dur 10 '
w3	db 'dur 07 '
w4	db 'dur 08 '
h1	db 'hdl 01 '
h2	db 'hdl 00 '
line_	db 'xxx xx - 0000 0 . 0  ',13,10
unm	db '    unmasked - 0',13,10
t_done	db 'done',13,10
name0	db 'KEY.TXT',0
mode	db 0
ticks	db 0
count	db 0
held	db 0
inner	db 0
got	db 0
key	dw 0
flags	dw 0
old9	dd 0
old1c	dd 0
log	dw 0
