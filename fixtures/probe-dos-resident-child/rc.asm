; RC.COM: what DOS's memory holds after a program has started one that
; stays resident and has ended itself. One program under three names, by
; the first letter of its command tail:
;
;   c TAG    write the chain of memory blocks to C:\RC.TXT, under TAG
;   p LHXEC  be the parent: by L, link upper memory and set the strategy
;            to upper memory first (l) or only (o), or leave both (u);
;            with C, take all of upper memory but 2Fh paragraphs (b), or
;            start KIDX.EXE instead (x), or both (B); start KID.COM, which
;            stays by H (3: INT 21h AH=31h, 7: INT 27h), and which holds
;            a block of its own besides with X (m; s: only its own);
;            then end by E (4: AH=4Ch, 2: INT 20h, 0: AH=00h, 3: stay
;            resident by AH=31h)
;            with C a g, keep 384 KB, more than is free above the child
;   k HX     be that child
;   m        make a PSP in a block of its own (AH=26h), switch to it
;            (AH=50h) and end (AH=4Ch)
;   r        unlink upper memory and set the first-fit strategy, which DOS
;            keeps from one program to the next
;   e        write "done"
;
; Every resident copy hooks INT 60h to its own, with a mark behind the
; handler's address, so the chain's lines say whether INT 60h still leads
; to one that is whole.

	org 100h
	jmp start

mark	db 'RCKID'		; at 0103h in every copy
handler:
	iret

start:
	mov ax,cs
	mov ds,ax
	mov es,ax
	mov si,81h
	cld
skip:	lodsb
	cmp al,' '
	je skip
	cmp al,13
	je quit
	mov [role],al
	cmp al,'k'
	je args
	cmp al,'p'
	je args
	cmp al,'c'
	jne @f
	jmp chain
@@:	cmp al,'r'
	jne role_e
	mov ax,5801h
	xor bx,bx
	int 21h
	mov ax,5803h
	xor bx,bx
	int 21h
	jmp quit
role_e:	cmp al,'m'
	jne @f
	mov sp,stack_end
	mov bx,(stack_end+15)/16
	mov ah,4Ah
	int 21h
	mov bx,20h
	mov ah,48h
	int 21h
	mov dx,ax
	push ax
	mov ah,26h
	int 21h
	pop bx
	mov ah,50h
	int 21h
	jmp quit
@@:	cmp al,'e'
	jne quit
	call log_open
	mov dx,t_done
	call puts
	call log_close
quit:	mov ax,4C00h
	int 21h

args:	lodsb
	cmp al,' '
	je args
	mov di,arg
	mov cx,5
	stosb
	dec cx
	rep movsb
	cmp byte [role],'k'
	je kid

; ---- The parent ----
parent:	mov sp,stack_end	; a program that starts another shrinks
	mov bx,(stack_end-0+15)/16
	cmp byte [arg+4],'g'
	jne @f
	mov bx,6000h
@@:	mov ah,4Ah
	int 21h
	call log_open
	mov dx,t_parent
	call puts
	mov ax,cs
	call hex
	call links
	call log_close
	cmp byte [arg],'u'
	je unlinked
	mov ax,5803h
	mov bx,1
	int 21h
	jc nolink
	mov ax,5801h
	mov bx,80h
	cmp byte [arg],'o'
	jne @f
	mov bx,40h
@@:	int 21h
	jmp unlinked
nolink:	mov byte [arg],'!'
unlinked:
	mov al,[arg+1]
	mov [kidtail+3],al
	mov al,[arg+2]
	mov [kidtail+4],al
	mov al,[arg+4]
	and al,0DFh
	cmp al,'B'
	jne @f
	mov ax,5800h		; upper memory only, for the time
	int 21h
	push ax
	mov ax,5801h
	mov bx,40h
	int 21h
	mov bx,0FFFFh
	mov ah,48h
	int 21h
	sub bx,30h
	mov ah,48h
	int 21h
	pop bx
	mov ax,5801h
	int 21h
@@:	call log_open
	mov dx,t_most
	call puts
	mov bx,0FFFFh
	mov ah,48h
	int 21h
	mov ax,bx
	call hex
	call crlf
	call log_close
	mov [pblock+4],cs
	mov [pblock+8],cs
	mov [pblock+12],cs
	push cs
	pop es
	mov bx,pblock
	mov dx,kidname
	cmp byte [arg+4],'x'
	je @f
	cmp byte [arg+4],'B'
	jne exec
@@:	mov dx,kidxname
exec:
	mov ax,4B00h
	int 21h
	mov bx,cs
	mov ds,bx
	mov es,bx
	sbb cx,cx
	mov [failed],cx
	mov [error],ax
	mov ah,4Dh
	int 21h
	mov [code],ax
	call log_open
	mov dx,t_exec
	call puts
	mov ax,[failed]
	call hex
	mov ax,[error]
	cmp word [failed],0
	jne @f
	xor ax,ax
@@:	call hex
	mov dx,t_code
	call puts
	mov ax,[code]
	call hex
	call crlf
	call blocks
	call log_close
	mov al,[arg+3]
	cmp al,'2'
	jne @f
	int 20h
@@:	cmp al,'0'
	jne @f
	mov ah,0
	int 21h
@@:	cmp al,'3'
	jne @f
	mov dx,(stack_end+15)/16
	mov ax,3100h
	int 21h
