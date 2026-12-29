; WIN.COM: does a call made with interrupts off, while the timer's
; interrupt waits, let that interrupt through before it returns?
; Per line: the call, the ticks counted during it, the interrupt flag after
; it, and the InDOS flag as the timer's handler found it ("-" if the
; handler didn't run). A capital after that is the stack the handler ran on:
; "P" the program's, "D" another.
;
; Then every function with arguments that do no harm ("sweep"), the ones
; that let the tick in as a map, 16 to a line: "1" lets it in, "." doesn't,
; " " isn't tried. Then a long read, with the least and the most InDOS was
; at the ticks during it, and InDOS in and after a child program.
	org 100h
	cmp byte [80h],2
	jne main
	mov ah,34h
	int 21h
	mov cl,[es:bx]
	push cs
	pop es
	push cx
	call arm
	pop cx
	mov al,cl
	mov ah,4Ch
	cmp byte [82h],'C'
	je @f
	mov ah,31h
	mov dx,20h
	cmp byte [82h],'K'
	je @f
	int 20h
@@:	int 21h
main:
	mov dx,name0
	xor cx,cx
	mov ah,3Ch
	int 21h
	mov [log],ax
	mov ah,34h		; where the InDOS flag is
	int 21h
	mov [indos],bx
	mov [indos+2],es
	mov ax,3508h
	int 21h
	mov [old],bx
	mov [old+2],es
	mov dx,timer
	mov ax,2508h
	int 21h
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
	mov byte [seen],'-'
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
	mov al,[seen]
	mov [bx+17],al
	mov al,[stack_]
	mov [bx+19],al
	mov dx,bx
	mov cx,22
	mov bx,[log]
	push si
	mov ah,40h
	int 21h
	pop si
	add si,4
	jmp next
over:	mov ax,2508h
	mov dx,timer
	int 21h
	call sweep
	call long
	jmp child
over2:	push ds
	lds dx,dword [old]
	mov ax,2508h
	int 21h
	pop ds
	mov dx,t_done
	mov cx,6
	mov bx,[log]
	mov ah,40h
	int 21h
	mov ah,3Eh
	int 21h
	mov ax,4C00h
	int 21h
; The timer's handler: keeps the InDOS flag as it finds it. With `nest` set
; it acknowledges the tick through the old handler, and then does with
; interrupts off, inside the handler, what the program does otherwise.
timer:	push ax
	push bx
	push es
	les bx,dword [cs:indos]
	mov al,[es:bx]
	add al,'0'
	mov [cs:seen],al
	cmp al,[cs:least]
	jae @f
	mov [cs:least],al
@@:	cmp al,[cs:most]
	jbe @f
	mov [cs:most],al
@@:	mov ax,ss
	mov bx,cs
	cmp ax,bx
	mov al,'P'
	je @f
	mov al,'D'
@@:	mov [cs:stack_],al
	pop es
	pop bx
	pop ax
	cmp byte [cs:nest],1
	jne @f
	mov byte [cs:nest],2
	pushf
	call dword [cs:old]
	cli
	push ax
	mov al,0Ah
	out 20h,al
wait8:	in al,20h
	test al,1
	jz wait8
	mov ah,0Bh
	int 21h
	pop ax
	iret
@@:	jmp dword [cs:old]
; Wait until a tick waits, with interrupts off.
arm:	xor ax,ax
	mov es,ax
	sti
	mov ax,[es:46Ch]
@@:	cmp ax,[es:46Ch]
	je @b
	cli
	mov al,0Ah
	out 20h,al
@@:	in al,20h
	test al,1
	jz @b
	mov byte [seen],'-'
	ret
write:	mov bx,[log]
	mov ah,40h
	int 21h
	ret
sweep:	mov dx,t_sweep
	mov cx,7
	call write
	xor bp,bp
