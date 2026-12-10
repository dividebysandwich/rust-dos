/* SEL40.EXE: what selector 0040h is for a Win16 program on Windows 98
 * SE (issue 3664: the setup of The Magic School Bus Explores the Human
 * Body loads 40h into ES to change the BIOS data area's equipment bits
 * around an INT 10h mode set). Writes C:\PRB\SEL40.TXT.
 *
 * For selector 0040h and for the selector KERNEL exports as __0040H, it
 * logs GetSelectorBase, GetSelectorLimit, LAR's access rights, LSL's
 * limit, whether VERR and VERW pass, and the words at offsets 10h
 * (equipment) and 13h (memory size) and the byte at 49h (video mode)
 * read through it. Then it writes the equipment word back through 0040h
 * and reads it again.
 */
#include <windows.h>

static HFILE out;

static void put(const char *fmt, ...)
{
    char line[256];
    int n = wvsprintf(line, fmt, (LPSTR)(&fmt + 1));
    _lwrite(out, line, n);
}

static WORD lar_of(WORD sel, WORD *ok)
{
    WORD hi = 0, z = 0;
    _asm {
        xor ax, ax
        lar ax, sel
        jnz bad
        mov z, 1
        mov hi, ax
    bad:
    }
    *ok = z;
    return hi;
}

static WORD lsl_of(WORD sel, WORD *ok)
{
    WORD lim = 0, z = 0;
    _asm {
        xor ax, ax
        lsl ax, sel
        jnz bad
        mov z, 1
        mov lim, ax
    bad:
    }
    *ok = z;
    return lim;
}

static WORD verr_of(WORD sel)
{
    WORD z = 0;
    _asm {
        verr sel
        jnz bad
        mov z, 1
    bad:
    }
    return z;
}

static WORD verw_of(WORD sel)
{
    WORD z = 0;
    _asm {
        verw sel
        jnz bad
        mov z, 1
    bad:
    }
    return z;
}

static void show(const char *name, WORD sel)
{
    WORD ok1, ok2, access, limit;
    access = lar_of(sel, &ok1);
    limit = lsl_of(sel, &ok2);
    put("%s: selector %04X base %08lX limit %08lX lar %d %04X lsl %d %04X "
        "verr %d verw %d\r\n",
        (LPSTR)name, sel, GetSelectorBase(sel), GetSelectorLimit(sel), ok1,
        access, ok2, limit, verr_of(sel), verw_of(sel));
    if (ok1 && verr_of(sel)) {
        WORD FAR *w = (WORD FAR *)MAKELP(sel, 0);
        BYTE FAR *b = (BYTE FAR *)MAKELP(sel, 0);
        put("%s: [10h] %04X [13h] %04X [49h] %02X\r\n", (LPSTR)name,
            w[0x10 / 2], *(WORD FAR *)(b + 0x13), b[0x49]);
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_cmd)
{
    FARPROC p;
    WORD exported;
    WORD FAR *equipment;
    WORD before;

    out = _lcreat("C:\\PRB\\SEL40.TXT", 0);
    put("version %08lX winflags %08lX\r\n", GetVersion(), GetWinFlags());
    p = GetProcAddress(GetModuleHandle("KERNEL"), "__0040H");
    exported = LOWORD((DWORD)p);
    put("__0040H: GetProcAddress %08lX\r\n", (DWORD)p);
    show("0040", 0x40);
    show("__0040H", exported);

    if (verw_of(0x40)) {
        equipment = (WORD FAR *)MAKELP(0x40, 0x10);
        before = *equipment;
        *equipment = before;
        put("write through 0040: [10h] %04X after %04X\r\n", before,
            *equipment);
    }
    put("done\r\n");
    _lclose(out);
    return 0;
}
