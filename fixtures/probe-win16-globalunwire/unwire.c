/* What GlobalWire, GlobalUnWire, GlobalFix, GlobalUnfix, GlobalUnlock,
   LockSegment and UnlockSegment give as a global block's locks go up and
   down. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\UNWIRE.TXT"

/* The real type: windows.h leaves out what GlobalUnfix gives. */
typedef DWORD(WINAPI *CALL)(HGLOBAL);

static char line[900];

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

/* One call: AX as it comes back, and the block's flags after it. The
   segment functions take the selector. */
static void step(CALL call, LPCSTR name, HGLOBAL h, HGLOBAL sel, BOOL pointer) {
    BOOL segment = *name == 'S' || name[0] == 'U' && name[2] == 'L' && name[6] == 'S';
    DWORD r = call(segment ? sel : h);
    if (segment)
        lstrcat(line, " ");
    if (segment)
        lstrcat(line, name);
    else if (pointer)
        wsprintf(line + lstrlen(line), " %s=%s", name, (LPSTR)(r ? "pointer" : "null"));
    else
        wsprintf(line + lstrlen(line), " %s=%u", name, LOWORD(r));
    wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
}

/* UnlockSegment's AX, which windows.h leaves out. */
static UINT result(HGLOBAL sel) {
    return LOWORD(((CALL)GetProcAddress(GetModuleHandle("KERNEL"), "UNLOCKSEGMENT"))(sel));
}

static void segment(LPCSTR kind, UINT flags) {
    HGLOBAL h = GlobalAlloc(flags, 1000);
    HGLOBAL sel = (HGLOBAL)HIWORD(GlobalLock(h));
    wsprintf(line, "%s, handle %04X, selector %04X: LockSegment %04X, of the handle %04X", kind, h, sel,
             LockSegment((UINT)sel), LockSegment((UINT)h));
    wsprintf(line + lstrlen(line), ", UnlockSegment %04X, of the handle %04X", result(sel), result(h));
    put(line);
}

static void one(LPCSTR kind, UINT flags) {
    static const char *locks[4] = {"GLOBALWIRE", "GLOBALLOCK", "GLOBALFIX", "LOCKSEGMENT"};
    static const char *unlocks[4] = {"GLOBALUNWIRE", "GLOBALUNLOCK", "GLOBALUNFIX", "UNLOCKSEGMENT"};
    HINSTANCE kernel = GetModuleHandle("KERNEL");
    int up, down, i;
    for (up = 0; up < 4; up++)
        for (down = 0; down < 4; down++) {
            HGLOBAL h = GlobalAlloc(flags, 1000);
            HGLOBAL sel = (HGLOBAL)HIWORD(GlobalLock(h));
            CALL lock = (CALL)GetProcAddress(kernel, locks[up]);
            CALL unlock = (CALL)GetProcAddress(kernel, unlocks[down]);
            LPCSTR on = locks[up] + (up < 3 ? 6 : 4), off = unlocks[down] + (down < 3 ? 6 : 0);
            GlobalUnlock(h);
            wsprintf(line, "%s: %04X", kind, GlobalFlags(h));
            for (i = 0; i < 2; i++) step(lock, on, h, sel, up < 2);
            /* As far as the count goes, and once more. */
            for (i = 0; i < 3; i++) step(unlock, off, h, sel, FALSE);
            put(line);
            GlobalFree(h);
        }
}

/* A KERNEL call by its name, which has the results windows.h leaves out. */
static DWORD run(LPCSTR name, UINT arg) {
    return ((CALL)GetProcAddress(GetModuleHandle("KERNEL"), name))((HGLOBAL)arg);
}

/* `times` calls of `name` with `arg`: each one's AX and h's flags. */
static void calls(LPCSTR name, UINT arg, HGLOBAL h, int times) {
    wsprintf(line + lstrlen(line), ", %s", name);
    while (times--) {
        UINT ax = LOWORD(run(name, arg));
        if (ax && (ax == (UINT)h || ax == ((UINT)h | 1)))
            lstrcat(line, ax == (UINT)h ? " handle" : " selector");
        else
            wsprintf(line + lstrlen(line), " %u", ax);
        wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
    }
}

/* Three locks and four unlocks of each pair, and page locks of a block
   with no other lock and with two. */
