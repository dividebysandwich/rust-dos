; The level 0 part of PRB0.EXE, which asks Windows 98 SE's VMM and
; VWIN32 what their services give. RunRing0(buffer) points the IDT's
; gate 5 at Handler for a moment, as Windows 9x lets level 3 code do,
; and runs INT 5: Handler runs Probe at level 0, which writes to the
; buffer one dword per value: a tag, then the values the call gave.
; RunRing0 gives the bytes written.
        .386p
        .model flat

VMMCALL macro service
        int     20h
        dd      service
endm

; VMM's services (VxD 1) and VWIN32's (VxD 2Ah).
HEAPALLOCATE    equ 0001004Fh
HEAPREALLOCATE  equ 00010050h
HEAPFREE        equ 00010051h
HEAPGETSIZE     equ 00010052h
LISTCREATE      equ 0001009Bh
LISTDESTROY     equ 0001009Ch
LISTALLOCATE    equ 0001009Dh
LISTATTACH      equ 0001009Eh
LISTATTACHTAIL  equ 0001009Fh
LISTINSERT      equ 000100A0h
LISTREMOVE      equ 000100A1h
LISTDEALLOCATE  equ 000100A2h
LISTGETFIRST    equ 000100A3h
LISTGETNEXT     equ 000100A4h
LISTREMOVEFIRST equ 000100A5h
GETCURTHREAD    equ 00010108h
GETSYSVMHANDLE  equ 00010003h
GETCURVMHANDLE  equ 00010001h
VWIN32_0D       equ 002A000Dh

; Write a tag, then EAX, ESI and the flags as the call left them.
REC     macro tag
        pushfd
        mov     dword ptr [edi], tag
        mov     [edi+4], eax
        mov     [edi+8], esi
        pop     dword ptr [edi+12]
        add     edi, 16
endm

; Write a tag and the 4 dwords at [reg-8].
DUMP    macro tag, reg
        push    ecx
        push    edx
        mov     edx, reg
        mov     dword ptr [edi], tag
        mov     ecx, [edx-8]
        mov     [edi+4], ecx
        mov     ecx, [edx-4]
        mov     [edi+8], ecx
        mov     ecx, [edx]
        mov     [edi+12], ecx
        mov     ecx, [edx+4]
        mov     [edi+16], ecx
        add     edi, 20
        pop     edx
        pop     ecx
endm

_DATA   segment dword public use32 'DATA'
list1   dd      0
list2   dd      0
nodes   dd      8 dup (0)
outbuf  dd      0
count   dd      0
idtr    df      0
old0    dd      0
old1    dd      0
_DATA   ends

_TEXT   segment dword public use32 'CODE'
        assume  cs:_TEXT, ds:_DATA, es:_DATA

        public  RunRing0_
; Watcom's register convention: the buffer in EAX, the count back in EAX.
RunRing0_ proc near
        push    ebx
        mov     outbuf, eax
        sidt    idtr
        mov     ebx, dword ptr idtr+2
        add     ebx, 5*8
        mov     eax, [ebx]
        mov     old0, eax
        mov     eax, [ebx+4]
        mov     old1, eax
        mov     eax, offset Handler
        mov     [ebx], ax
        mov     word ptr [ebx+2], 28h
        mov     word ptr [ebx+4], 0EE00h
        shr     eax, 16
        mov     [ebx+6], ax
        int     5
        mov     eax, old0
        mov     [ebx], eax
        mov     eax, old1
        mov     [ebx+4], eax
        mov     eax, count
        pop     ebx
        ret
RunRing0_ endp

Handler proc near
        pushad
        push    ds
        push    es
        mov     ax, 30h
        mov     ds, ax
        mov     es, ax
        sti
        mov     edi, outbuf
        push    edi
        call    Probe
        pop     ebx
        sub     edi, ebx
        mov     count, edi
        cli
        pop     es
        pop     ds
        popad
        iretd
Handler endp

; The calls, with EDI the output. Keeps nothing in registers.
Probe   proc near
        ; VWIN32's service 0Dh, twice, and the thread and VM handles.
        VMMCALL VWIN32_0D
        REC     'PH1 '
        VMMCALL VWIN32_0D
        REC     'PH2 '
        ; Get_Cur_Thread_Handle gives EDI.
        push    edi
        VMMCALL GETCURTHREAD
        mov     eax, edi
        pop     edi
        REC     'THR '
        VMMCALL GETSYSVMHANDLE
        mov     eax, ebx
        REC     'SVM '

        ; _HeapAllocate of sizes 1, 3, 16, 100, 4096 and 65536, flags 0
        ; (no HEAPZEROINIT): the address and the size _HeapGetSize gives.
        irp     n, <1, 3, 16, 100, 4096, 65536>
        push    0
        push    n
        VMMCALL HEAPALLOCATE
        add     esp, 8
        REC     'HA  '
        mov     [edi-8], eax
        or      eax, eax
        jz      @F
        push    eax
        push    0
        push    eax
        VMMCALL HEAPGETSIZE
        add     esp, 8
        REC     'HGS '
        pop     eax
        push    eax
        push    0
        push    eax
        VMMCALL HEAPFREE
        add     esp, 8
        REC     'HF  '
        pop     eax
