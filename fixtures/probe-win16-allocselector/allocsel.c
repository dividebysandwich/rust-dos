/* What AllocSelector and the calls beside it give for a selector whose
   segment is more than 64 KB. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\ALLOCSEL.TXT"

/* Which windows.h leaves out. */
typedef UINT(WINAPI *ARRAY)(UINT);
typedef UINT(WINAPI *ACCESS)(UINT, UINT, UINT);

static char line[900];
static DWORD origin;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

/* The access rights LAR gives, or 0 for a selector that isn't there. */
extern UINT rights(UINT sel);
#pragma aux rights = \
    "xor ax, ax" \
    "lar ax, bx" \
    "jz done" \
    "xor ax, ax" \
    "done:" \
    parm [bx] value [ax];

/* A selector's base in the block, its limit and its access byte. */
static void show(UINT sel) {
    UINT access = rights(sel);
    if (!access) {
        lstrcat(line, " none");
        return;
    }
    wsprintf(line + lstrlen(line), " %lX:%lX/%02X", GetSelectorBase(sel) - origin, GetSelectorLimit(sel),
             access >> 8);
}

static void run(UINT first, int count) {
    int i;
    for (i = 0; i < count; i++) show(first + i * 8);
}

/* Free a selector, and not the ones after it, which FreeSelector takes
   along as far as the limit goes. */
static void alone(UINT sel) {
    SetSelectorLimit(sel, 0xFFF);
    FreeSelector(sel);
}

/* What is left of a run after one of it is freed: the second of it, or
   the first once it has another limit. */
static void freed(UINT source, UINT which, DWORD limit) {
    int count = (int)(GetSelectorLimit(source) >> 16) + 1, i;
    UINT got = AllocSelector(source);
    if (limit) SetSelectorLimit(got, limit);
    wsprintf(line, "  %s, limit %lX, freed leaves", (LPSTR)(which ? "the second" : "the first"),
             GetSelectorLimit(got + which * 8));
    FreeSelector(got + which * 8);
    run(got, count);
    put(line);
    for (i = 0; i < count; i++)
        if (rights(got + i * 8)) FreeSelector(got + i * 8);
}

/* A new selector, and what the calls make of the one it copies. */
static void one(LPCSTR name, UINT source) {
    DWORD limit = GetSelectorLimit(source);
    int count = (int)(limit >> 16) + 1, i;
    UINT got = AllocSelector(source), other;

    wsprintf(line, "%s, limit %lX: AllocSelector", name, limit);
    run(got, count);
    wsprintf(line + lstrlen(line), ", FreeSelector of the first=%d leaves", FreeSelector(got) ? 1 : 0);
    run(got, count);
    for (i = 1; i < count; i++)
        if (rights(got + i * 8)) FreeSelector(got + i * 8);
    put(line);

    /* The next ones it gives, to tell where a run ends. */
    got = AllocSelector(source);
    other = AllocSelector(source);
    wsprintf(line, "  two in a row: %d selectors apart", ((int)(other - got)) / 8);
    for (i = 0; i < count; i++) {
        if (rights(got + i * 8)) FreeSelector(got + i * 8);
        if (rights(other + i * 8)) FreeSelector(other + i * 8);
    }
    got = AllocDStoCSAlias(source);
    lstrcat(line, ", AllocDStoCSAlias");
    /* One selector only: what follows it may be another's. */
    show(got);
    alone(got);
    got = AllocSelector(SELECTOROF((LPSTR)line));
    other = PrestoChangoSelector(source, got);
    lstrcat(line, ", PrestoChangoSelector");
    show(got);
    wsprintf(line + lstrlen(line), " (%s)", (LPSTR)(other == got ? "the one given" : other ? "another" : "0"));
    alone(got);
    put(line);
}

/* DPMI's function 0006h: the base, or the error. */
extern DWORD dpmi_base(UINT sel);
#pragma aux dpmi_base = \
    "mov ax, 6" \
    "int 31h" \
    "jnc done" \
    "mov dx, ax" \
    "mov cx, 0EEEEh" \
    "done:" \
    "mov ax, dx" \
    "mov dx, cx" \
    parm [bx] value [dx ax] modify [cx];

