/* ENTRYREG: the registers that KERNEL's functions for the loaders of
   self-loading modules leave: EntryAddrProc (667), MyAlloc (668) and
   FarSetOwner (403). Windows 98 gives them to a loader only, in the
   table at the start of its segment, so the program loads SELFD.DLL
   (fixtures/probe-win16-self-loading) and takes them from there. Writes
   ENTRYREG.TXT beside itself, "done" last. */
#include <windows.h>
#include <stdio.h>
#include <toolhelp.h>

static FARPROC target;
static WORD arg[4], nargs, in_cx, in_bx, in_es, stack_off;
static WORD r_ax, r_bx, r_cx, r_dx, r_si, r_di, r_es, r_bp, r_ds, r_flags;
static FILE *f;

/* Calls target with nargs words, the first one pushed first, after
   setting the registers that the callee may change. */
static void call(void)
{
    static WORD sp0, bp0;
    _asm {
        push si
        push di
        push es
        mov sp0, sp
        mov bp0, bp
        mov cx, nargs
        xor bx, bx
        jcxz ready
    next:
        push arg[bx]
        add bx, 2
        loop next
    ready:
        mov es, in_es
        mov bx, in_bx
        mov cx, in_cx
        mov si, 5151h
        mov di, 0D1D1h
        mov dx, 0D2D2h
        mov ax, 0A1A1h
        call dword ptr [target]
        mov r_ax, ax
        mov r_bx, bx
        mov r_cx, cx
        mov r_dx, dx
        mov r_si, si
        mov r_di, di
        mov r_es, es
        mov r_bp, bp
        mov r_ds, ds
        pushf
        pop ax
        mov r_flags, ax
        mov ax, sp0
        sub ax, sp
        mov stack_off, ax
        mov sp, sp0
        mov bp, bp0
        pop es
        pop di
        pop si
    }
}

static void show(const char *what)
{
    WORD ds0;
    _asm mov ds0, ds
    fprintf(f, "%s [cx %04X bx %04X]: ax %04X dx %04X cx %04X bx %04X "
        "si %04X di %04X es %s ds%s zf %d cf %d sp %d\n", what, in_cx, in_bx,
        r_ax, r_dx, r_cx, r_bx, r_si, r_di, r_es == in_es ? "kept" : r_es ? "changed" : "0",
        r_ds == ds0 ? " kept" : " changed", (r_flags >> 6) & 1, r_flags & 1, (int)stack_off);
    fflush(f);
}

static void entry(const char *module, HMODULE h, WORD ordinal)
{
    static const WORD cxs[3] = { 0, 4, 0x1234 };
    char s[80];
    int i;
    for (i = 0; i < 3; i++) {
        in_cx = cxs[i]; in_bx = i == 1 ? 0 : 0x0B0B;
        arg[0] = (WORD)h; arg[1] = ordinal; nargs = 2;
        call();
        sprintf(s, "EntryAddrProc(%s, %u)", module, ordinal);
        show(s);
    }
}