@@:
        endm

        ; A block of 64 filled with 55h and freed, then one of 64 with
        ; flags 0 and one with HEAPZEROINIT (1): their first dwords.
        push    0
        push    64
        VMMCALL HEAPALLOCATE
        add     esp, 8
        REC     'HB1 '
        mov     ebx, eax
        push    edi
        mov     edi, ebx
        mov     ecx, 16
        mov     eax, 55555555h
        cld
        rep stosd
        pop     edi
        push    0
        push    ebx
        VMMCALL HEAPFREE
        add     esp, 8
        push    0
        push    64
        VMMCALL HEAPALLOCATE
        add     esp, 8
        mov     ebx, eax
        mov     esi, [eax]
        REC     'HB2 '
        push    0
        push    ebx
        VMMCALL HEAPFREE
        add     esp, 8
        push    1
        push    64
        VMMCALL HEAPALLOCATE
        add     esp, 8
        mov     ebx, eax
        mov     esi, [eax]
        REC     'HZ  '

        ; _HeapReAllocate of it to 200, then to 16: the addresses and
        ; sizes; then _HeapFree, and the size of a freed block's address.
        push    0
        push    200
        push    ebx
        VMMCALL HEAPREALLOCATE
        add     esp, 12
        REC     'HR1 '
        mov     ebx, eax
        push    0
        push    ebx
        VMMCALL HEAPGETSIZE
        add     esp, 8
        REC     'HRS '
        push    0
        push    16
        push    ebx
        VMMCALL HEAPREALLOCATE
        add     esp, 12
        REC     'HR2 '
        mov     ebx, eax
        push    0
        push    ebx
        VMMCALL HEAPFREE
        add     esp, 8
        REC     'HFR '

        ; Lists: one of 12-byte nodes, flags 0, and one with
        ; LF_USE_HEAP (2). Each call's EAX, ESI and flags.
        mov     eax, 0
        mov     ecx, 12
        VMMCALL LISTCREATE
        REC     'LC  '
        mov     list1, esi
        DUMP    'LCD ', esi
        irp     i, <0, 1, 2, 3>
        mov     esi, list1
        VMMCALL LISTALLOCATE
        REC     'LA  '
        mov     nodes[i*4], eax
        DUMP    'LAD ', eax
        endm
        mov     esi, list1
        VMMCALL LISTGETFIRST
        REC     'LGF0'
        ; Attach 0, attach 1 (at the head), attach 2 at the tail, insert
        ; 3 after 1.
        mov     esi, list1
        mov     eax, nodes[0]
        VMMCALL LISTATTACH
        REC     'LAT0'
        mov     esi, list1
        mov     eax, nodes[4]
        VMMCALL LISTATTACH
        REC     'LAT1'
        mov     esi, list1
        mov     eax, nodes[8]
        VMMCALL LISTATTACHTAIL
        REC     'LTT2'
        mov     esi, list1
        mov     eax, nodes[12]
        mov     ecx, nodes[4]
        VMMCALL LISTINSERT
        REC     'LIN3'
        mov     eax, list1
        DUMP    'LCD ', eax
        irp     i, <0, 1, 2, 3>
        mov     eax, nodes[i*4]
        DUMP    'LND ', eax
        endm
        ; Walk it.
        mov     esi, list1
        VMMCALL LISTGETFIRST
        REC     'LGF '
        irp     i, <0, 1, 2, 3>
        mov     esi, list1
        VMMCALL LISTGETNEXT
        REC     'LGN '
        endm
        ; Remove 3, then 3 again (not in the list), remove the first.
        mov     esi, list1
        mov     eax, nodes[12]
        VMMCALL LISTREMOVE
        REC     'LRM3'
        mov     esi, list1
        mov     eax, nodes[12]
        VMMCALL LISTREMOVE
        REC     'LRMX'
        mov     esi, list1
        VMMCALL LISTREMOVEFIRST
        REC     'LRF '
        mov     esi, list1
        VMMCALL LISTREMOVEFIRST
        REC     'LRF '
        mov     esi, list1
        VMMCALL LISTREMOVEFIRST
        REC     'LRF '
        mov     esi, list1
        VMMCALL LISTREMOVEFIRST
        REC     'LRF '
        ; Deallocate node 3, then allocate: does it come back?
        mov     esi, list1
        mov     eax, nodes[12]
        VMMCALL LISTDEALLOCATE
        REC     'LDA '
        mov     esi, list1
        VMMCALL LISTALLOCATE
        REC     'LA2 '
        mov     esi, list1
        VMMCALL LISTDESTROY
        REC     'LDS '

        mov     eax, 2
        mov     ecx, 12
        VMMCALL LISTCREATE
        REC     'LCH '
        mov     list2, esi
        DUMP    'LCD ', esi
        mov     esi, list2
        VMMCALL LISTALLOCATE
        REC     'LAH '
        DUMP    'LAD ', eax
        mov     esi, list2
        VMMCALL LISTDEALLOCATE
        mov     esi, list2
        VMMCALL LISTDESTROY
        REC     'LDS '
        mov     dword ptr [edi], 'END '
        add     edi, 4
        ret
Probe   endp
_TEXT   ends
        end