.next:	mov ax,bp
	mov si,kinds
	add si,ax
	mov al,[si]
	mov di,row
	mov bx,bp
	and bx,15
	mov byte [di+bx],' '
	cmp al,' '
	je .done
	mov [kind],al
	push ax
	call arm
	pop cx			; CL: the kind
	push bp
	mov ax,bp
	mov ah,al
	mov al,0FEh		; a subfunction that DOS doesn't have
	cmp cl,'g'
	jne @f
	mov al,0		; what gets, gets
@@:	mov bx,0FFFFh		; no block, no handle, too much memory
	mov es,bx
	dec bx
	xor cx,cx
	mov si,noname
	mov di,si
	mov dx,si		; also a character, and the drive C: in DL
	mov dl,3
	cmp byte [kind],'d'
	je @f
	mov dx,si
@@:	int 21h
	pop bp
	push cs
	pop ds
	push cs
	pop es
	mov al,[seen]
	cli
	mov ah,'.'
	cmp al,'-'
	je @f
	mov ah,'1'
@@:	sti
	mov bx,bp
	and bx,15
	mov [row+bx],ah
.done:	inc bp
	test bp,15
	jnz .next2
	push bp
	mov dx,row
	mov cx,18
	call write
	pop bp
.next2:	cmp bp,100h
	jb .next
	ret
long:	mov ax,3D00h
	mov dx,bigfile
	int 21h
	jc .no
	mov bx,ax
	xor ax,ax
	mov es,ax
	mov byte [least],'9'
	mov byte [most],'0'
	mov ax,[es:46Ch]
	mov [ticks],ax
	mov cx,40
.again:	push cx
	cli
	mov ax,4200h
	xor cx,cx
	xor dx,dx
	int 21h
	mov ah,3Fh
	mov cx,8000h
	mov dx,buffer
	int 21h
	pop cx
	loop .again
	mov ax,[es:46Ch]
	sub ax,[ticks]
	push cs
	pop es
	aam
	add ax,'00'
	mov [t_long+10],ah
	mov [t_long+11],al
	mov al,[least]
	mov [t_long+13],al
	mov al,[most]
	mov [t_long+15],al
	sti
	mov ah,3Eh
	int 21h
	mov dx,t_long
	mov cx,18
	call write
.no:	ret
; A child that ends with its InDOS flag as the exit code, by 4Ch and by
; staying resident, each with a tick that waits.
child:	mov sp,stack_top
	push cs
	pop es
	mov bx,(ends+15)/16
	mov ah,4Ah
	int 21h
	mov si,kidargs
.kid:	mov [block_+2],si
	mov word [block_+4],cs
	mov ax,4B00h
	mov bx,block_
	mov dx,self
	push si
	int 21h
	push cs
	pop ds
	push cs
	pop es
	mov ah,4Dh
	int 21h
	pop si
	add al,'0'
	mov [t_kid+9],al
	mov al,[si+2]
	mov [t_kid+6],al
	les bx,dword [indos]
	mov al,[es:bx]
	add al,'0'
	mov [t_kid+11],al
	push cs
	pop es
	push si
	mov dx,t_kid
	mov cx,14
	call write
	pop si
	add si,4
	cmp si,kidargs+12
	jb .kid
	jmp over2
name0	db 'C:\WIN.TXT',0
kinds	db '  d          gd ',\
	'        xg  dxx ',\
	'x         g g  g',\
	'g dgggdg xxxxxxx',\
	'xxxxxxx xxx  gxx',\
	' gg g xxggxxx   ',\
	' xgx xgxx xxx xx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx',\
	'xxxxxxxxxxxxxxxx'
noname	db 'C:\NODIR\NOFILE',0
	rb 80
