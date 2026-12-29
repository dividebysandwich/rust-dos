; WIN.COM: does a call made with interrupts off, while the timer's
; interrupt waits, let that interrupt through before it returns?
; Per line: the call, ticks counted during it, the flag after it.
	org 100h
	mov dx,name0
	xor cx,cx
	mov ah,3Ch
	int 21h
	mov [log],ax
	mov si,calls
next:	mov di,[si]
	or di,di
	jz over
	xor ax,ax
	mov es,ax
	mov ax,[es:46Ch]
@@:	cmp ax,[es:46Ch]
	je @b
	cli
	mov al,0Ah
	out 20h,al
@@:	in al,20h
	test al,1
	jz @b
	mov ax,[es:46Ch]
	mov [tick],ax
	push si
	call di
	pop si
	pushf
	pop dx
	xor ax,ax
	mov es,ax
	mov cx,[es:46Ch]
	sti
	sub cx,[tick]
	add cl,'0'
	mov bx,[si+2]
	mov [bx+13],cl
	mov al,'0'
	test dh,2
	jz @f
	inc al
@@:	mov [bx+15],al
	mov dx,bx
	mov cx,18
	mov bx,[log]
	push si
	mov ah,40h
	int 21h
	pop si
	add si,4
	jmp next
over:	mov dx,t_done
	mov cx,6
	mov bx,[log]
	mov ah,40h
	int 21h
	mov ah,3Eh
	int 21h
	mov ax,4C00h
	int 21h
name0	db 'C:\WIN.TXT',0
t_done	db 'done',13,10
c0:	mov ah,0Bh
 int 21h
	ret
s0	db '21h AH=0Bh   ? ?',13,10
c1:	mov ah,6
 mov dl,0FFh
 int 21h
	ret
s1	db '21h AH=06h   ? ?',13,10
c2:	mov ah,2Ch
 int 21h
	ret
s2	db '21h AH=2Ch   ? ?',13,10
c3:	mov ah,2Ah
 int 21h
	ret
s3	db '21h AH=2Ah   ? ?',13,10
c4:	mov ah,30h
 int 21h
	ret
s4	db '21h AH=30h   ? ?',13,10
c5:	mov ax,3300h
 int 21h
	ret
s5	db '21h AH=33h   ? ?',13,10
c6:	mov ah,51h
 int 21h
	ret
s6	db '21h AH=51h   ? ?',13,10
c7:	mov ah,62h
 int 21h
	ret
s7	db '21h AH=62h   ? ?',13,10
c8:	mov ax,6400h
 int 21h
	ret
s8	db '21h AH=64h   ? ?',13,10
c9:	mov ax,3560h
 int 21h
	ret
s9	db '21h AH=35h   ? ?',13,10
c10:	mov ah,48h
 mov bx,0FFFFh
 int 21h
	ret
s10	db '21h AH=48h   ? ?',13,10
c11:	mov ah,19h
 int 21h
	ret
s11	db '21h AH=19h   ? ?',13,10
c12:	mov ax,4400h
 xor bx,bx
 int 21h
	ret
s12	db '21h AH=4400h ? ?',13,10
c13:	mov ah,3Fh
 mov bx,[log]
 xor cx,cx
 int 21h
	ret
s13	db '21h AH=3Fh   ? ?',13,10
c14:	mov ah,0FFh
 int 21h
	ret
s14	db '21h AH=FFh   ? ?',13,10
c15:	mov ah,1
 int 16h
	ret
s15	db '16h AH=01h   ? ?',13,10
c16:	mov ah,2
 int 16h
	ret
s16	db '16h AH=02h   ? ?',13,10
c17:	mov ax,3
 int 33h
	ret
s17	db '33h AX=3     ? ?',13,10
c18:	mov ah,0Fh
 int 10h
	ret
s18	db '10h AH=0Fh   ? ?',13,10
c19:	mov ah,0
 int 1Ah
	ret
s19	db '1Ah AH=0     ? ?',13,10
c20:	mov ax,1600h
 int 2Fh
	ret
s20	db '2Fh AX=1600h ? ?',13,10
c21:	nop
	ret
s21	db 'no call      ? ?',13,10
d0:	mov bx,cs
 mov ah,50h
 int 21h
	ret
e0	db '21h AH=50h   ? ?',13,10
d1:	mov ax,71FFh
 int 21h
	ret
e1	db '21h AH=71h   ? ?',13,10
d2:	mov ah,72h
 int 21h
	ret
e2	db '21h AH=72h   ? ?',13,10
d3:	mov ax,73FFh
 int 21h
	ret
e3	db '21h AH=73h   ? ?',13,10
d4:	mov ah,74h
 int 21h
	ret
e4	db '21h AH=74h   ? ?',13,10
d5:	mov ax,6C00h
 mov dx,0
 mov si,name0
 mov bx,0
 int 21h
	ret
e5	db '21h AH=6Ch   ? ?',13,10
d6:	mov ah,6Dh
 int 21h
	ret
e6	db '21h AH=6Dh   ? ?',13,10
calls	dw d0,e0,d1,e1,d2,e2,d3,e3,d4,e4,d5,e5,d6,e6,c0,s0,c1,s1,c2,s2,c3,s3,c4,s4,c5,s5,c6,s6,c7,s7,c8,s8,c9,s9,c10,s10,c11,s11,c12,s12,c13,s13,c14,s14,c15,s15,c16,s16,c17,s17,c18,s18,c19,s19,c20,s20,c21,s21,0
log	dw ?
tick	dw ?