static void counts(LPCSTR kind, UINT flags) {
    static const char *pairs[4][2] = {{"GLOBALLOCK", "GLOBALUNLOCK"},
                                      {"GLOBALWIRE", "GLOBALUNWIRE"},
                                      {"LOCKSEGMENT", "UNLOCKSEGMENT"},
                                      {"GLOBALPAGELOCK", "GLOBALPAGEUNLOCK"}};
    int i;
    for (i = 0; i < 5; i++) {
        HGLOBAL h = GlobalAlloc(flags, 1000);
        UINT sel = HIWORD(GlobalLock(h)), arg = i < 2 ? (UINT)h : sel;
        const char **pair = pairs[i < 3 ? i : 3];
        GlobalUnlock(h);
        wsprintf(line, "%s", kind);
        if (i == 4) calls("GLOBALFIX", (UINT)h, h, 0);
        if (i == 4) run("GLOBALFIX", (UINT)h), run("GLOBALFIX", (UINT)h);
        calls(pair[0], arg, h, 3);
        put(line);
        lstrcpy(line, " ");
        calls(pair[1], arg, h, 4);
        put(line);
        GlobalFree(h);
    }
}

/* TOOLHELP's GLOBALENTRY as far as wcPageLock, and room for the rest. */
typedef struct {
    DWORD dwSize, dwAddress, dwBlockSize;
    HGLOBAL hBlock;
    WORD wcLock, wcPageLock, rest[9];
} ENTRY;

static void more(void) {
    BOOL(WINAPI *entry)(ENTRY FAR *, HGLOBAL);
    ENTRY e;
    HGLOBAL h;
    UINT sel, alias, ds = HIWORD((LPSTR)line);
    int i;
    counts("fixed", GMEM_FIXED);
    counts("moveable", GMEM_MOVEABLE);
    counts("discardable", GMEM_MOVEABLE | GMEM_DISCARDABLE);

    h = (HGLOBAL)LOWORD(GlobalHandle(ds));
    wsprintf(line, "the program's data segment: %04X", GlobalFlags(h));
    calls("LOCKSEGMENT", (UINT)-1, h, 2);
    calls("UNLOCKSEGMENT", (UINT)-1, h, 2);
    calls("GLOBALLOCK", (UINT)h, h, 2);
    calls("GLOBALUNLOCK", (UINT)h, h, 2);
    put(line);

    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
    GlobalDiscard(h);
    wsprintf(line, "discarded, handle %04X: GlobalWire %08lX", h, run("GLOBALWIRE", (UINT)h));
    wsprintf(line + lstrlen(line), " GlobalLock %08lX", run("GLOBALLOCK", (UINT)h));
    wsprintf(line + lstrlen(line), " GlobalFix %08lX", run("GLOBALFIX", (UINT)h));
    calls("GLOBALUNLOCK", (UINT)h, h, 1);
    calls("GLOBALWIRE", (UINT)h, h, 1);
    calls("GLOBALLOCK", (UINT)h, h, 1);
    calls("GLOBALFIX", (UINT)h, h, 1);
    calls("GLOBALUNFIX", (UINT)h, h, 1);
    calls("GLOBALUNWIRE", (UINT)h, h, 1);
    calls("LOCKSEGMENT", (UINT)h, h, 1);
    calls("UNLOCKSEGMENT", (UINT)h, h, 1);
    calls("GLOBALPAGELOCK", (UINT)h, h, 1);
    calls("GLOBALPAGEUNLOCK", (UINT)h, h, 1);
    lstrcat(line, ", by its selector");
    calls("GLOBALPAGELOCK", (UINT)h | 1, h, 1);
    calls("GLOBALPAGEUNLOCK", (UINT)h | 1, h, 1);
    put(line);

    h = GlobalAlloc(GMEM_MOVEABLE, 0);
    wsprintf(line, "of 0 bytes: %s", (LPSTR)(h ? "a handle" : "0"));
    if (h) calls("GLOBALWIRE", (UINT)h, h, 1);
    if (h) calls("GLOBALUNWIRE", (UINT)h, h, 1);
    put(line);

    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    lstrcpy(line, "page locks by the handle");
    calls("GLOBALPAGELOCK", (UINT)h, h, 2);
    calls("GLOBALPAGEUNLOCK", (UINT)h, h, 3);
    calls("GLOBALFIX", (UINT)h, h, 1);
    calls("GLOBALUNFIX", (UINT)h, h, 1);
    put(line);
    GlobalFree(h);

    /* A count of 255, which a page unlock leaves. */
    for (i = 0; i < 8; i++) {
        static const char *at255[] = {"GLOBALUNWIRE", "GLOBALUNLOCK", "GLOBALWIRE", "GLOBALLOCK",
                                      "LOCKSEGMENT", "UNLOCKSEGMENT", "GLOBALPAGELOCK", "GLOBALPAGEUNLOCK"};
        h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
        sel = HIWORD(GlobalLock(h));
        GlobalUnlock(h);
        run("GLOBALPAGELOCK", sel);
        run("GLOBALPAGELOCK", sel);
        run("GLOBALUNWIRE", (UINT)h);
        run("GLOBALUNWIRE", (UINT)h);
        run("GLOBALPAGEUNLOCK", sel);
        wsprintf(line, "discardable at 255: %04X", GlobalFlags(h));
        calls(at255[i], i < 4 ? (UINT)h : sel, h, 2);
        put(line);
        GlobalFree(h);
    }

    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    sel = HIWORD(GlobalLock(h));
    lstrcpy(line, "page locks in the count");
    calls("GLOBALWIRE", (UINT)h, h, 0);
    run("GLOBALWIRE", (UINT)h);
    calls("GLOBALPAGELOCK", sel, h, 1);
    calls("GLOBALUNWIRE", (UINT)h, h, 3);
    calls("GLOBALPAGEUNLOCK", sel, h, 2);
    put(line);
    GlobalFree(h);

    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
    sel = HIWORD(GlobalLock(h));
    GlobalUnlock(h);
    lstrcpy(line, "a page lock alone");
    calls("GLOBALPAGELOCK", sel, h, 1);
    wsprintf(line + lstrlen(line), ", GlobalDiscard %s", (LPSTR)(GlobalDiscard(h) ? "does it" : "doesn't"));
    wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
    calls("GLOBALPAGEUNLOCK", sel, h, 1);
    put(line);
    GlobalFree(h);

    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    sel = HIWORD(GlobalLock(h));
    alias = AllocSelector(sel);
    lstrcpy(line, "by a second selector of the block");
    calls("LOCKSEGMENT", alias, h, 1);
    calls("UNLOCKSEGMENT", alias, h, 1);
    calls("GLOBALPAGELOCK", alias, h, 1);
    calls("GLOBALPAGEUNLOCK", alias, h, 1);
    put(line);
    FreeSelector(alias);
    GlobalFree(h);

    h = GlobalAlloc(GMEM_MOVEABLE, 100000L);
    sel = HIWORD(GlobalLock(h)) + 8;
    lstrcpy(line, "by the second 64 KB's selector");
    calls("LOCKSEGMENT", sel, h, 1);
    calls("UNLOCKSEGMENT", sel, h, 1);
    calls("GLOBALPAGELOCK", sel, h, 1);
    calls("GLOBALPAGEUNLOCK", sel, h, 1);
    put(line);
    GlobalFree(h);

    sel -= 8;
    lstrcpy(line, "of a freed block");
    calls("GLOBALPAGELOCK", sel, h, 1);
    calls("GLOBALPAGEUNLOCK", sel, h, 1);
    lstrcat(line, ", of 0");
    calls("GLOBALPAGELOCK", 0, h, 1);
    calls("GLOBALPAGEUNLOCK", 0, h, 1);
    put(line);

    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    for (i = 0; i < 254; i++) run("GLOBALFIX", (UINT)h);
    wsprintf(line, "254 GlobalFix/%04X", GlobalFlags(h));
    for (i = 0; i < 3; i++) {
        run("GLOBALFIX", (UINT)h);
        wsprintf(line + lstrlen(line), ", one more/%04X", GlobalFlags(h));
    }
    for (i = 0; i < 3; i++) {
        run("GLOBALUNFIX", (UINT)h);
        wsprintf(line + lstrlen(line), ", GlobalUnfix/%04X", GlobalFlags(h));
    }
    put(line);

    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
    lstrcpy(line, "locked, then made one that isn't discardable");
    GlobalLock(h);
    GlobalReAlloc(h, 0, GMEM_MODIFY | GMEM_MOVEABLE);
    wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
    calls("GLOBALUNLOCK", (UINT)h, h, 1);
    put(line);

    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    sel = HIWORD(GlobalLock(h));
    run("GLOBALFIX", (UINT)h);
    run("GLOBALPAGELOCK", sel);
    entry = (void FAR *)GetProcAddress(LoadLibrary("TOOLHELP.DLL"), "GLOBALENTRYHANDLE");
    e.dwSize = 36;
    i = entry(&e, h);
    wsprintf(line, "TOOLHELP after GlobalFix and GlobalPageLock: %d wcLock %u wcPageLock %u", i, e.wcLock,
             e.wcPageLock);
    put(line);
}