kind	db 0
row	db '                ',13,10
t_sweep	db 'sweep',13,10
bigfile	db 'C:\COMMAND.COM',0
t_long	db 'long read ?? ? ?',13,10
self	db 'C:\WIN.COM',0
kidargs	db 2,' C',13,2,' K',13,2,' T',13
t_kid	db 'child ?  ? ?',13,10
block_	dw 0,0,0,5Ch,0,6Ch,0
t_done	db 'done',13,10
c0:	mov ah,0Bh
 int 21h
	ret
s0	db '21h AH=0Bh   ? ? ? ?',13,10
c1:	mov ah,6
 mov dl,0FFh
 int 21h
	ret
s1	db '21h AH=06h   ? ? ? ?',13,10
c2:	mov ah,2Ch
 int 21h
	ret
s2	db '21h AH=2Ch   ? ? ? ?',13,10
c3:	mov ah,2Ah
 int 21h
	ret
s3	db '21h AH=2Ah   ? ? ? ?',13,10
c4:	mov ah,30h
 int 21h
	ret
s4	db '21h AH=30h   ? ? ? ?',13,10
c5:	mov ax,3300h
 int 21h
	ret
s5	db '21h AH=33h   ? ? ? ?',13,10
c6:	mov ah,51h
 int 21h
	ret
s6	db '21h AH=51h   ? ? ? ?',13,10
c7:	mov ah,62h
 int 21h
	ret
s7	db '21h AH=62h   ? ? ? ?',13,10
c8:	mov ax,6400h
 int 21h
	ret
s8	db '21h AH=64h   ? ? ? ?',13,10
c9:	mov ax,3560h
 int 21h
	ret
s9	db '21h AH=35h   ? ? ? ?',13,10
c10:	mov ah,48h
 mov bx,0FFFFh
 int 21h
	ret
s10	db '21h AH=48h   ? ? ? ?',13,10
c11:	mov ah,19h
 int 21h
	ret
s11	db '21h AH=19h   ? ? ? ?',13,10
c12:	mov ax,4400h
 xor bx,bx
 int 21h
	ret
s12	db '21h AH=4400h ? ? ? ?',13,10
c13:	mov ah,3Fh
 mov bx,[log]
 xor cx,cx
 int 21h
	ret
s13	db '21h AH=3Fh   ? ? ? ?',13,10
c14:	mov ah,0FFh
 int 21h
	ret
s14	db '21h AH=FFh   ? ? ? ?',13,10
c15:	mov ah,1
 int 16h
	ret
s15	db '16h AH=01h   ? ? ? ?',13,10
c16:	mov ah,2
 int 16h
	ret
s16	db '16h AH=02h   ? ? ? ?',13,10
c17:	mov ax,3
 int 33h
	ret
s17	db '33h AX=3     ? ? ? ?',13,10
c18:	mov ah,0Fh
 int 10h
	ret
s18	db '10h AH=0Fh   ? ? ? ?',13,10
c19:	mov ah,0
 int 1Ah
	ret
s19	db '1Ah AH=0     ? ? ? ?',13,10
c20:	mov ax,1600h
 int 2Fh
	ret
s20	db '2Fh AX=1600h ? ? ? ?',13,10
c21:	nop
	ret
s21	db 'no call      ? ? ? ?',13,10
d0:	mov bx,cs
 mov ah,50h
 int 21h
	ret
e0	db '21h AH=50h   ? ? ? ?',13,10
d1:	mov ax,71FFh
 int 21h
	ret
e1	db '21h AH=71h   ? ? ? ?',13,10
d2:	mov ah,72h
 int 21h
	ret
e2	db '21h AH=72h   ? ? ? ?',13,10
d3:	mov ax,73FFh
 int 21h
	ret
e3	db '21h AH=73h   ? ? ? ?',13,10
d4:	mov ah,74h
 int 21h
	ret
e4	db '21h AH=74h   ? ? ? ?',13,10
d5:	mov ax,6C00h
 mov dx,0
 mov si,name0
 mov bx,0
 int 21h
	ret
e5	db '21h AH=6Ch   ? ? ? ?',13,10
d6:	mov ah,6Dh
 int 21h
	ret
