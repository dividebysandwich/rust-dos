/* What the other calls make of a cursor's handle and its memory: the global
   memory calls, a size and a hot spot written into it, CopyIcon, and the
   same cursor loaded again. README.md says how to run it. */
#include <windows.h>

#define LOG "C:\\PRB\\CURCALL.TXT"

/* USER.395 of Windows 95 and later. */
typedef struct {
    BOOL icon;
    WORD x, y;
    HBITMAP mask, color;
} INFO;
typedef BOOL (WINAPI *GETICONINFO)(HICON, INFO FAR *);

static char line[400];
static HINSTANCE self;
static GETICONINFO get_info;
static BYTE and[128], xor[128];

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

/* Row y on white and on black, a digit for four pixels. */
static void drawn(HCURSOR h, int y) {
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bitmap = CreateCompatibleBitmap(screen, 32, 32);
    HBITMAP old = SelectObject(dc, bitmap);
    int black, x;
    for (black = 0; black < 2; black++) {
        PatBlt(dc, 0, 0, 32, 32, black ? BLACKNESS : WHITENESS);
        DrawIcon(dc, 0, 0, h);
        lstrcat(line, black ? "/" : " ");
        for (x = 0; x < 32; x += 4) {
            int i, four = 0;
            for (i = 0; i < 4; i++) four = four * 2 + (GetPixel(dc, x + i, y) == RGB(255, 255, 255));
            wsprintf(line + lstrlen(line), "%X", four);
        }
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}

static void header(BYTE FAR *p) {
    int i;
    lstrcat(line, " header ");
    for (i = 0; p && i < 12; i++) wsprintf(line + lstrlen(line), "%02X", p[i]);
}

static void info(LPCSTR what, HCURSOR h) {
    INFO i;
    BOOL ok;
    if (!get_info) return;
    i.x = i.y = 0xEEEE;
    ok = get_info(h, &i);
    wsprintf(line, "  GetIconInfo %s: %d, hot spot %d,%d", what, ok, i.x, i.y);
    put(line);
    if (ok) {
        DeleteObject(i.mask);
        if (i.color) DeleteObject(i.color);
    }
}

static LPCSTR same(DWORD value, HGLOBAL h, UINT sel) {
    if (!value) return "null";
    if (LOWORD(value) == (WORD)h && HIWORD(value) == sel) return "the handle, the selector";
    if (LOWORD(value) == sel && HIWORD(value) == sel) return "the selector twice";
    return LOWORD(value) == (WORD)h ? "the handle, another selector" : "another handle";
}

static HCURSOR make(void) {
    return CreateCursor(self, 3, 7, 32, 32, and, xor);
}

/* Rows 0 and 1: 8 black, 8 white, 8 clear, 8 inverted. */
static void paint(BYTE FAR *p) {
    int i;
    for (i = 0; i < 2; i++) {
        BYTE FAR *a = p + 12 + i * 4, FAR *x = a + 128;
        a[0] = 0; x[0] = 0;
        a[1] = 0; x[1] = 0xFF;
        a[2] = 0xFF; x[2] = 0;
        a[3] = 0xFF; x[3] = 0xFF;
    }
}

static void calls(LPCSTR name, HCURSOR h) {
    BYTE FAR *p = (BYTE FAR *)GlobalLock(h), FAR *q;
    UINT sel = SELECTOROF(p);
    int i;
    wsprintf(line, "%s: the pointer's offset %04X, the handle is the selector %s", name, OFFSETOF(p),
             (LPSTR)((WORD)h == sel ? "yes" : ((WORD)h | 1) == sel ? "but for bit 0" : "no"));
    put(line);
    wsprintf(line, "  GlobalHandle of the handle: %s", (LPSTR)same(GlobalHandle((UINT)h), h, sel));
    put(line);
    wsprintf(line, "  GlobalHandle of the selector: %s", (LPSTR)same(GlobalHandle(sel), h, sel));
    put(line);
    i = GlobalUnlock(h);
    wsprintf(line, "  GlobalUnlock %d", i);
    i = GlobalUnlock(h);
    wsprintf(line + lstrlen(line), ", again %d, flags %04X", i, GlobalFlags(h));
    put(line);
    q = (BYTE FAR *)GlobalLock(h);
    wsprintf(line, "  locked again: %s", (LPSTR)(q == p ? "the same pointer" : q ? "another" : "null"));
    put(line);
    GlobalUnlock(h);
    q = (BYTE FAR *)GlobalWire(h);
    wsprintf(line, "  GlobalWire: %s, flags %04X", (LPSTR)(q == p ? "the same pointer" : q ? "another" : "null"),
             GlobalFlags(h));
    put(line);
    for (i = 0; i < 4; i++) {
        int left = GlobalUnWire(h);
        wsprintf(line, "  GlobalUnWire: %d, flags %04X", left, GlobalFlags(h));
        put(line);
    }
    GlobalFix(h);
    wsprintf(line, "  GlobalFix: flags %04X", GlobalFlags(h));
    GlobalUnfix(h);
    wsprintf(line + lstrlen(line), ", GlobalUnfix: flags %04X", GlobalFlags(h));
    put(line);
    q = (BYTE FAR *)LockResource(h);
    wsprintf(line, "  LockResource: %s", (LPSTR)(q == p ? "the same pointer" : q ? "another" : "null"));
    put(line);
}

/* What is left of the cursor h, which lost `value` to the call `name`. */
static void left(LPCSTR name, HGLOBAL value, HCURSOR h) {
    wsprintf(line, "%s: %s, size %lu, flags %04X, drawn", name,
             (LPSTR)(!value ? "0" : value == (HGLOBAL)h ? "the handle" : "another"), GlobalSize(h), GlobalFlags(h));
    drawn(h, 0);
    put(line);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    HCURSOR h, copy;
    BYTE FAR *p;
    int i;
    self = inst;
    _lclose(_lcreat(LOG, 0));
    get_info = (GETICONINFO)GetProcAddress(GetModuleHandle("USER"), MAKEINTRESOURCE(395));
    for (i = 0; i < 128; i++) {
        and[i] = (BYTE)(i % 4 < 2 ? 0x0F : 0xFF);
        xor[i] = (BYTE)(i % 4 == 1 ? 0x3C : 0);
    }

    h = make();
    calls("CreateCursor", h);
    DestroyCursor(h);
    calls("LoadCursor of the program's", LoadCursor(inst, "TEST"));

    h = make();
    put("CreateCursor, hot spot 3,7");
    info("before", h);
    p = (BYTE FAR *)GlobalLock(h);
    p[0] = 5;
    p[2] = 9;
    info("with 5,9 written, still locked", h);
    GlobalUnlock(h);
    info("unlocked", h);
    paint(p);
    lstrcpy(line, "  the masks written after the unlock: drawn");
    drawn(h, 0);
    put(line);
    copy = CopyIcon(inst, h);
    lstrcpy(line, "  CopyIcon of it: drawn");
    drawn(copy, 0);
    put(line);
    info("of the copy", copy);
    DestroyIcon(copy);
    DestroyCursor(h);

    h = make();
    p = (BYTE FAR *)GlobalLock(h);
    paint(p);
    p[4] = 16;
    lstrcpy(line, "width 16 written: drawn");
    drawn(h, 0);
    lstrcat(line, ", row 1");
    drawn(h, 1);
    header(p);
    put(line);
    GlobalUnlock(h);
    p = (BYTE FAR *)GlobalLock(h);
    lstrcpy(line, "  unlocked and locked: drawn");
    drawn(h, 0);
    header(p);
    put(line);
    p[4] = 32;
    p[6] = 1;
    lstrcpy(line, "height 1 written: drawn");
    drawn(h, 0);
    lstrcat(line, ", row 1");
    drawn(h, 1);
    header(p);
    put(line);
    GlobalUnlock(h);
    DestroyCursor(h);

    h = LoadCursor(inst, "TEST");
    p = (BYTE FAR *)GlobalLock(h);
    paint(p);
    p[0] = 6;
    GlobalUnlock(h);
    copy = LoadCursor(inst, "TEST");
    wsprintf(line, "a loaded cursor written and loaded again: %s, drawn",
             (LPSTR)(copy == h ? "the same handle" : "another"));
    drawn(copy, 0);
    header((BYTE FAR *)GlobalLock(copy));
    put(line);
    GlobalUnlock(copy);

    /* The calls that change or free the block, each on a cursor of its own. */
    h = make();
    p = (BYTE FAR *)GlobalLock(h);
    i = GlobalPageLock((HGLOBAL)h);
    wsprintf(line, "GlobalPageLock: %d", i);
    i = GlobalPageUnlock((HGLOBAL)h);
    wsprintf(line + lstrlen(line), ", GlobalPageUnlock: %d", i);
    put(line);
    i = FreeResource(h);
    wsprintf(line, "FreeResource: %d, flags %04X, drawn", i, GlobalFlags(h));
    drawn(h, 0);
    put(line);
    DestroyCursor(h);
    h = make();
    p = (BYTE FAR *)GlobalLock(h);
    paint(p);
    GlobalUnlock(h);
    copy = (HCURSOR)GlobalReAlloc(h, GlobalSize(h) + 64, GMEM_MOVEABLE);
    wsprintf(line, "GlobalReAlloc 64 bytes larger: %s, size %lu, drawn",
             (LPSTR)(copy == h ? "the same handle" : copy ? "another" : "0"), GlobalSize(h));
    drawn(h, 0);
    put(line);
    DestroyCursor(h);
    h = make();
    left("nothing", 0, h);
    left("GlobalFree", GlobalFree(h), h);
    h = make();
    i = SELECTOROF(GlobalLock(h));
    GlobalUnlock(h);
    left("GlobalFree of the selector", GlobalFree((HGLOBAL)i), h);
    h = make();
    left("DestroyCursor", (HGLOBAL)!DestroyCursor(h), h);
    h = LoadCursor(inst, "TEST");
    left("FreeResource of a loaded one", (HGLOBAL)FreeResource(h), h);
    h = LoadCursor(inst, "TEST");
    left("  loaded again", 0, h);
    left("GlobalFree of a loaded one", GlobalFree(h), h);
    h = LoadCursor(inst, "TEST");
    left("  loaded again", 0, h);
    h = LoadCursor(NULL, IDC_CROSS);
    left("the system's cross", 0, h);
    left("  FreeResource", (HGLOBAL)FreeResource(h), h);
    h = LoadCursor(NULL, IDC_CROSS);
    left("  loaded again", 0, h);
    left("  GlobalFree", GlobalFree(h), h);
    h = LoadCursor(NULL, IDC_CROSS);
    left("  loaded again", 0, h);
    put("done");
    return 0;
}
