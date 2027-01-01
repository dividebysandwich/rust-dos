; KEY2.COM: more cases of KEY.COM's question (key.asm): when do INT 16h and
; INT 21h see a key that the keyboard sent? README.md says what the cases
; and the columns are.
	org 100h
	mov dx,name0
	xor cx,cx
	mov ah,3Ch
	int 21h
	mov [log],ax
; The processor's mode, whose INT 16h and 21h these are, and the keyboard
; controller's command byte as the program before left it.
	smsw ax
	and al,1
	add al,'0'
	mov [h_pe],al
	pushf
	pop ax
	mov al,ah
	shr al,4
	and al,3
	add al,'0'
	mov [h_iopl],al
	push es
	xor ax,ax
	mov es,ax
	mov ax,[es:16h*4+2]
	mov di,h_16
	call hex
	mov ax,[es:16h*4]
	mov di,h_16+5
	call hex
	mov ax,[es:21h*4+2]
	mov di,h_21
	call hex
	mov ax,[es:21h*4]
	mov di,h_21+5
	call hex
	pop es
	cli
	mov al,20h
	call command
@@:	in al,64h
	test al,1
	jz @b
	in al,60h
	mov ah,0
	mov di,h_cmd
	call hex
	mov al,45h
	call setcmd
	sti
	mov dx,head
	mov cx,head_end-head
	call write
	mov ax,3509h
	int 21h
	mov word [old9],bx
	mov word [old9+2],es
	mov ax,351Ch
	int 21h
	mov word [old1c],bx
	mov word [old1c+2],es
	push cs
	pop es
	mov dx,int9
	mov ax,2509h
	int 21h
	mov dx,int1c
	mov ax,251Ch
	int 21h
	mov dx,int23
	mov ax,2523h
	int 21h

	mov si,cases
next:	mov di,[si]
	or di,di
	jz over
	push si
	call flush
	pop si
	push si
	mov byte [mode],0
	mov byte [count],0
	mov byte [held],'.'
	mov byte [got],'-'
	mov byte [late],'n'
	mov byte [breaks],'0'
	mov byte [atbreak],'.'
	mov word [key],0
	mov bx,[si+2]
	mov [act],0
	jmp word [si+4]
ready:	pop si
	push si
	call word [si]
	pushf
	pop dx
	cli
	pop si
	mov byte [ticks],0
	mov al,'0'
	test dh,2
	jz @f
	inc al
@@:	mov [l_if],al
	mov al,[count]
	add al,'0'
	mov [l_count],al
	mov al,[got]
	mov [l_got],al
	mov al,[late]
	mov [l_late],al
	mov al,[breaks]
	mov [l_brk],al
	mov al,[atbreak]
	mov [l_brk+1],al
	mov ax,[key]
	mov di,l_key
	call hex
	push si
	mov si,[si+2]
	mov di,line_
	mov cx,9
	push cs
	pop es
	cld
	rep movsb
	; the mask and the controller as they were
	in al,21h
	and al,0FDh
	out 21h,al
	mov byte [mode],0
	sti
	mov dx,line_
	mov cx,line_end-line_
	call write
	pop si
	add si,6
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

; How each case begins. The call follows.
; The key waits at the controller, interrupts off.
s_off:	mov al,39h
s_key:	cli
	call inject
	call settle
	jmp ready
; The same with Enter.
s_ent:	mov al,1Ch
	jmp s_key
; The same with C, Ctrl held.
s_brk:	sti
	mov al,1Dh
	call inject
	mov cx,2
	call delay
	mov byte [count],0
	mov al,2Eh
	jmp s_key
; The key waits with IRQ 1 masked; 6 ticks later the mask goes.
s_msk:	cli
	in al,21h
	or al,2
	out 21h,al
	mov al,39h
	call inject
	call settle
	mov word [act],unmask
	mov byte [ticks],6
	sti
	jmp ready
; The handler keeps the key; 6 ticks later another comes that goes on.
s_own:	cli
	mov byte [mode],1
	mov al,39h
	call inject
	call settle
	mov word [act],again
	mov byte [ticks],6
	sti
	jmp ready
; A call with interrupts off that lets the key in, its answer dropped; the
; case is the one after it, with interrupts off again.
s_two:	cli
	mov al,39h
	call inject
	call settle
	pop si
	push si
	call word [si]
	mov word [key],0
	mov byte [got],'-'
	cli
	jmp ready
; The key is in the BIOS's buffer already, interrupts off.
s_buf:	sti
	mov al,39h
	call inject
	mov cx,2
	call delay
	cli
	jmp ready
; The key comes while the keyboard's interrupt is off at the controller
; (bit 0 of its command byte), which then goes on.
s_irq:	cli
	mov al,44h
	call setcmd
	sti
	mov al,39h
	call inject
	mov cx,3
	call delay
	mov al,[count]
	add al,'0'
	mov [late],al		; the handler's runs until then
	cli
	mov al,45h
	call setcmd
	sti
	mov cx,3
	call delay
	jmp ready

settle:	in al,64h
	test al,1
	jz settle
	mov cx,2000h		; longer than the controller takes to ask
@@:	in al,61h
	loop @b
	ret