/* 300 page locks and as many unlocks, with each result and the flags at
   the counts around 255 and at the ends. */
static void pages(LPCSTR kind, UINT flags) {
    static const char *names[2] = {"GLOBALPAGELOCK", "GLOBALPAGEUNLOCK"};
    HGLOBAL h = GlobalAlloc(flags, 1000);
    UINT sel = HIWORD(GlobalLock(h));
    int half, i;
    GlobalUnlock(h);
    for (half = 0; half < 2; half++) {
        wsprintf(line, "%s, 300 times %s:", kind, (LPSTR)names[half]);
        for (i = 1; i <= 300; i++) {
            UINT ax = LOWORD(run(names[half], sel));
            if (i == 1 || i == 44 || i == 45 || i == 46 || i > 252 && i < 259 || i > 298)
                wsprintf(line + lstrlen(line), " %d. %u/%04X", i, ax, GlobalFlags(h));
        }
        put(line);
    }
    GlobalFree(h);
}

/* The eight calls at a count of 255, for the other blocks. */
static void at_255(LPCSTR kind, UINT flags) {
    static const char *names[8] = {"GLOBALUNWIRE", "GLOBALUNLOCK", "GLOBALWIRE", "GLOBALLOCK",
                                   "LOCKSEGMENT", "UNLOCKSEGMENT", "GLOBALPAGELOCK", "GLOBALPAGEUNLOCK"};
    int i;
    for (i = 0; i < 8; i++) {
        HGLOBAL h = GlobalAlloc(flags, 1000);
        UINT sel = HIWORD(GlobalLock(h));
        GlobalUnlock(h);
        run("GLOBALPAGELOCK", sel);
        run("GLOBALPAGELOCK", sel);
        run("GLOBALUNWIRE", (UINT)h);
        run("GLOBALUNWIRE", (UINT)h);
        run("GLOBALPAGEUNLOCK", sel);
        wsprintf(line, "%s at 255: %04X", kind, GlobalFlags(h));
        calls(names[i], i < 4 ? (UINT)h : sel, h, 2);
        put(line);
        GlobalFree(h);
    }
}

/* The calls with the block's selector where they take its handle. */
static void by_selector(LPCSTR kind, UINT flags) {
    static const char *names[6] = {"GLOBALWIRE", "GLOBALUNWIRE", "GLOBALFIX", "GLOBALUNFIX", "GLOBALLOCK", "GLOBALUNLOCK"};
    HGLOBAL h = GlobalAlloc(flags, 1000);
    UINT sel = HIWORD(GlobalLock(h));
    int i;
    GlobalUnlock(h);
    wsprintf(line, "%s, by its selector: %04X", kind, GlobalFlags(h));
    for (i = 0; i < 6; i++) calls(names[i], sel, h, i & 1 ? 2 : 1);
    put(line);
    GlobalFree(h);
}