/* DPMI's functions 000Bh and 000Ch: a descriptor's 8 bytes, and new ones. */
extern UINT get_descriptor(UINT sel, BYTE FAR *to);
#pragma aux get_descriptor = \
    "mov ax, 0Bh" \
    "int 31h" \
    "sbb ax, ax" \
    parm [bx] [es di] value [ax];
extern UINT set_descriptor(UINT sel, BYTE FAR *from);
#pragma aux set_descriptor = \
    "mov ax, 0Ch" \
    "int 31h" \
    "sbb ax, ax" \
    parm [bx] [es di] value [ax];

/* The access byte and the byte with the flags, as the descriptor has them. */
static void raw(UINT sel) {
    BYTE d[8];
    UINT failed = get_descriptor(sel, d);
    wsprintf(line + lstrlen(line), failed ? " none" : " %02X %02X", d[5], d[6]);
}

/* What the evidence pass asked. */
static void last(ARRAY array, ACCESS access) {
    static const UINT rights_of[] = {0xF3, 0xF2, 0xF0, 0x70, 0x92, 0x93, 0x40F2, 0x80F2, 0xFA, 0xFB, 0x30F2, 0};
    BYTE d[8];
    UINT sel, other;
    int i;
    for (i = 0; i < 12; i++) {
        sel = array(1);
        SetSelectorLimit(sel, 0xFFF);
        lstrcpy(line, "a new selector's descriptor");
        raw(sel);
        wsprintf(line + lstrlen(line), ", SelectorAccessRights %04X", access(sel, 0, 0));
        access(sel, 1, rights_of[i]);
        wsprintf(line + lstrlen(line), "; set to %X:", rights_of[i]);
        raw(sel);
        wsprintf(line + lstrlen(line), ", %04X, LAR %02X", access(sel, 0, 0), rights(sel) >> 8);
        put(line);
        access(sel, 1, 0xF2);
        FreeSelector(sel);
    }
    /* The same for ones that LAR refuses. */
    sel = AllocSelector(0);
    lstrcpy(line, "AllocSelector(0)'s descriptor");
    raw(sel);
    access(sel, 1, 0xF2);
    lstrcat(line, ", set to F2 at once:");
    raw(sel);
    SetSelectorBase(sel, 0x12345);
    lstrcat(line, ", with a base:");
    raw(sel);
    SetSelectorLimit(sel, 0x678);
    lstrcat(line, ", with a limit:");
    raw(sel);
    put(line);
    FreeSelector(sel);
    /* One selector or a run? */
    sel = AllocSelector(SELECTOROF((LPSTR)line));
    SetSelectorBase(sel, origin);
    SetSelectorLimit(sel, 0x2FFFF);
    other = AllocDStoCSAlias(sel);
    wsprintf(line, "AllocDStoCSAlias of limit 2FFFF: the next is %d on", (int)(AllocDStoCSAlias(sel) - other) / 8);
    put(line);
    other = array(2);
    SetSelectorLimit(other, 0xFFF);
    SetSelectorLimit(other + 8, 0xFFF);
    lstrcpy(line, "PrestoChangoSelector of it into the first of two:");
    PrestoChangoSelector(sel, other);
    raw(other);
    raw(other + 8);
    wsprintf(line + lstrlen(line), ", limits %lX %lX", GetSelectorLimit(other), GetSelectorLimit(other + 8));
    put(line);
    sel = array(4);
    for (i = 0; i < 4; i++) {
        SetSelectorBase(sel + i * 8, origin + 0x120);
        SetSelectorLimit(sel + i * 8, i ? 0xFFF : 0x1FFFF);
    }
    get_descriptor(sel, d);
    d[5] &= 0x7F;
    wsprintf(line, "a row of four, the first with limit 1FFFF and not present (000Ch %s):",
             (LPSTR)(set_descriptor(sel, d) ? "failed" : "worked"));
    run(sel, 4);
    wsprintf(line + lstrlen(line), ", GetSelectorLimit %lX", GetSelectorLimit(sel));
    other = AllocSelector(sel);
    wsprintf(line + lstrlen(line), ", AllocSelector %s", (LPSTR)(other ? "one" : "0"));
    if (other) {
        raw(other);
        raw(other + 8);
        i = (int)(AllocSelector(sel) - other) / 8;
        wsprintf(line + lstrlen(line), ", the next %d on", i);
    }
    /* FreeSelector of the first isn't asked: the program didn't come back
       from it. */
    put(line);
}