command: push ax
@@:	in al,64h
	test al,2
	jnz @b
	pop ax
	out 64h,al
	ret
setcmd:	push ax
	mov al,60h
	call command
@@:	in al,64h
	test al,2
	jnz @b
	pop ax
	out 60h,al
	ret

; Let the key waiting through, let it go, and empty the BIOS's buffer.
flush:	mov byte [mode],0
	sti
	mov cx,2
	call delay
	mov al,0B9h
	call inject
	mov cx,2
	call delay
	mov al,9Dh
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

; The INT 09h handler: mode 1 keeps the key.
int9:	push ax
	push ds
	push cs
	pop ds
	inc byte [count]
	cmp byte [mode],1
	je .take
	pop ds
	pop ax
	jmp dword [cs:old9]
.take:	in al,60h
	mov al,20h
	out 20h,al
	pop ds
	pop ax
	iret

; Ctrl+C: how often, and the INT 09h handler's runs at the first.
int23:	push ax
	cmp byte [cs:breaks],'0'
	jne @f
	mov al,[cs:count]
	add al,'0'
	mov [cs:atbreak],al
@@:	inc byte [cs:breaks]
	pop ax
	iret

; The timer's: after `ticks` of them, `act` runs.
int1c:	cmp byte [cs:ticks],0
	je .out
	dec byte [cs:ticks]
	jnz .out
	push ax
	push ds
	push cs
	pop ds
	mov byte [late],'y'
	call [act]
	pop ds
	pop ax
.out:	jmp dword [cs:old1c]
unmask:	in al,21h
	and al,0FDh
	out 21h,al
	ret
again:	mov byte [mode],0
	mov al,39h
	jmp inject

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

c2101:	mov ah,1
	jmp dosread
c210a:	mov dx,inbuf
	mov byte [inbuf+1],0
	mov ah,0Ah
	int 21h
	mov ax,word [inbuf+1]
	jmp read
c213f:	xor bx,bx
	mov cx,8
	mov dx,inbuf+2
	mov ah,3Fh
	int 21h
	jmp read
c4406:	xor bx,bx
	mov ax,4406h
	int 21h
	pushf
	cmp al,0
	je @f
	mov ah,0
	mov [key],ax
	mov byte [got],'K'
@@:	popf
	ret
c0c06:	mov ax,0C06h
	mov dl,0FFh
	int 21h
	pushf
	jz @f
	mov ah,0
	mov [key],ax
	mov byte [got],'K'
@@:	popf
	ret

; The call, its name, and how the case begins.
cases:
	dw c2101,m0,s_off
	dw c4406,m1,s_off
	dw c0c06,m2,s_off
	dw c210a,m3,s_ent
	dw c213f,m4,s_ent
	dw c1600,m5,s_msk
	dw c1610,m6,s_msk
	dw c2107,m7,s_msk
	dw c2108,m8,s_msk
	dw c2101,m9,s_msk
	dw c1600,m10,s_own
	dw c1610,m11,s_own
	dw c2107,m12,s_own
	dw c2108,m13,s_own
	dw c2101,m14,s_own
	dw c1601,m15,s_two
	dw c1611,m16,s_two
	dw c210b,m17,s_two
	dw c2106,m18,s_two
	dw c1601,m19,s_buf
	dw c1611,m20,s_buf
	dw c1600,m21,s_buf
	dw c1610,m22,s_buf
	dw c210b,m23,s_buf
	dw c2106,m24,s_buf
	dw c210b,m25,s_brk
	dw c1601,m26,s_irq
	dw 0
m0 	db 'off 2101 '
m1 	db 'off 4406 '
m2 	db 'off 0C06 '
m3 	db 'ent 210A '
m4 	db 'ent 213F '
m5 	db 'msk 1600 '
m6 	db 'msk 1610 '
m7 	db 'msk 2107 '
m8 	db 'msk 2108 '
m9 	db 'msk 2101 '
m10	db 'own 1600 '
m11	db 'own 1610 '
m12	db 'own 2107 '
m13	db 'own 2108 '
m14	db 'own 2101 '
m15	db 'two 1601 '
m16	db 'two 1611 '
m17	db 'two 210B '
m18	db 'two 2106 '
m19	db 'buf 1601 '
m20	db 'buf 1611 '
m21	db 'buf 1600 '
m22	db 'buf 1610 '
m23	db 'buf 210B '
m24	db 'buf 2106 '
m25	db 'brk 210B '
m26	db 'irq 1601 '
head	db 'PE '
h_pe	db '0 IOPL '
h_iopl	db '0 INT16 '
h_16	db '0000:0000 INT21 '
h_21	db '0000:0000 command byte '
h_cmd	db '0000',13,10
head_end:
line_	db '         '
l_got	db '- '
l_key	db '0000 '
l_count	db '0 '
l_if	db '0 '
l_late	db 'n '
l_brk	db '0.',13,10
line_end:
t_done	db 'done',13,10
name0	db 'KEY2.TXT',0
inbuf	db 8,0
	rb 16
mode	db 0
ticks	db 0
count	db 0
held	db 0
got	db 0
late	db 0
breaks	db 0
atbreak	db 0
act	dw 0
key	dw 0
old9	dd 0
old1c	dd 0
log	dw 0