static void extra(void) {
    static const char *names[10] = {"GLOBALWIRE", "GLOBALUNWIRE", "GLOBALFIX", "GLOBALUNFIX", "GLOBALLOCK",
                                    "GLOBALUNLOCK", "GLOBALPAGELOCK", "GLOBALPAGEUNLOCK", "LOCKSEGMENT", "UNLOCKSEGMENT"};
    HGLOBAL h, block;
    UINT sel, freed;
    int i, k;
    pages("moveable", GMEM_MOVEABLE);
    pages("discardable", GMEM_MOVEABLE | GMEM_DISCARDABLE);
    at_255("fixed", GMEM_FIXED);
    at_255("moveable", GMEM_MOVEABLE);
    by_selector("fixed", GMEM_FIXED);
    by_selector("moveable", GMEM_MOVEABLE);
    by_selector("discardable", GMEM_MOVEABLE | GMEM_DISCARDABLE);

    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
    sel = HIWORD(GlobalLock(h));
    GlobalUnlock(h);
    lstrcpy(line, "a page lock with a count of 0");
    calls("GLOBALPAGELOCK", sel, h, 1);
    calls("GLOBALUNWIRE", (UINT)h, h, 2);
    wsprintf(line + lstrlen(line), ", GlobalDiscard %s", (LPSTR)(GlobalDiscard(h) ? "does it" : "doesn't"));
    wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
    calls("GLOBALPAGEUNLOCK", sel, h, 1);
    put(line);
    GlobalFree(h);

    /* What is no block: 0, a freed one's handle and selector, and numbers
       that never were one. GlobalWire's AX:DX is a pointer. */
    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    freed = HIWORD(GlobalLock(h));
    GlobalFree(h);
    for (i = 0; i < 10; i++) {
        wsprintf(line, "%s of no block:", (LPSTR)names[i]);
        for (k = 0; k < 5; k++) {
            UINT arg = k == 0 ? 0 : k == 1 ? (UINT)h : k == 2 ? freed : k == 3 ? 0x7FF6 : 0x7FF7;
            DWORD r = run(names[i], arg);
            wsprintf(line + lstrlen(line), " %s", (LPSTR)(k == 0 ? "0" : k == 1 ? "freed handle" : k == 2 ? "freed selector" : k == 3 ? "7FF6" : "7FF7"));
            if (LOWORD(r) == arg && arg) lstrcat(line, " AX=the same");
            else wsprintf(line + lstrlen(line), " AX=%u", LOWORD(r));
            if (i == 0 || i == 4) wsprintf(line + lstrlen(line), " DX=%u", HIWORD(r));
        }
        put(line);
    }

    block = (HGLOBAL)LOWORD(GlobalHandle(HIWORD((LPSTR)line)));
    sel = HIWORD((LPSTR)line);
    wsprintf(line, "the program's data segment: %04X", GlobalFlags(block));
    calls("GLOBALWIRE", (UINT)block, block, 2);
    calls("GLOBALUNWIRE", (UINT)block, block, 3);
    calls("GLOBALFIX", (UINT)block, block, 2);
    calls("GLOBALUNFIX", (UINT)block, block, 3);
    calls("GLOBALPAGELOCK", sel, block, 2);
    calls("GLOBALPAGEUNLOCK", sel, block, 3);
    put(line);
}

/* A block's wcLock and wcPageLock, as TOOLHELP has them. */
static void kept_counts(HGLOBAL h) {
    ENTRY e;
    BOOL(WINAPI *entry)(ENTRY FAR *, HGLOBAL);
    int ok;
    entry = (void FAR *)GetProcAddress(LoadLibrary("TOOLHELP.DLL"), "GLOBALENTRYHANDLE");
    e.dwSize = 36;
    ok = entry(&e, h);
    wsprintf(line + lstrlen(line), " (TOOLHELP %d: %u, %u)", ok, e.wcLock, e.wcPageLock);
}

static void discard(HGLOBAL h) {
    wsprintf(line + lstrlen(line), ", GlobalDiscard %s", (LPSTR)(GlobalDiscard(h) ? "does it" : "doesn't"));
    wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
}

/* Page locks that are left on a block as it is discarded, then the block
   made anew; and which locks keep GlobalDiscard from it. */