/* Four selectors of FFFh, the first with `limit` and rights set to `set`,
   freed. */
static void row(ARRAY array, ACCESS access, DWORD limit, UINT set) {
    UINT got = array(4);
    int i;
    for (i = 0; i < 4; i++) {
        SetSelectorBase(got + i * 8, origin + 0x120);
        SetSelectorLimit(got + i * 8, i ? 0xFFF : limit);
    }
    if (set) access(got, 1, set);
    wsprintf(line, "a row of four, the first with limit %lX and rights %02X:", limit, set);
    run(got, 4);
    wsprintf(line + lstrlen(line), ", FreeSelector=%d leaves", FreeSelector(got) ? 1 : 0);
    run(got, 4);
    put(line);
    for (i = 0; i < 4; i++)
        if (rights(got + i * 8)) FreeSelector(got + i * 8);
}

/* What the review of the change asked. */
static void more(ARRAY array, ACCESS access) {
    HGLOBAL h;
    UINT sel;
    int i;
    row(array, access, 0x1FFFF, 0x72);
    row(array, access, 0x1FFFF, 0xF2);

    sel = AllocSelector(0);
    SetSelectorBase(sel, 0x12345);
    wsprintf(line, "AllocSelector(0) with base 12345: DPMI 0006h %lX", dpmi_base(sel));
    SetSelectorLimit(sel, 0x678);
    access(sel, 1, 0xF2);
    lstrcat(line, ", rights set to F2:");
    show(sel);
    wsprintf(line + lstrlen(line), " base %lX", GetSelectorBase(sel));
    put(line);
    FreeSelector(sel);

    h = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 200000);
    sel = HIWORD(GlobalLock(h));
    lstrcpy(line, "a block of 200000 bytes:");
    run(sel, 4);
    wsprintf(line + lstrlen(line), ", FreeSelector of its first=%d leaves", FreeSelector(sel) ? 1 : 0);
    run(sel, 4);
    wsprintf(line + lstrlen(line), ", GlobalSize %lu, GlobalFlags %04X", GlobalSize(h), GlobalFlags(h));
    put(line);
    wsprintf(line, "  GlobalFree of it gives %s", (LPSTR)(GlobalFree(h) ? "the handle" : "0"));
    put(line);
    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 200000);
    sel = HIWORD(GlobalLock(h));
    wsprintf(line, "one of them, FreeSelector of its second=%d leaves", FreeSelector(sel + 8) ? 1 : 0);
    run(sel, 4);
    wsprintf(line + lstrlen(line), ", GlobalSize %lu", GlobalSize(h));
    wsprintf(line + lstrlen(line), ", GlobalFree gives %s", (LPSTR)(GlobalFree(h) ? "the handle" : "0"));
    put(line);
    /* What SelectorAccessRights sets. */
    {
        static const UINT rights_of[] = {0xF0, 0x70, 0x92, 0x40F2, 0x80F2, 0xFA, 0xF2, 0};
        lstrcpy(line, "SelectorAccessRights set to");
        for (i = 0; i < 8; i++) {
            sel = array(1);
            SetSelectorLimit(sel, 0xFFF);
            wsprintf(line + lstrlen(line), " %X:%X", rights_of[i], access(sel, 1, rights_of[i]) ? 1 : 0);
            wsprintf(line + lstrlen(line), "/%X", access(sel, 0, 0));
            wsprintf(line + lstrlen(line), "/%lX", GetSelectorLimit(sel));
            FreeSelector(sel);
        }
        put(line);
    }
}