e6	db '21h AH=6Dh   ? ? ? ?',13,10
f0:	mov ax,3D00h
 mov dx,nofile
 int 21h
	ret
g0	db '21h AH=3Dh   ? ? ? ?',13,10
f1:	mov ah,3Eh
 mov bx,0FFFEh
 int 21h
	ret
g1	db '21h AH=3Eh   ? ? ? ?',13,10
f2:	mov ah,49h
 mov bx,0FFFFh
 mov es,bx
 int 21h
	ret
g2	db '21h AH=49h   ? ? ? ?',13,10
f3:	mov ah,34h
 int 21h
	ret
g3	db '21h AH=34h   ? ? ? ?',13,10
f4:	mov ax,2560h
 xor dx,dx
 int 21h
	ret
g4	db '21h AH=25h   ? ? ? ?',13,10
f5:	mov ah,0Dh
 int 21h
	ret
g5	db '21h AH=0Dh   ? ? ? ?',13,10
f6:	mov ah,18h
 int 21h
	ret
g6	db '21h AH=18h   ? ? ? ?',13,10
f7:	push ds
 mov ah,32h
 mov dl,0FFh
 int 21h
 pop ds
	ret
g7	db '21h AH=32h   ? ? ? ?',13,10
f8:	mov ax,3306h
 int 21h
	ret
g8	db '21h AH=3306h ? ? ? ?',13,10
f9:	push ds
 push es
 mov ah,59h
 xor bx,bx
 int 21h
 pop es
 pop ds
	ret
g9	db '21h AH=59h   ? ? ? ?',13,10
f10:	int 28h
	ret
g10	db 'INT 28h      ? ? ? ?',13,10
f11:	mov byte [nest],1
 sti
 nop
 nop
@@:	cmp byte [nest],2
 jne @b
 cli
	ret
g11	db 'in handler   ? ? ? ?',13,10
; Which handler gets the tick that waits while AH=25h hooks INT 08h: the
; new one marks it "N", and passes it on.
h0:	mov ax,2508h
	mov dx,newint
	int 21h
	ret
j0	db '21h 25 hook  ? ? ? ?',13,10
; And with the old handler put back while a tick waits.
h1:	mov ax,2508h
	mov dx,timer
	int 21h
	ret
j1	db '21h 25 undo  ? ? ? ?',13,10
; The caller has interrupts on: STI right before INT 21h, so that the tick
; still waits as the call is made.
k0_:	mov ah,0Bh
	sti
	int 21h
	cli
	ret
l0_	db 'sti AH=0Bh   ? ? ? ?',13,10
k1_:	mov ax,2508h
	mov dx,newint
	sti
	int 21h
	cli
	ret
l1_	db 'sti 25 hook  ? ? ? ?',13,10
newint:	mov byte [cs:seen],'N'
	jmp dword [cs:old]
nofile	db 'C:\NOFILE.XYZ',0
calls	dw d0,e0,d1,e1,d2,e2,d3,e3,d4,e4,d5,e5,d6,e6,c0,s0,c1,s1,c2,s2,c3,s3,c4,s4,c5,s5,c6,s6,c7,s7,c8,s8,c9,s9,c10,s10,c11,s11,c12,s12,c13,s13,c14,s14,c15,s15,c16,s16,c17,s17,c18,s18,c19,s19,c20,s20,c21,s21,f0,g0,f1,g1,f2,g2,f3,g3,f4,g4,f5,g5,f6,g6,f7,g7,f8,g8,f9,g9,f10,g10,f11,g11,h0,j0,h1,j1,k0_,l0_,k1_,l1_,0
log	dw ?
tick	dw ?
indos	dw ?,?
old	dw ?,?
seen	db ?
least	db ?
most	db ?
stack_	db ?
nest	db 0
ticks	dw ?
	rb 200h
stack_top:
ends:
buffer:
