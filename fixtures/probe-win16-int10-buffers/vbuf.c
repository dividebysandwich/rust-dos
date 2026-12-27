/* VBUF.EXE: the video BIOS's functions with a buffer in ES, called by a
 * Win16 program on Windows 98 SE. The Magic School Bus Explores the
 * Human Body plays its full-screen animations in VGA mode 13h, which it
 * sets itself between INT 2Fh AX=4001h and AX=4002h, and sets their
 * colours with INT 10h AX=1012h from a buffer it addresses by selector
 * (SS or DS). This sets DAC registers 1 to 4 that way, in mode 13h,
 * reads them back with AX=1017h into another buffer and through ports
 * 3C7h and 3C9h, and asks AX=1130h for the 8x16 font: whether ES comes
 * back a selector, and the glyph of "A" through it. Writes
 * C:\PRB\VBUF.TXT.
 */
#include <windows.h>

/* Each line is written and the log closed, so that what came before a
 * fault is in the file. */
static void put(const char *fmt, ...)
{
    char line[256];
    int n = wvsprintf(line, fmt, (LPSTR)(&fmt + 1));
    HFILE out = _lopen("C:\\PRB\\VBUF.TXT", OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, n);
    _lclose(out);
}

static WORD call2f(WORD fn)
{
    WORD r;
    _asm {
        mov ax, fn
        int 2Fh
        mov r, ax
    }
    return r;
}

static void set_mode(WORD mode)
{
    _asm {
        mov ax, mode
        int 10h
    }
}

/* INT 10h AX=1012h: CX registers from BX, from ES:DX. */
static WORD set_dac(BYTE _far *rgb, WORD reg_first, WORD reg_count)
{
    WORD dx_after;
    WORD buf_sel = SELECTOROF(rgb), buf_off = OFFSETOF(rgb);
    _asm {
        push es
        mov es, buf_sel
        mov dx, buf_off
        mov bx, reg_first
        mov cx, reg_count
        mov ax, 1012h
        int 10h
        mov dx_after, dx
        pop es
    }
    return dx_after;
}

/* INT 10h AX=1017h: CX registers from BX, into ES:DX. */
static WORD get_dac(BYTE _far *rgb, WORD reg_first, WORD reg_count)
{
    WORD dx_after;
    WORD buf_sel = SELECTOROF(rgb), buf_off = OFFSETOF(rgb);
    _asm {
        push es
        mov es, buf_sel
        mov dx, buf_off
        mov bx, reg_first
        mov cx, reg_count
        mov ax, 1017h
        int 10h
        mov dx_after, dx
        pop es
    }
    return dx_after;
}

static BYTE inb(WORD io_port)
{
    BYTE v;
    _asm {
        mov dx, io_port
        in al, dx
        mov v, al
    }
    return v;
}

static void outb(WORD io_port, BYTE v)
{
    _asm {
        mov dx, io_port
        mov al, v
        out dx, al
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    BYTE set[12], got[12];
    WORD i, es_before, es_after, bp_after, dx_after, sel_ok, limit, ds_now;
    DWORD base;
    BYTE _far *font;

    _lclose(_lcreat("C:\\PRB\\VBUF.TXT", 0));
    for (i = 0; i < 12; i++) {
        set[i] = (BYTE)(0x10 + i * 4);
        got[i] = 0xEE;
    }
    put("4001h gives %04X\r\n", call2f(0x4001));
    set_mode(0x0013);
    dx_after = set_dac((BYTE _far *)set, 1, 4);
    put("1012h from SS:%04X, DX after %04X\r\n", OFFSETOF((BYTE _far *)set),
        dx_after);
    dx_after = get_dac((BYTE _far *)got, 1, 4);
    put("1017h DX after %04X, gives", dx_after);
    for (i = 0; i < 12; i++)
        put(" %02X", got[i]);
    put("\r\n");
    outb(0x3C7, 1);
    put("ports give");
    for (i = 0; i < 12; i++)
        put(" %02X", inb(0x3C9));
    put("\r\n");

    _asm {
        mov es_before, es
        push es
        push bp
        mov ax, 1130h
        mov bh, 6
        int 10h
        mov ax, es
        mov dx, bp
        pop bp
        pop es
        mov es_after, ax
        mov bp_after, dx
    }
    sel_ok = 0;
    limit = 0;
    _asm {
        mov ax, es_after
        verr ax
        jnz not_readable
        mov sel_ok, 1
        lsl bx, ax
        mov limit, bx
    not_readable:
    }
    _asm mov ds_now, ds
    base = GetSelectorBase(es_after);
    put("1130h ES %04X before, %04X after, BP %04X, readable %u, "
        "base %08lX, limit %04X, DS %04X\r\n", es_before, es_after, bp_after,
        sel_ok, base, limit, ds_now);
    if (sel_ok && limit >= bp_after + 0x41 * 16 + 15) {
        font = (BYTE _far *)MAKELP(es_after, bp_after + 0x41 * 16);
        put("glyph of A");
        for (i = 0; i < 16; i++)
            put(" %02X", font[i]);
        put("\r\n");
    }

    set_mode(0x0003);
    put("4002h gives %04X\r\n", call2f(0x4002));
    InvalidateRect(0, 0, 0);
    put("done\r\n");
    return 0;
}