static void kept(void) {
    static const char *locks[4] = {"GLOBALWIRE", "GLOBALLOCK", "GLOBALFIX", "LOCKSEGMENT"};
    int unlock, i;
    for (unlock = 0; unlock < 2; unlock++) {
        HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
        UINT sel = HIWORD(GlobalLock(h));
        GlobalUnlock(h);
        wsprintf(line, "two page locks kept, %d taken while discarded:", unlock);
        calls("GLOBALPAGELOCK", sel, h, 2);
        calls("GLOBALUNWIRE", (UINT)h, h, 2);
        kept_counts(h);
        discard(h);
        kept_counts(h);
        if (unlock) {
            calls("GLOBALPAGEUNLOCK", sel, h, 1);
            kept_counts(h);
        }
        wsprintf(line + lstrlen(line), ", GlobalReAlloc %s", (LPSTR)(GlobalReAlloc(h, 1000, GMEM_MOVEABLE) ? "does it" : "doesn't"));
        wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
        kept_counts(h);
        sel = HIWORD(GlobalLock(h));
        GlobalUnlock(h);
        calls("GLOBALPAGELOCK", sel, h, 1);
        kept_counts(h);
        calls("GLOBALPAGEUNLOCK", sel, h, 3);
        kept_counts(h);
        put(line);
    }
    for (i = 0; i < 4; i++) {
        HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
        UINT sel = HIWORD(GlobalLock(h));
        GlobalUnlock(h);
        lstrcpy(line, "locked once:");
        calls(locks[i], i < 3 ? (UINT)h : sel, h, 1);
        discard(h);
        put(line);
    }
    {
        HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
        for (i = 0; i < 255; i++) run("GLOBALFIX", (UINT)h);
        wsprintf(line, "discardable, 255 times GlobalFix/%04X", GlobalFlags(h));
        discard(h);
        put(line);
    }
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    HGLOBAL h, sel;
    _lclose(_lcreat(LOG, 0));
    one("fixed", GMEM_FIXED);
    one("moveable", GMEM_MOVEABLE);
    one("discardable", GMEM_MOVEABLE | GMEM_DISCARDABLE);
    /* As EcoQuest 2 has its blocks: locked in the linear memory too. */
    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 1000);
    sel = (HGLOBAL)HIWORD(GlobalWire(h));
    wsprintf(line, "wired: %04X", GlobalFlags(h));
    wsprintf(line + lstrlen(line), ", GlobalPageLock %u", GlobalPageLock(sel));
    wsprintf(line + lstrlen(line), "/%04X,", GlobalFlags(h));
    wsprintf(line + lstrlen(line), " again %u", GlobalPageLock(sel));
    wsprintf(line + lstrlen(line), "/%04X,", GlobalFlags(h));
    wsprintf(line + lstrlen(line), " GlobalPageUnlock %u", GlobalPageUnlock(sel));
    wsprintf(line + lstrlen(line), "/%04X,", GlobalFlags(h));
    wsprintf(line + lstrlen(line), " again %u", GlobalPageUnlock(sel));
    wsprintf(line + lstrlen(line), "/%04X,", GlobalFlags(h));
    wsprintf(line + lstrlen(line), " GlobalUnWire of the page-locked %u,", (GlobalPageLock(sel), GlobalUnWire(h)));
    GlobalPageUnlock(sel);
    wsprintf(line + lstrlen(line), " GlobalUnWire %u", GlobalUnWire(h));
    put(line);
    GlobalFree(h);
    wsprintf(line, "a freed block: GlobalUnWire %u, GlobalUnlock %u", GlobalUnWire(h), GlobalUnlock(h));
    put(line);
    h = GlobalAlloc(GMEM_MOVEABLE | GMEM_DISCARDABLE, 1000);
    GlobalDiscard(h);
    wsprintf(line, "a discarded block: %04X, GlobalUnWire %u", GlobalFlags(h), GlobalUnWire(h));
    put(line);
    segment("moveable", GMEM_MOVEABLE);
    segment("fixed", GMEM_FIXED);
    segment("discardable", GMEM_MOVEABLE | GMEM_DISCARDABLE);
    wsprintf(line, "DS %04X: LockSegment of -1 %04X, UnlockSegment %04X", HIWORD((LPSTR)line),
             LockSegment((UINT)-1), result((HGLOBAL)-1));
    put(line);
    h = GlobalAlloc(GMEM_MOVEABLE, 1000);
    GlobalFree(h);
    wsprintf(line, "a freed one: LockSegment %04X, UnlockSegment %04X", LockSegment((UINT)h | 1), result(h));
    put(line);
    more();
    extra();
    pages("fixed", GMEM_FIXED);
    kept();
    put("done");
    return 0;
}
