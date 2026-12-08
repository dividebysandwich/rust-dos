; A BIOS probe to copy. Copy it to fixtures/probe-<name>/, replace the
; example below with the calls you want to probe, and run
;
;     python tools/bios_probe.py fixtures/probe-<name>/<name>.asm \
;         --rust-dos path/to/rust-dos.exe --record 2
;
; Each test sets up what the call could change, makes the call and
; stores what it left. Give every test the same number of bytes and
; pass that number as --record, so the runner prints one test a line.

%include "boot.inc"

probe:
    ; Example: what INT 10h AH=0Eh (teletype output) leaves in the
    ; sequencer's index and Map Mask in mode 12h.
    mov ax, 0012h
    int 10h
    set_indexed 3C4h, 02h, 08h  ; Map Mask = 08h, a value no BIOS sets
    mov dx, 3C4h
    mov al, 00h                 ; leave the sequencer index at 0
    out dx, al

    mov ax, 0E41h               ; the call: print 'A'
    mov bx, 0007h
    int 10h

    save_port 3C4h              ; the sequencer index it left
    save_indexed 3C4h, 02h      ; the Map Mask it left

    jmp finish
