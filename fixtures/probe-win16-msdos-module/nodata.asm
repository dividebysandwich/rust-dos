.286
_TEXT segment word public 'CODE'
assume cs:_TEXT
public libentry, marker
libentry proc far
    mov ax, 1
    retf
libentry endp
marker proc far
    mov ax, 1234h
    retf
marker endp
_TEXT ends
end libentry
