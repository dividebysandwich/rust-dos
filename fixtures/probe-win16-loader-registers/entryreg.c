/* ENTRYREG: the registers that KERNEL's functions for the loaders of
   self-loading modules leave: EntryAddrProc (667), MyAlloc (668),
   FarSetOwner (403) and PatchCodeHandle (110). Windows 98 gives the
   first two to a loader only, in the table at the start of its segment,
   so the program loads SELFD.DLL (fixtures/probe-win16-self-loading) and
   takes them from there. Writes C:\PRB\ENTRYREG.TXT, "done" last. */
#include <windows.h>
#include <stdio.h>
#include <toolhelp.h>

static FARPROC target;
static WORD arg[4], bp0, nargs, in_cx, in_bx, in_es, in_flags, stack_off;
static WORD r_ax, r_bx, r_cx, r_dx, r_si, r_di, r_es, r_bp, r_ds, r_flags;
static FILE *f;

/* Calls target with nargs words, the first one pushed first, after
   setting the registers that the callee may change. */
static void call(void)
{
    static WORD sp0;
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
        pushf
        pop ax
        and ax, 0FFBEh
        or ax, in_flags
        push ax
        popf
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

/* The registers, and how CX and DX go with the others: values that stay
   the same between runs and systems, where the numbers don't. */
static void show(const char *what)
{
    WORD ds0;
    _asm mov ds0, ds
    fprintf(f, "%s [cx %04X bx %04X%s]: ax %04X dx %04X cx %04X bx %04X "
        "si %s di %s bp %s es %s ds %s zf %d cf %d sp %d\n", what, in_cx,
        in_bx, in_flags ? " zf cf" : "", r_ax, r_dx, r_cx, r_bx, r_si == 0x5151 ? "kept" : "changed",
        r_di == 0xD1D1 ? "kept" : "changed", r_bp == bp0 ? "kept" : "changed",
        r_es == in_es ? "kept" : r_es == 0 ? "0" : r_es == ds0 ? "ds" : "changed",
        r_ds == ds0 ? "kept" : "changed", (r_flags >> 6) & 1, r_flags & 1,
        (int)stack_off);
    fprintf(f, "    cx:%s%s%s%s  dx:%s%s%s%s\n", r_cx ? "" : " 0",
        r_cx == in_cx ? " kept" : "", r_cx == r_dx ? " dx" : "",
        r_cx == (r_ax | r_dx) ? " ax|dx" : "", r_dx ? "" : " 0",
        r_dx == r_ax ? " ax" : "", r_dx + 1 == r_ax ? " ax-1" : "",
        r_dx == r_ax + 1 ? " ax+1" : "");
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
    f = fopen("C:\\PRB\\ENTRYREG.TXT", "w");
    if (!f) return 1;
    /* A block of its own, so that ES isn't what DS is. */
    in_es = SELECTOROF(GlobalLock(GlobalAlloc(GMEM_MOVEABLE, 64)));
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
    fprintf(f, "GetProcAddress(KERNEL, 667) %08lX, 668 %08lX\n",
        (DWORD)GetProcAddress(k, MAKEINTRESOURCE(667)),
        (DWORD)GetProcAddress(k, MAKEINTRESOURCE(668)));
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
    /* ZF and CF set on entry: does the function clear them? */
    in_flags = 0x41;
    entry("KERNEL", k, 1);
    entry("KERNEL", k, 113);
    entry("missing: KERNEL", k, 9999);
    in_flags = 0;
    /* GetProcAddress, which gives the same addresses. */
    target = (FARPROC)GetProcAddress;
    for (i = 0; i < 3; i++) {
        static WORD of[3] = { 1, 113, 9999 };
        in_cx = 0x1234; in_bx = 0x0B0B; in_flags = 0x41;
        nargs = 3; arg[0] = (WORD)k; arg[1] = 0; arg[2] = of[i];
        call();
        fprintf(f, "ordinal %u: ", of[i]);
        show("GetProcAddress(KERNEL, ordinal)");
    }
    in_flags = 0;

    target = (FARPROC)table[0x10 / 4];
    fprintf(f, "MyAlloc at %08lX\n", (DWORD)target);
    for (i = 0; i < 20; i++) {
        static WORD cases[20][3] = {
            { 0x0D50, 0x120, 0 }, { 0x0D51, 0x120, 0 }, { 0x1D50, 0x120, 0 },
            { 0x0C40, 0x120, 0 }, { 0x1C40, 0x120, 0 }, { 0x1D50, 0x12, 4 },
            /* Data segments, and those the loader calls allocated or
               loaded. */
            { 0x0C41, 0x120, 0 }, { 0x0D53, 0x120, 0 }, { 0x0D55, 0x120, 0 },
            { 0x0D57, 0x120, 0 }, { 0x0D52, 0x120, 0 },
            /* Empty blocks. */
            { 0x1D50, 0, 0 }, { 0x0D50, 0, 0 }, { 0x0D51, 0, 0 },
            { 0x1D51, 0, 0 }, { 0x0C40, 0, 0 },
            /* 64 KB, a little more, 128 KB, and 2 GB, more than there
               is. */
            { 0x0D50, 0x1000, 4 }, { 0x0D50, 0x1001, 4 },
            { 0x0D50, 0x2000, 4 }, { 0x0D50, 0xFFFF, 15 }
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
            selector(r_ax);
            if (h) GlobalFree((HGLOBAL)h);
        }
    }
    target = (FARPROC)table[0x24 / 4];
    fprintf(f, "FarSetOwner at %08lX, by GetProcAddress %08lX\n",
        (DWORD)target, (DWORD)GetProcAddress(k, MAKEINTRESOURCE(403)));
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
    /* Fixed and empty blocks from MyAlloc, a selector and no block. */
    for (i = 0; i < 2; i++) {
        target = (FARPROC)table[0x10 / 4];
        in_cx = 0x1234; nargs = 3; arg[0] = i ? 0x1C40 : 0x0C40;
        arg[1] = 0x120; arg[2] = 0;
        call();
        first = r_dx;
        target = (FARPROC)table[0x24 / 4];
        in_flags = 0x41; nargs = 2; arg[0] = first;
        arg[1] = (WORD)GetModuleHandle("ENTRYREG");
        call();
        fprintf(f, "MyAlloc's fixed block %04X\n", first);
        show("FarSetOwner(fixed block, this module)");
        in_flags = 0;
    }
    target = (FARPROC)table[0x10 / 4];
    nargs = 3; arg[0] = 0x1D50; arg[1] = arg[2] = 0;
    call();
    first = r_dx;
    target = (FARPROC)table[0x24 / 4];
    in_cx = 0x1234; nargs = 2; arg[0] = first;
    arg[1] = (WORD)GetModuleHandle("ENTRYREG");
    call();
    fprintf(f, "empty block %04X\n", first);
    show("FarSetOwner(empty block, this module)");
    first = (WORD)GlobalAlloc(GMEM_MOVEABLE, 64);
    arg[0] = SELECTOROF(GlobalLock((HGLOBAL)first));
    call();
    fprintf(f, "block %04X, its selector %04X\n", first, arg[0]);
    show("FarSetOwner(selector, this module)");
    arg[0] = 0;
    call();
    show("FarSetOwner(0, this module)");
    /* A code segment of this program, by its handle and its selector. */
    target = GetProcAddress(k, MAKEINTRESOURCE(110));
    fprintf(f, "PatchCodeHandle at %08lX\n", (DWORD)target);
    first = SELECTOROF((LPSTR)(FARPROC)WinMain);
    nargs = 1; arg[0] = LOWORD(GlobalHandle(first));
    call();
    fprintf(f, "code segment %04X, its handle %04X\n", first, arg[0]);
    show("PatchCodeHandle(handle)");
    arg[0] = first;
    call();
    show("PatchCodeHandle(selector)");
    arg[0] = 0;
    call();
    show("PatchCodeHandle(0)");
    in_flags = 0x41;
    arg[0] = LOWORD(GlobalHandle(first));
    call();
    show("PatchCodeHandle(handle)");
    /* SELFD.DLL's loader segment, and this program's data segment. */
    arg[0] = (WORD)ge.hBlock;
    call();
    show("PatchCodeHandle(another code segment)");
    _asm mov first, ds
    arg[0] = LOWORD(GlobalHandle(first));
    call();
    show("PatchCodeHandle(data segment)");
    target = (FARPROC)table[0x10 / 4];
    nargs = 3; arg[0] = 0x1D50; arg[1] = arg[2] = 0;
    call();
    target = GetProcAddress(k, MAKEINTRESOURCE(110));
    nargs = 1; arg[0] = r_dx;
    call();
    show("PatchCodeHandle(empty block)");

    /* SELFD.DLL's other segments: 2, of code, and 3, of data. */
    self = GetModuleHandle("SELFD");
    for (i = 2; i < 4; i++) {
        WORD FAR *db = (WORD FAR *)MAKELP(self, 0);
        arg[0] = *(WORD FAR *)MAKELP(self, db[0x22 / 2] + 10 * (i - 1) + 8);
        call();
        fprintf(f, "segment %d of SELFD: ", i);
        show("PatchCodeHandle(handle)");
        /* Once more as the module's: the loader leaves them to the
           task. */
        first = arg[0];
        target = (FARPROC)table[0x24 / 4];
        nargs = 2; arg[1] = (WORD)self;
        call();
        target = GetProcAddress(k, MAKEINTRESOURCE(110));
        nargs = 1; arg[0] = first;
        call();
        fprintf(f, "segment %d of SELFD, now its own: ", i);
        show("PatchCodeHandle(handle)");
    }
    arg[0] = 0;
    call();
    show("PatchCodeHandle(0)");
    arg[0] = (WORD)GlobalAlloc(GMEM_MOVEABLE, 64);
    call();
    show("PatchCodeHandle(a block that is no segment)");
    /* MyAlloc with ZF and CF set: moveable, fixed, empty and fixed, too
       large. */
    target = (FARPROC)table[0x10 / 4];
    for (i = 0; i < 4; i++) {
        static WORD of[4][3] = { { 0x0D50, 0x120, 0 }, { 0x0C40, 0x120, 0 },
            { 0x0C40, 0, 0 }, { 0x0D50, 0xFFFF, 15 } };
        nargs = 3; arg[0] = of[i][0]; arg[1] = of[i][1]; arg[2] = of[i][2];
        call();
        fprintf(f, "MyAlloc(%04X, %04X, %u): ", arg[0], arg[1], arg[2]);
        show("the block");
    }
    /* EntryAddrProc's other calls without an address, with ZF and CF
       set. */
    target = (FARPROC)table[0x14 / 4];
    entry("missing: KERNEL", k, 0);
    entry("module 0", 0, 1);
    /* GetProcAddress by name and for no module. */
    target = (FARPROC)GetProcAddress;
    for (i = 0; i < 5; i++) {
        static char FAR *names[5] = { "GlobalAlloc", "NoSuchFunction", "#15",
            "#9999", "GlobalAlloc" };
        in_cx = 0x1234; nargs = 3; arg[0] = i == 4 ? 0 : (WORD)k;
        arg[1] = SELECTOROF(names[i]); arg[2] = OFFSETOF(names[i]);
        call();
        fprintf(f, "%s of module %s: ", names[i], i == 4 ? "0" : "KERNEL");
        show("GetProcAddress");
    }
    /* Empty blocks: MyAlloc's, GlobalAlloc's and a discarded one. */
    for (i = 0; i < 6; i++) {
        static WORD types[4] = { 0x1D50, 0x0D50, 0x1D51, 0x1D57 };
        target = (FARPROC)table[0x10 / 4];
        in_cx = 0x1234; nargs = 3; arg[1] = arg[2] = 0;
        if (i < 4) {
            arg[0] = types[i];
            call();
            fprintf(f, "MyAlloc(%04X, 0, 0): ", types[i]);
            show("the block");
            first = r_dx;
        } else if (i == 4) {
            first = (WORD)GlobalAlloc(GMEM_MOVEABLE, 0);
            fprintf(f, "GlobalAlloc(GMEM_MOVEABLE, 0) %04X\n", first);
        } else {
            first = (WORD)GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 64);
            GlobalDiscard((HGLOBAL)first);
            fprintf(f, "a discarded block %04X\n", first);
        }
        fprintf(f, "    its flags %04X\n", GlobalFlags((HGLOBAL)first));
        target = GetProcAddress(k, MAKEINTRESOURCE(110));
        in_cx = 0x1234; nargs = 1; arg[0] = first;
        call();
        show("PatchCodeHandle(it)");
        target = (FARPROC)table[0x24 / 4];
        in_cx = 0x1234; nargs = 2; arg[0] = first;
        arg[1] = (WORD)GetModuleHandle("ENTRYREG");
        call();
        show("FarSetOwner(it, this module)");
    }
    /* The exported FarSetOwner, whose address isn't the table's. */
    for (i = 0; i < 2; i++) {
        int n;
        for (n = 0; n < 5; n++) {
            static char *what[5] = { "moveable", "fixed", "selector of a",
                "empty", "no" };
            first = n == 4 ? 0 : (WORD)GlobalAlloc(n == 1 ? GMEM_FIXED
                : GMEM_MOVEABLE, n == 3 ? 0 : 64);
            if (n == 2)
                first = SELECTOROF(GlobalLock((HGLOBAL)first));
            target = i ? GetProcAddress(k, MAKEINTRESOURCE(403))
                : (FARPROC)table[0x24 / 4];
            in_cx = 0x1234; nargs = 2; arg[0] = first;
            arg[1] = (WORD)GetModuleHandle("ENTRYREG");
            call();
            fprintf(f, "%s block %04X, %s: ", what[n], first,
                i ? "KERNEL.403" : "the table's");
            show("FarSetOwner");
        }
    }
    in_flags = 0;
    /* With CF clear: a constant, and a block that is no segment. */
    target = (FARPROC)GetProcAddress;
    in_cx = 0x1234; nargs = 3; arg[0] = (WORD)k; arg[1] = 0; arg[2] = 113;
    call();
    show("GetProcAddress(KERNEL, 113)");
    target = GetProcAddress(k, MAKEINTRESOURCE(110));
    nargs = 1; arg[0] = (WORD)GlobalAlloc(GMEM_MOVEABLE, 64);
    call();
    show("PatchCodeHandle(a block that is no segment)");
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
