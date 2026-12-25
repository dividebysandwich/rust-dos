/* What GlobalWire, GlobalUnWire, GlobalFix, GlobalUnfix, GlobalUnlock,
   LockSegment and UnlockSegment give as a global block's locks go up and
   down. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\UNWIRE.TXT"

/* The real type: windows.h leaves out what GlobalUnfix gives. */
typedef DWORD(WINAPI *CALL)(HGLOBAL);

static char line[300];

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
    put("done");
    return 0;
}