/* The attributes of a segment, to compare CX with. */
static void selector(WORD s)
{
    WORD ar = 0;
    DWORD limit = 0;
    if (s) {
        _asm {
            mov bx, s
            xor ax, ax
            lar ax, bx
            mov ar, ax
        }
        limit = GetSelectorLimit(s);
    }
    fprintf(f, "    segment: rights %04X limit %05lX handle %04X\n", ar,
        limit, s ? LOWORD(GlobalHandle(s)) : 0);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show_cmd)
{
    HMODULE k = GetModuleHandle("KERNEL"), u = GetModuleHandle("USER");
    HMODULE g = GetModuleHandle("GDI"), m;
    HINSTANCE self;
    GLOBALENTRY ge;
    DWORD FAR *table;
    static WORD ku[] = { 1, 3, 15, 91, 102, 113, 178, 183 };
    static WORD uo[] = { 1, 5, 89, 91, 111 };
    WORD first;
    int i;
    f = fopen("ENTRYREG.TXT", "w");
    if (!f) return 1;
    in_es = SELECTOROF((LPSTR)f);
    self = LoadLibrary("C:\\PRB\\SELFD.DLL");
    ge.dwSize = sizeof ge;
    if (self < HINSTANCE_ERROR
        || !GlobalEntryModule(&ge, GetModuleHandle("SELFD"), 1)) {
        fprintf(f, "no SELFD.DLL: %u\ndone\n", (WORD)self);
        return 1;
    }
    table = (DWORD FAR *)GlobalLock(ge.hBlock);
    target = (FARPROC)table[0x14 / 4];
    fprintf(f, "EntryAddrProc at %08lX, module KERNEL %04X USER %04X GDI "
        "%04X\n", (DWORD)target, k, u, g);
    for (i = 0; i < 8; i++) { entry("KERNEL", k, ku[i]); selector(r_dx); }
    for (i = 0; i < 5; i++) { entry("USER", u, uo[i]); selector(r_dx); }
    entry("GDI", g, 1); selector(r_dx);
    /* A library loaded just now, its segments perhaps not in memory. */
    m = LoadLibrary("COMMDLG.DLL");
    m = GetModuleHandle("COMMDLG");
    entry("COMMDLG", m, 1); selector(r_dx);
    entry("COMMDLG", m, 20); selector(r_dx);
    entry("SHELL, loaded or not", GetModuleHandle("SHELL"), 1);
    selector(r_dx);
    entry("missing: KERNEL", k, 9999);
    entry("missing: KERNEL", k, 0);
    entry("missing: COMMDLG", m, 999);
    entry("module 0", 0, 1);
    entry("this program", GetModuleHandle("ENTRYREG"), 1);

    target = (FARPROC)table[0x10 / 4];
    fprintf(f, "MyAlloc at %08lX\n", (DWORD)target);
    for (i = 0; i < 7; i++) {
        static WORD cases[7][3] = {
            { 0x0D50, 0x120, 0 }, { 0x0D51, 0x120, 0 }, { 0x1D50, 0x120, 0 },
            { 0x0C40, 0x120, 0 }, { 0x1D50, 0x12, 4 }, { 0x1D50, 0, 0 },
            { 0x0C40, 0, 0 }
        };
        char s[60];
        for (in_cx = 0; in_cx < 0x2468; in_cx += 0x1234) {
            WORD h;
            in_bx = 0x0B0B; nargs = 3;
            arg[0] = cases[i][0]; arg[1] = cases[i][1]; arg[2] = cases[i][2];
            call();
            sprintf(s, "MyAlloc(%04X, %04X, %u)", arg[0], arg[1], arg[2]);
            show(s);
            h = r_dx;
            fprintf(f, "    of dx: GlobalHandle %08lX size %lu flags %04X\n",
                GlobalHandle(h), GlobalSize((HGLOBAL)h),
                GlobalFlags((HGLOBAL)h));
            if (h) GlobalFree((HGLOBAL)h);
        }
    }
    target = (FARPROC)table[0x24 / 4];
    fprintf(f, "FarSetOwner at %08lX\n", (DWORD)target);
    for (i = 0; i < 2; i++) {
        static WORD flags[2] = { GMEM_MOVEABLE, GMEM_FIXED };
        first = (WORD)GlobalAlloc(flags[i], 64);
        fprintf(f, "GlobalAlloc(%04X, 64) %04X, GlobalHandle %08lX\n",
            flags[i], first, GlobalHandle(first));
        for (in_cx = 0; in_cx < 0x2468; in_cx += 0x1234) {
            in_bx = 0x0B0B; nargs = 2; arg[0] = first;
            arg[1] = (WORD)GetModuleHandle("ENTRYREG");
            call();
            show("FarSetOwner(block, this module)");
        }
    }
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
