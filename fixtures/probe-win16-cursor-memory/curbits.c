/* What a 16-bit program finds and may change in a cursor's or an icon's
   memory: the handle locked as a global block. README.md says how to run
   it. */
#include <windows.h>

#define LOG "C:\\PRB\\CURBITS.TXT"

static char line[400];
static HINSTANCE self;

static void put(LPCSTR text) {
    HFILE out = _lopen(LOG, OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, text, lstrlen(text));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

/* Row y of the picture as it is drawn on white and on black, a digit for
   four pixels: which of them are white. */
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

static void bytes(BYTE FAR *p, int from, int n) {
    int i;
    lstrcat(line, " ");
    for (i = from; i < from + n; i++) wsprintf(line + lstrlen(line), "%02X", p[i]);
}

static void one(LPCSTR name, HCURSOR h, BOOL change) {
    BYTE FAR *p, FAR *q;
    DWORD size = GlobalSize(h);
    int i;
    wsprintf(line, "%s: handle %s, flags %04X, size %lu", name, (LPSTR)(h ? "yes" : "none"),
             GlobalFlags(h), size);
    put(line);
    p = (BYTE FAR *)LockResource(h);
    if (!p) {
        put("  LockResource gives null");
        return;
    }
    q = (BYTE FAR *)GlobalLock(h);
    wsprintf(line, "  LockResource gives a pointer, GlobalLock %s, header",
             (LPSTR)(q == p ? "the same" : q ? "another" : "null"));
    bytes(p, 0, 12);
    put(line);
    for (i = 0; i < 2; i++) {
        wsprintf(line, "  row %d of the first mask, of the second", i);
        bytes(p, 12 + i * 4, 4);
        bytes(p, 12 + 128 + i * 4, 4);
        lstrcat(line, ", drawn");
        drawn(h, i);
        put(line);
    }
    if (change) {
        /* Rows 0 and 1: 8 black, 8 white, 8 clear, 8 inverted. */
        for (i = 0; i < 2; i++) {
            BYTE FAR *a = p + 12 + i * 4, FAR *x = a + 128;
            a[0] = 0; x[0] = 0;
            a[1] = 0; x[1] = 0xFF;
            a[2] = 0xFF; x[2] = 0;
            a[3] = 0xFF; x[3] = 0xFF;
        }
        lstrcpy(line, "  changed, still locked: drawn");
        drawn(h, 0);
        put(line);
        GlobalUnlock(h);
        GlobalUnlock(h);
        lstrcpy(line, "  changed, unlocked: drawn");
        drawn(h, 0);
        put(line);
        {
            HCURSOR copy = CopyCursor(self, h);
            lstrcpy(line, "  CopyCursor of it: drawn");
            drawn(copy, 0);
            put(line);
            DestroyCursor(copy);
        }
        p = (BYTE FAR *)GlobalLock(h);
        p[0] = 5;
        GlobalUnlock(h);
        p = (BYTE FAR *)GlobalLock(h);
        lstrcpy(line, "  hot spot set to 5: header");
        bytes(p, 0, 4);
        put(line);
    }
    GlobalUnlock(h);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    static BYTE and[128], xor[128];
    HCURSOR h;
    int i;
    self = inst;
    _lclose(_lcreat(LOG, 0));
    for (i = 0; i < 128; i++) {
        and[i] = (BYTE)(i % 4 < 2 ? 0x0F : 0xFF);
        xor[i] = (BYTE)(i % 4 == 1 ? 0x3C : 0);
    }
    h = CreateCursor(inst, 3, 7, 32, 32, and, xor);
    one("CreateCursor", h, TRUE);
    DestroyCursor(h);
    wsprintf(line, "  destroyed: flags %04X", GlobalFlags(h));
    put(line);
    h = LoadCursor(inst, "TEST");
    one("LoadCursor of the program's", h, TRUE);
    wsprintf(line, "  loaded again: %s", (LPSTR)(LoadCursor(inst, "TEST") == h ? "the same" : "another"));
    put(line);
    h = CreateIcon(inst, 32, 32, 1, 1, and, xor);
    one("CreateIcon, 1 bit", h, TRUE);
    DestroyIcon(h);
    one("LoadCursor of IDC_ARROW", LoadCursor(NULL, IDC_ARROW), FALSE);
    one("LoadIcon of IDI_HAND", LoadIcon(NULL, IDI_HAND), FALSE);
    put("done");
    return 0;
}