int PASCAL WinMain(HINSTANCE me, HINSTANCE before, LPSTR args, int how) {
    static const DWORD limits[] = {0, 0xFFF, 0xFFFE, 0xFFFF, 0x10000, 0x1FFFE, 0x1FFFF, 0x20000, 0x436F0};
    HGLOBAL h;
    UINT block, spare, got;
    ARRAY array = (ARRAY)GetProcAddress(GetModuleHandle("KERNEL"), MAKEINTRESOURCE(206));
    ACCESS access = (ACCESS)GetProcAddress(GetModuleHandle("KERNEL"), MAKEINTRESOURCE(196));
    int i;

    _lclose(_lcreat(LOG, 0));
    h = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT, 400000);
    block = HIWORD(GlobalLock(h));
    origin = GetSelectorBase(block);

    lstrcpy(line, "the block's own:");
    run(block, 7);
    put(line);
    one("the block's first", block);
    one("the block's second", block + 8);

    spare = AllocSelector(0);
    lstrcpy(line, "AllocSelector(0):");
    wsprintf(line + lstrlen(line), " base %lX, limit %lX, LAR %02X, SelectorAccessRights %04X", GetSelectorBase(spare),
             GetSelectorLimit(spare), rights(spare) >> 8, access(spare, 0, 0));
    SetSelectorBase(spare, 0x12345);
    SetSelectorLimit(spare, 0x678);
    wsprintf(line + lstrlen(line), "; set to 12345 and 678: base %lX, limit %lX, LAR %02X, SelectorAccessRights %04X",
             GetSelectorBase(spare), GetSelectorLimit(spare), rights(spare) >> 8, access(spare, 0, 0));
    put(line);
    FreeSelector(spare);
    spare = AllocSelector(SELECTOROF((LPSTR)line));
    for (i = 0; i < sizeof limits / sizeof limits[0]; i++) {
        SetSelectorBase(spare, origin + 0x120);
        SetSelectorLimit(spare, limits[i]);
        one("a spare one", spare);
    }
    freed(spare, 1, 0);
    freed(spare, 0, 0xFFF);
    freed(spare, 0, 0x1FFFF);
    /* Code, as a source. */
    SetSelectorLimit(spare, 0x1FFFF);
    got = AllocSelector(SELECTOROF((LPSTR)line));
    PrestoChangoSelector(spare, got);
    one("a code alias", got);

    if (array) {
        got = array(3);
        wsprintf(line, "AllocSelectorArray(3): access %02X %02X %02X", rights(got) >> 8, rights(got + 8) >> 8,
                 rights(got + 16) >> 8);
        for (i = 0; i < 3; i++) SetSelectorLimit(got + i * 8, 0xFFF);
        FreeSelector(got);
        wsprintf(line + lstrlen(line), ", the first freed: %02X %02X %02X", rights(got) >> 8, rights(got + 8) >> 8,
                 rights(got + 16) >> 8);
        put(line);
    }
    /* The same with a limit of more than 64 KB in the first: does it take
       selectors along that are others'? */
    if (array) {
        static const DWORD first[] = {0xFFFF, 0x10000, 0x1FFFF, 0x20000};
        int k;
        for (k = 0; k < 4; k++) {
            got = array(4);
            for (i = 0; i < 4; i++) {
                SetSelectorBase(got + i * 8, origin + 0x120);
                SetSelectorLimit(got + i * 8, i ? 0xFFF : first[k]);
            }
            lstrcpy(line, "AllocSelectorArray(4):");
            run(got, 4);
            wsprintf(line + lstrlen(line), ", FreeSelector of the first=%d leaves", FreeSelector(got) ? 1 : 0);
            run(got, 4);
            put(line);
            for (i = 0; i < 4; i++)
                if (rights(got + i * 8)) FreeSelector(got + i * 8);
        }
    }
    /* More than the table has room for, or nearly: what it gives, and how
       many selectors there are from it. */
    for (i = 0; i < 4; i++) {
        static const DWORD large[] = {0xFFFFFF, 0xFFFFFFFF, 0xFFFFFFF, 0x7FFFFFFF};
        int n;
        SetSelectorBase(spare, 0);
        SetSelectorLimit(spare, large[i]);
        wsprintf(line, "asking with limit %lX", GetSelectorLimit(spare));
        put(line);
        got = AllocSelector(spare);
        for (n = 0; got && n < 8000 && rights(got + n * 8) && GetSelectorBase(got + n * 8) == (DWORD)n << 16; n++)
            ;
        wsprintf(line, "a spare one at 0, limit %lX: AllocSelector gives %s, in a row %d", GetSelectorLimit(spare),
                 (LPSTR)(got ? "one" : "0"), n);
        if (got) {
            origin = 0;
            show(got);
            FreeSelector(got);
            lstrcat(line, ", freed leaves");
            show(got);
            show(got + 8);
        }
        put(line);
    }
    if (array) more(array, access);
    if (array) last(array, access);
    put("done");
    return 0;
}
