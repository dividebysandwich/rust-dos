/* Clean-room behavioral probe for the Windows 9x VDD PM entry point. */
#include <windows.h>

static void (__far *entry)(void);
static WORD vm, entry_seg, entry_off;
static WORD ax_out, bx_out, cx_out, dx_out, si_out, di_out, flags_out;
static char result[400];

static void discover(void)
{
    _asm {
        push es
        mov ax, 1683h
        int 2fh
        mov vm, bx
        xor di, di
        mov es, di
        mov ax, 1684h
        mov bx, 000ah
        int 2fh
        mov entry_off, di
        mov entry_seg, es
        pop es
    }
    entry = (void (__far *)(void))MAKELONG(entry_off, entry_seg);
}

static void call_display(void)
{
    _asm {
        push es
        mov ax, 0081h
        mov bx, vm
        mov cx, 1357h
        mov dx, 2468h
        mov si, 55aah
        mov di, 0c33ch
        stc
        call dword ptr entry
        mov ax_out, ax
        mov bx_out, bx
        mov cx_out, cx
        mov dx_out, dx
        mov si_out, si
        mov di_out, di
        pushf
        pop ax
        mov flags_out, ax
        pop es
    }
}

static void record(const char *text)
{
    HFILE out = _lcreat("C:\\VDDPROBE.TXT", 0);
    if (out != HFILE_ERROR) {
        _lwrite(out, text, lstrlen(text));
        _lclose(out);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    (void)instance;
    (void)previous;
    (void)command;
    (void)show;
    discover();
    wsprintf(result, "VM=%04X VDD=%04X:%04X\r\n", vm,
             entry_seg, entry_off);
    record(result);
    if (entry != 0) {
        call_display();
        wsprintf(result + lstrlen(result),
                 "81: AX=%04X BX=%04X CX=%04X DX=%04X SI=%04X DI=%04X "
                 "FLAGS=%04X\r\n",
                 ax_out, bx_out, cx_out, dx_out, si_out, di_out, flags_out);
        record(result);
    }
    MessageBox(NULL, result, "VDD probe", MB_OK);
    return 0;
}
