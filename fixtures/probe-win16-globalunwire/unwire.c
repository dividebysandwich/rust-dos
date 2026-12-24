/* What GlobalWire, GlobalUnWire, GlobalFix, GlobalUnfix and GlobalUnlock
   give as a global block's locks go up and down. README.md says how to run
   it. */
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

/* One call: AX as it comes back, and the block's flags after it. */
static void step(CALL call, LPCSTR name, HGLOBAL h, BOOL pointer) {
    DWORD r = call(h);
    if (pointer)
        wsprintf(line + lstrlen(line), " %s=%s", name, (LPSTR)(r ? "pointer" : "null"));
    else
        wsprintf(line + lstrlen(line), " %s=%u", name, LOWORD(r));
    wsprintf(line + lstrlen(line), "/%04X", GlobalFlags(h));
}

static void one(LPCSTR kind, UINT flags) {
    static const char *locks[3] = {"GLOBALWIRE", "GLOBALLOCK", "GLOBALFIX"};
    static const char *unlocks[3] = {"GLOBALUNWIRE", "GLOBALUNLOCK", "GLOBALUNFIX"};
    HINSTANCE kernel = GetModuleHandle("KERNEL");
    int up, down, i;
    for (up = 0; up < 3; up++)
        for (down = 0; down < 3; down++) {
            HGLOBAL h = GlobalAlloc(flags, 1000);
            CALL lock = (CALL)GetProcAddress(kernel, locks[up]);
            CALL unlock = (CALL)GetProcAddress(kernel, unlocks[down]);
            wsprintf(line, "%s: %04X", kind, GlobalFlags(h));
            for (i = 0; i < 2; i++) step(lock, locks[up] + 6, h, up < 2);
            /* As far as the count goes, and once more. */
            for (i = 0; i < 3; i++) step(unlock, unlocks[down] + 6, h, FALSE);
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
    wsprintf(line + lstrlen(line), " GlobalPageUnlock %u,", GlobalPageUnlock(sel));
    wsprintf(line + lstrlen(line), " GlobalUnWire %u", GlobalUnWire(h));
    put(line);
    GlobalFree(h);
    wsprintf(line, "a freed block: GlobalUnWire %u, GlobalUnlock %u", GlobalUnWire(h), GlobalUnlock(h));
    put(line);
    put("done");
    return 0;
}