@@:	mov ax,4C00h
	int 21h

; ---- The child ----
kid:	mov ax,2560h
	mov dx,handler
	int 21h
	mov sp,stack_end
	cmp byte [arg+1],'m'
	jne single
	mov bx,(stack_end+15)/16	; room for the block besides
	mov ah,4Ah
	int 21h
	mov bx,8
	mov ah,48h
	int 21h
single:	mov es,[2Ch]		; the environment goes back
	mov ah,49h
	int 21h
	cmp byte [arg],'7'
	je k27
	mov dx,20h
	mov ax,3107h
	int 21h
k27:	mov dx,200h
	int 27h

; ---- The chain ----
chain:	mov di,tag
@@:	lodsb
	cmp al,' '
	je @b
	cmp al,13
	je tagged
	stosb
	jmp @b
tagged:	mov byte [di],'$'
	call log_open
	mov dx,t_tag
	call puts
	mov dx,tag
	call puts
	mov dx,t_me
	call puts
	mov ax,cs
	call hex
	call links
	call blocks
	mov dx,t_int
	call puts
	xor ax,ax
	mov es,ax
	mov ax,[es:60h*4+2]
	call hex
	mov ax,[es:60h*4+2]
	mov es,ax
	mov si,mark
	mov di,mark
	mov cx,5
	repe cmpsb
	mov dx,t_whole
	je @f
	mov dx,t_gone
@@:	call puts
	call log_close
	mov ax,4C00h
	int 21h

; Whether upper memory is linked, and the allocation strategy.
links:	mov dx,t_link
	call puts
	mov ax,5802h
	int 21h
	mov ah,0
	call hex
	mov ax,5800h
	int 21h
	call hex
	jmp crlf

; Every block, with upper memory linked for the time: its segment, its
; owner, its size and its name.
blocks:	mov ax,5802h
	int 21h
	mov ah,0
	mov [linked],ax
	mov ax,5803h
	mov bx,1
	int 21h
	mov ah,52h
	int 21h
	mov ax,[es:bx-2]
	mov cx,60
next:	push cx
	mov es,ax
	mov [here],ax
	mov dx,t_block
	call puts
	mov al,[es:0]
	mov [sig],al
	mov dx,sig
	call puts
	mov ax,[here]
	call hex
	mov ax,[es:1]
	call hex
	mov ax,[es:3]
	call hex
	cmp word [es:1],9	; a program's name, while it is its own
	jb noname
	mov ax,[here]
	inc ax
	cmp ax,[es:1]
	jne noname
	mov di,8
	mov bx,name1
@@:	mov al,[es:di]
	cmp al,' '
	jbe @f
	cmp al,7Eh
	ja @f
	mov [bx],al
	inc bx
	inc di
	cmp di,16
	jb @b
@@:	mov byte [bx],'$'
	mov dx,name1
	call puts
noname:	call crlf
	mov ax,[here]
	add ax,[es:3]
	inc ax
	pop cx
	cmp byte [es:0],'M'
	loope next
	mov ax,5803h
	mov bx,[linked]
	int 21h
	push cs
	pop es
	ret

; ---- The log ----
log_open:
	mov ax,3D01h
	mov dx,logname
	int 21h
	jnc @f
	mov ah,3Ch
	xor cx,cx
	mov dx,logname
	int 21h
@@:	mov [log],ax
	mov bx,ax
	mov ax,4202h
	xor cx,cx
	xor dx,dx
	int 21h
	ret
log_close:
	mov bx,[log]
	mov ah,3Eh
	int 21h
	ret
puts:	push ax bx cx dx di es
	push cs
	pop es
	mov di,dx
	mov al,'$'
	mov cx,200
	repne scasb
	lea cx,[di-1]
	sub cx,dx
	mov bx,[log]
	mov ah,40h
	int 21h
	pop es di dx cx bx ax
	ret
crlf:	push dx
	mov dx,t_crlf
	call puts
	pop dx
	ret
hex:	push ax bx cx dx
	mov bx,digits
	mov cx,4
@@:	rol ax,4
	push ax
	and al,15
	add al,'0'
	cmp al,'9'
	jbe .d
	add al,7
.d:	mov [bx],al
	inc bx
	pop ax
	loop @b
	mov dx,digits
	call puts
	pop dx cx bx ax
	ret

logname	db 'C:\RC.TXT',0
kidname	db 'C:\RC\KID.COM',0
kidxname db 'C:\RC\KIDX.EXE',0
t_most	db 'largest $'
t_parent db 'parent $'
t_link	db 'linked, strategy $'
t_exec	db 'child: failed, error $'
t_code	db 'code $'
t_tag	db 13,10,'== $'
t_me	db 13,10,'me $'
t_int	db 'INT 60h at $'
t_whole	db 'whole',13,10,'$'
t_gone	db 'gone',13,10,'$'
t_block	db '  $'
t_done	db 13,10,'done',13,10,'$'
t_crlf	db 13,10,'$'
digits	db '0000 $'
sig	db 'M $'
kidtail	db 4,' k3s',13
	db 0
pblock	dw 0,kidtail,0,5Ch,0,6Ch,0

role	db 0
arg	rb 5
log	dw ?
failed	dw ?
error	dw ?
code	dw ?
here	dw ?
linked	dw ?
tag	rb 40
name1	rb 10
	rb 200h
	align 16
stack_end:
