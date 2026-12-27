/* What MCIWnd's palette messages do: MCIWNDM_GETPALETTE, SETPALETTE and
   REALIZE, and WM_QUERYNEWPALETTE and WM_PALETTECHANGED, in a window with
   no device, with a movie of 24 bits, one of 8 bits, and a sound. Each
   line gives the call's answer, the palette the device has, and how many
   of the 200 greens of the program's palette and of the 200 blues of the
   8-bit movie's are in the system palette. A last part has what is to
   paint, a song, and the MCI commands sent directly. For a display of 256
   colours.
   build.sh makes MCIPAL16.EXE, build32.cmd MCIPAL32.EXE; each writes
   C:\PRB\MCIPAL16.TXT or MCIPAL32.TXT. */
#define STRICT
#include <windows.h>
#include <mmsystem.h>

#ifdef _WIN32
#define EXPORTED
#define LOGFILE "C:\\PRB\\MCIPAL32.TXT"
#define VFW "MSVFW32.DLL"
#define VFW_REGISTER "MCIWndRegisterClass"
typedef BOOL (__cdecl *REGISTER)(void);
#else
#define EXPORTED _export
#define LOGFILE "C:\\PRB\\MCIPAL16.TXT"
#define VFW "MSVIDEO.DLL"
#define VFW_REGISTER MAKEINTRESOURCE(251)
typedef BOOL (FAR _cdecl *REGISTER)(void);
#endif

#define M_GETDEVICEID (WM_USER + 100)
#define M_REALIZE (WM_USER + 118)
#define M_GETPALETTE (WM_USER + 126)
#define M_SETPALETTE (WM_USER + 127)
#define M_GETERRORA (WM_USER + 128)
#define F_NOPLAYBAR 0x0002
#define F_NOMENU 0x0008
#define F_NOERRORDLG 0x4000
#define DGV_STATUS_HPAL 0x4004UL
#define S_ITEM 0x0100UL

typedef struct { DWORD callback, ret, item, track; } STATUS;

static HFILE log_file;
static char line[600], text[128];
static unsigned char head[2048], pixels[4096];
static HINSTANCE inst;
static HWND top;

static void put(LPCSTR s)
{
    _lwrite(log_file, s, lstrlen(s));
    _lwrite(log_file, "\r\n", 2);
}

static void d32(unsigned char *p, DWORD v)
{
    p[0] = (BYTE)v; p[1] = (BYTE)(v >> 8); p[2] = (BYTE)(v >> 16); p[3] = (BYTE)(v >> 24);
}

static void name4(unsigned char *p, const char *s)
{
    int i;
    for (i = 0; i < 4; i++) p[i] = (BYTE)s[i];
}

/* An AVI file of `frames` frames of 32 by 24 pixels, uncompressed. With 8
   bits the colours 10 to 209 are blues. */
static void movie(LPCSTR path, int bits, int frames)
{
    int n = 0, i, colors = bits == 8 ? 256 : 0;
    DWORD image = 32L * 24 * (bits / 8), format = 40 + 4L * colors;
    DWORD strl = 4 + 64 + 8 + format, hdrl = 4 + 64 + 8 + strl, movi = 4 + frames * (8 + image);
    unsigned char *p = head;
    HFILE f;
    for (i = 0; i < sizeof head; i++) head[i] = 0;
    for (i = 0; i < sizeof pixels; i++) pixels[i] = (BYTE)(10 + i % 200);
    name4(p, "RIFF"); d32(p + 4, 4 + 8 + hdrl + 8 + movi); name4(p + 8, "AVI "); p += 12;
    name4(p, "LIST"); d32(p + 4, hdrl); name4(p + 8, "hdrl"); p += 12;
    name4(p, "avih"); d32(p + 4, 56); p += 8;
    d32(p, 100000); d32(p + 16, frames); d32(p + 24, 1); d32(p + 28, image); d32(p + 32, 32);
    d32(p + 36, 24); p += 56;
    name4(p, "LIST"); d32(p + 4, strl); name4(p + 8, "strl"); p += 12;
    name4(p, "strh"); d32(p + 4, 56); p += 8;
    name4(p, "vids"); name4(p + 4, "DIB "); d32(p + 20, 1); d32(p + 24, 10); d32(p + 32, frames);
    d32(p + 36, image); p[52] = 32; p[54] = 24; p += 56;
    name4(p, "strf"); d32(p + 4, format); p += 8;
    d32(p, 40); d32(p + 4, 32); d32(p + 8, 24); p[12] = 1; p[14] = (BYTE)bits; d32(p + 20, image);
    d32(p + 32, colors); p += 40;
    for (i = 0; i < colors; i++, p += 4)
        if (i >= 10 && i < 210) { p[0] = (BYTE)(i + 40); p[1] = 1; p[2] = 7; }
    name4(p, "LIST"); d32(p + 4, movi); name4(p + 8, "movi"); p += 12;
    f = _lcreat(path, 0);
    _lwrite(f, (LPCSTR)head, (UINT)(p - head));
    for (n = 0; n < frames; n++) {
        name4(head, "00db"); d32(head + 4, image);
        _lwrite(f, (LPCSTR)head, 8);
        _lwrite(f, (LPCSTR)pixels, (UINT)image);
    }
    _lclose(f);
}

static void sound(LPCSTR path)
{
    int i;
    HFILE f = _lcreat(path, 0);
    for (i = 0; i < 52; i++) head[i] = (BYTE)(i < 44 ? 0 : 0x80);
    name4(head, "RIFF"); d32(head + 4, 44); name4(head + 8, "WAVE"); name4(head + 12, "fmt ");
    d32(head + 16, 16); head[20] = head[22] = 1; d32(head + 24, 11025); d32(head + 28, 11025);
    head[32] = 1; head[34] = 8; name4(head + 36, "data"); d32(head + 40, 8);
    _lwrite(f, (LPCSTR)head, 52);
    _lclose(f);
}

static struct { WORD version, count; PALETTEENTRY e[256]; } made;

/* 200 greens, or reds with `red`. */
static HPALETTE palette(int red)
{
    int i;
    made.version = 0x300;
    made.count = 200;
    for (i = 0; i < 200; i++) {
        made.e[i].peRed = (BYTE)(red ? i + 50 : 3);
        made.e[i].peGreen = (BYTE)(red ? 3 : i + 50);
        made.e[i].peBlue = 5;
        made.e[i].peFlags = 0;
    }
    return CreatePalette((LOGPALETTE FAR *)&made);
}

static HPALETTE green, red;
static PALETTEENTRY now[256];

static LPCSTR which(HPALETTE p)
{
    PALETTEENTRY e;
    static char other[60];
    WORD n = 0;
    if (!p) return "none";
    if (p == green) return "the program's";
    if (p == red) return "the red one";
    if (p == (HPALETTE)GetStockObject(DEFAULT_PALETTE)) return "the default";
    GetObject(p, sizeof n, &n);
    e.peRed = e.peGreen = e.peBlue = 0;
    GetPaletteEntries(p, 20, 1, &e);
    wsprintf(other, "one of %u, 20 is %d %d %d", n, e.peRed, e.peGreen, e.peBlue);
    return other;
}

static void state(HWND w)
{
    int i, g = 0, b = 0, r = 0, n = lstrlen(line);
    UINT id = (UINT)SendMessage(w, M_GETDEVICEID, 0, 0);
    STATUS s;
    DWORD err;
    HDC dc = GetDC(NULL);
    RECT box;
    GetSystemPaletteEntries(dc, 0, 256, now);
    ReleaseDC(NULL, dc);
    for (i = 0; i < 256; i++) {
        if (now[i].peRed == 3 && now[i].peBlue == 5) g++;
        if (now[i].peGreen == 3 && now[i].peBlue == 5) r++;
        if (now[i].peRed == 7 && now[i].peGreen == 1) b++;
    }
    s.callback = s.ret = s.track = 0;
    s.item = DGV_STATUS_HPAL;
    err = mciSendCommand(id, MCI_STATUS, S_ITEM, (DWORD)(LPVOID)&s);
    wsprintf(line + n, "; device %s (%lu)", which((HPALETTE)(UINT)s.ret), err);
    wsprintf(line + lstrlen(line), "; screen %d greens %d reds %d blues; to paint %d", g, r, b,
        GetUpdateRect(w, &box, FALSE));
    text[0] = 0;
    wsprintf(line + lstrlen(line), "; error %ld",
        SendMessage(w, M_GETERRORA, sizeof text, (LPARAM)(LPSTR)text));
    ValidateRect(w, NULL);
    put(line);
}

static void ask(HWND w, LPCSTR what, UINT m, WPARAM wp, LPARAM lp)
{
    LRESULT r = SendMessage(w, m, wp, lp);
    if (m == M_GETPALETTE)
        wsprintf(line, "  %s: %s", what, which((HPALETTE)(UINT)r));
    else
        wsprintf(line, "  %s: %ld", what, r);
    state(w);
}

static void drain(DWORD ms)
{
    MSG m;
    DWORD until = GetTickCount() + ms;
    while (GetTickCount() < until)
        while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
}

/* The screen's palette is another program's: the reds are realized in
   front. */
static void reds(void)
{
    HDC dc = GetDC(top);
    HPALETTE old = SelectPalette(dc, red, FALSE);
    RealizePalette(dc);
    SelectPalette(dc, old, TRUE);
    ReleaseDC(top, dc);
}

static void window(LPCSTR what, LPCSTR file)
{
    HWND w = CreateWindow("MCIWndClass", "",
        WS_CHILD | WS_VISIBLE | F_NOPLAYBAR | F_NOMENU | F_NOERRORDLG, 0, 0, 100, 60, top, NULL, inst,
        (LPVOID)file);
    WORD n = 0;
    wsprintf(line, "== %s, window %d", what, w != NULL);
    drain(200);
    state(w);
    ask(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    reds();
    ask(w, "REALIZE 0", M_REALIZE, 0, 0);
    reds();
    ask(w, "REALIZE 1", M_REALIZE, 1, 0);
    reds();
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    ask(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    reds();
    ask(w, "REALIZE 1", M_REALIZE, 1, 0);
    reds();
    ask(w, "REALIZE 0", M_REALIZE, 0, 0);
    reds();
    ask(w, "REALIZE 0, lParam 1", M_REALIZE, 0, 1);
    reds();
    ask(w, "WM_QUERYNEWPALETTE", WM_QUERYNEWPALETTE, 0, 0);
    reds();
    ask(w, "WM_PALETTECHANGED, another window", WM_PALETTECHANGED, (WPARAM)top, 0);
    reds();
    ask(w, "WM_PALETTECHANGED, itself", WM_PALETTECHANGED, (WPARAM)w, 0);
    reds();
    ask(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    drain(1500);
    lstrcpy(line, "  played");
    state(w);
    ask(w, "SETPALETTE 0", M_SETPALETTE, 0, 0);
    ask(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    ask(w, "SETPALETTE a brush", M_SETPALETTE, (WPARAM)GetStockObject(WHITE_BRUSH), 0);
    ask(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    ask(w, "SETPALETTE 1234h", M_SETPALETTE, 0x1234, 0);
    ask(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    ask(w, "MCI_CLOSE", MCI_CLOSE, 0, 0);
    ask(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    ask(w, "REALIZE 0", M_REALIZE, 0, 0);
    DestroyWindow(w);
    wsprintf(line, "  destroyed: the program's palette is %d", GetObject(green, sizeof n, &n) != 0);
    put(line);
}

static void play(HWND w, LPCSTR what)
{
    ask(w, what, MCI_PLAY, 0, 0);
    drain(300);
    lstrcpy(line, "  playing");
    state(w);
    drain(1200);
    lstrcpy(line, "  played");
    state(w);
    SendMessage(w, MCI_SEEK, 0, 0);
    drain(200);
}

/* Which palette a play realizes, and where, after each change. */
static void plays(LPCSTR what, LPCSTR file)
{
    HWND w = CreateWindow("MCIWndClass", "",
        WS_CHILD | WS_VISIBLE | F_NOPLAYBAR | F_NOMENU | F_NOERRORDLG, 0, 0, 100, 60, top, NULL, inst,
        (LPVOID)file);
    wsprintf(line, "== plays of %s, window %d", what, w != NULL);
    drain(200);
    state(w);
    reds();
    play(w, "MCI_PLAY");
    reds();
    ask(w, "REALIZE 1", M_REALIZE, 1, 0);
    play(w, "MCI_PLAY after REALIZE 1");
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    drain(300);
    lstrcpy(line, "  painted");
    state(w);
    ask(w, "SETPALETTE 0", M_SETPALETTE, 0, 0);
    drain(300);
    lstrcpy(line, "  painted");
    state(w);
    reds();
    play(w, "MCI_PLAY");
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    reds();
    play(w, "MCI_PLAY");
    ask(w, "SETPALETTE a brush", M_SETPALETTE, (WPARAM)GetStockObject(WHITE_BRUSH), 0);
    reds();
    play(w, "MCI_PLAY");
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    ask(w, "REALIZE 1", M_REALIZE, 1, 0);
    ask(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    drain(100);
    ask(w, "REALIZE 1 while it plays", M_REALIZE, 1, 0);
    reds();
    drain(200);
    lstrcpy(line, "  playing");
    state(w);
    drain(1000);
    lstrcpy(line, "  played");
    state(w);
    ask(w, "SETPALETTE 0", M_SETPALETTE, 0, 0);
    ask(w, "REALIZE 0", M_REALIZE, 0, 0);
    play(w, "MCI_PLAY after SETPALETTE 0");
    ask(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    ask(w, "MCI_SEEK to 200", MCI_SEEK, 0, 200);
    drain(200);
    lstrcpy(line, "  sought");
    state(w);
    ask(w, "SETPALETTE 0", M_SETPALETTE, 0, 0);
    SendMessage(w, MCI_SEEK, 0, 0);
    ask(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    drain(100);
    ask(w, "SETPALETTE the program's while it plays", M_SETPALETTE, (WPARAM)green, 0);
    drain(200);
    lstrcpy(line, "  playing");
    state(w);
    drain(1000);
    lstrcpy(line, "  played");
    state(w);
    DestroyWindow(w);
}

/* The third part: what the first two leave open. Each line also gives the
   device's id, the rectangle that is to paint, and whether painting it
   erased the background. */
#define C_WINDOW 0x0841
#define C_REALIZE 0x0840
#define C_SETVIDEO 0x0876
#define C_STEP 0x080E
#define F_WINDOW_HWND 0x00010000UL
#define F_VIDEO_ITEM 0x00100000UL
#define F_VIDEO_VALUE 0x01000000UL
#define F_REALIZE_NORM 0x00010000UL
#define F_REALIZE_BKGD 0x00020000UL
#define V_PALHANDLE 0x4007UL

typedef struct { DWORD callback, item, value; } VALUE;
#ifdef _WIN32
typedef struct { DWORD callback; HWND window; UINT show; LPCSTR text; } WINDOW;
#else
typedef struct { DWORD callback; HWND window; WORD r1; UINT show; WORD r2; LPCSTR text; } WINDOW;
#endif

static WNDPROC old_proc;
static int erased;

LRESULT CALLBACK EXPORTED counted(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_ERASEBKGND) erased++;
    return CallWindowProc(old_proc, w, m, wp, lp);
}

/* The line's end for the window `w` and the device `id`. */
static void after(HWND w, UINT id)
{
    RECT box;
    STATUS s;
    int i, g = 0, b = 0, r = 0, paint;
    HDC dc = GetDC(NULL);
    GetSystemPaletteEntries(dc, 0, 256, now);
    ReleaseDC(NULL, dc);
    for (i = 0; i < 256; i++) {
        if (now[i].peRed == 3 && now[i].peBlue == 5) g++;
        if (now[i].peGreen == 3 && now[i].peBlue == 5) r++;
        if (now[i].peRed == 7 && now[i].peGreen == 1) b++;
    }
    SetRectEmpty(&box);
    paint = GetUpdateRect(w, &box, FALSE);
    erased = 0;
    if (paint) UpdateWindow(w);
    s.callback = s.ret = s.track = 0;
    s.item = DGV_STATUS_HPAL;
    if (mciSendCommand(id, MCI_STATUS, S_ITEM, (DWORD)(LPVOID)&s)) s.ret = 0;
    wsprintf(line + lstrlen(line), "; id %u, %s", id, which((HPALETTE)(UINT)s.ret));
    wsprintf(line + lstrlen(line), "; screen %d greens %d reds %d blues", g, r, b);
    wsprintf(line + lstrlen(line), "; to paint %d: %d %d %d %d, erased %d", paint, box.left, box.top,
        box.right, box.bottom, erased);
    put(line);
    ValidateRect(w, NULL);
}

static void tell(HWND w, LPCSTR what, UINT m, WPARAM wp, LPARAM lp)
{
    LRESULT r = SendMessage(w, m, wp, lp);
    if (m == M_GETPALETTE)
        wsprintf(line, "  %s: %s", what, which((HPALETTE)(UINT)r));
    else
        wsprintf(line, "  %s: %ld", what, r);
    after(w, (UINT)SendMessage(w, M_GETDEVICEID, 0, 0));
}

static void then(HWND w, LPCSTR what)
{
    drain(400);
    wsprintf(line, "  %s", what);
    after(w, (UINT)SendMessage(w, M_GETDEVICEID, 0, 0));
}

static HWND mciwnd(LPCSTR what, LPCSTR file)
{
    HWND w = CreateWindow("MCIWndClass", "",
        WS_CHILD | WS_VISIBLE | F_NOPLAYBAR | F_NOMENU | F_NOERRORDLG, 0, 0, 100, 60, top, NULL, inst,
        (LPVOID)file);
    old_proc = (WNDPROC)SetWindowLong(w, GWL_WNDPROC, (LONG)counted);
    wsprintf(line, "== %s, window %d", what, w != NULL);
    drain(200);
    after(w, (UINT)SendMessage(w, M_GETDEVICEID, 0, 0));
    return w;
}

static void direct(UINT id, HWND w, LPCSTR what, UINT m, DWORD flags, LPVOID p)
{
    DWORD r = mciSendCommand(id, m, flags, (DWORD)p);
    wsprintf(line, "  %s: %lu", what, r);
    after(w, id);
}

static UINT film(LPCSTR alias)
{
    MCI_OPEN_PARMS o;
    o.wDeviceID = 0;
    o.dwCallback = 0;
    o.lpstrDeviceType = "avivideo";
    o.lpstrElementName = "C:\\PRB\\D8.AVI";
    o.lpstrAlias = alias;
    mciSendCommand(0, MCI_OPEN, MCI_OPEN_TYPE | MCI_OPEN_ELEMENT | MCI_OPEN_ALIAS, (DWORD)(LPVOID)&o);
    return o.wDeviceID;
}

/* A second device gets the first one's own palette, and the first goes. */
static void lent(VALUE FAR *v)
{
    static char *names[2] = { "== a palette lent, closed before the play", "== a palette lent, closed after the play" };
    DWORD none[4];
    WORD n;
    int late;
    for (late = 0; late < 2; late++) {
        UINT first = film("one"), second = film("two");
        STATUS s;
        s.callback = s.ret = s.track = 0;
        s.item = DGV_STATUS_HPAL;
        mciSendCommand(first, MCI_STATUS, S_ITEM, (DWORD)(LPVOID)&s);
        lstrcpy(line, names[late]);
        after(top, second);
        v->item = V_PALHANDLE;
        v->value = s.ret;
        none[0] = none[1] = none[2] = none[3] = 0;
        direct(second, top, "MCI_SETVIDEO the first's", C_SETVIDEO, F_VIDEO_ITEM | F_VIDEO_VALUE, v);
        if (!late) mciSendCommand(first, MCI_CLOSE, 0, 0);
        direct(second, top, "MCI_PLAY", MCI_PLAY, 0, none);
        drain(1500);
        if (late) mciSendCommand(first, MCI_CLOSE, 0, 0);
        n = 0;
        GetObject((HPALETTE)(UINT)s.ret, sizeof n, &n);
        wsprintf(line, "  the first is closed: its palette has %u", n);
        after(top, second);
        mciSendCommand(second, MCI_STATUS, S_ITEM, (DWORD)(LPVOID)&s);
        wsprintf(line, "  the second has the first's: %d", s.ret == v->value);
        put(line);
        v->value = 0;
        direct(second, top, "MCI_SETVIDEO 0", C_SETVIDEO, F_VIDEO_ITEM | F_VIDEO_VALUE, v);
        none[0] = none[1] = none[2] = none[3] = 0;
        mciSendCommand(second, MCI_SEEK, MCI_SEEK_TO_START, (DWORD)(LPVOID)none);
        direct(second, top, "MCI_PLAY", MCI_PLAY, 0, none);
        mciSendCommand(second, MCI_STATUS, S_ITEM, (DWORD)(LPVOID)&s);
        n = 0;
        GetObject((HPALETTE)(UINT)s.ret, sizeof n, &n);
        wsprintf(line, "  its palette has %u", n);
        put(line);
        drain(1000);
        mciSendCommand(second, MCI_CLOSE, 0, 0);
    }
}

static void more(void)
{
    static unsigned char song[26];
    WORD n = 0;
    HWND w;
    HFILE f;
    UINT id;
    WINDOW place;
    VALUE v;
    DWORD none[4];

    w = mciwnd("more of a movie of 8 bits", "C:\\PRB\\D8.AVI");
    reds();
    tell(w, "WM_PALETTECHANGED, itself", WM_PALETTECHANGED, (WPARAM)w, 0);
    tell(w, "WM_PALETTECHANGED, itself, again", WM_PALETTECHANGED, (WPARAM)w, 0);
    tell(w, "WM_PALETTECHANGED, another window", WM_PALETTECHANGED, (WPARAM)top, 0);
    tell(w, "WM_PALETTECHANGED, another window, again", WM_PALETTECHANGED, (WPARAM)top, 0);
    reds();
    tell(w, "REALIZE 1", M_REALIZE, 1, 0);
    reds();
    tell(w, "REALIZE 1, again", M_REALIZE, 1, 0);
    reds();
    tell(w, "WM_QUERYNEWPALETTE", WM_QUERYNEWPALETTE, 0, 0);
    reds();
    tell(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    then(w, "playing");
    tell(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    tell(w, "SETPALETTE 1234h", M_SETPALETTE, 0x1234, 0);
    tell(w, "MCI_STOP", MCI_STOP, 0, 0);
    none[0] = none[1] = none[2] = none[3] = 0;
    direct((UINT)SendMessage(w, M_GETDEVICEID, 0, 0), w, "MCI_STEP", C_STEP, 0, none);
    then(w, "stepped");
    tell(w, "SETPALETTE 0", M_SETPALETTE, 0, 0);
    tell(w, "MCI_SEEK to 2", MCI_SEEK, 0, 2);
    then(w, "sought");
    tell(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    tell(w, "MCI_SEEK to 2, where it is", MCI_SEEK, 0, 2);
    tell(w, "MCI_SEEK to 0", MCI_SEEK, 0, 0);
    tell(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    then(w, "playing");
    tell(w, "SETPALETTE 0", M_SETPALETTE, 0, 0);
    drain(1000);
    tell(w, "MCI_SEEK to 0", MCI_SEEK, 0, 0);
    tell(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    tell(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    tell(w, "MCI_PAUSE", MCI_PAUSE, 0, 0);
    then(w, "paused");
    tell(w, "MCI_RESUME", MCI_RESUME, 0, 0);
    then(w, "resumed");
    drain(1000);
    tell(w, "MCI_SEEK to 0", MCI_SEEK, 0, 0);
    tell(w, "MCI_PLAY", MCI_PLAY, 0, 0);
    then(w, "playing");
    DestroyWindow(w);
    wsprintf(line, "  destroyed with it: the program's palette is %d", GetObject(green, sizeof n, &n) != 0);
    put(line);

    name4(song, "MThd"); song[7] = 6; song[11] = 1; song[13] = 96;
    name4(song + 14, "MTrk"); song[21] = 4; song[23] = 0xFF; song[24] = 0x2F;
    f = _lcreat("C:\\PRB\\S.MID", 0);
    _lwrite(f, (LPCSTR)song, 26);
    _lclose(f);
    w = mciwnd("a song", "C:\\PRB\\S.MID");
    tell(w, "GETPALETTE", M_GETPALETTE, 0, 0);
    tell(w, "SETPALETTE the program's", M_SETPALETTE, (WPARAM)green, 0);
    tell(w, "SETPALETTE 1234h", M_SETPALETTE, 0x1234, 0);
    DestroyWindow(w);

    {
        UINT other = film("other");    /* so that the device's id isn't 1 */
        w = CreateWindow("STATIC", "", WS_CHILD | WS_VISIBLE, 0, 0, 100, 60, top, NULL, inst, NULL);
        old_proc = (WNDPROC)SetWindowLong(w, GWL_WNDPROC, (LONG)counted);
        id = film("ours");
        place.callback = 0;
        place.window = w;
        lstrcpy(line, "== MCI, the program's window");
        drain(200);
        after(w, id);
        direct(id, w, "MCI_WINDOW", C_WINDOW, F_WINDOW_HWND, &place);
        drain(200);
        reds();
        direct(id, w, "MCI_REALIZE", C_REALIZE, F_REALIZE_NORM, none);
        reds();
        direct(id, w, "MCI_REALIZE, background", C_REALIZE, F_REALIZE_BKGD, none);
        v.callback = 0;
        v.item = V_PALHANDLE;
        v.value = (DWORD)(UINT)green;
        direct(id, w, "MCI_SETVIDEO the program's", C_SETVIDEO, F_VIDEO_ITEM | F_VIDEO_VALUE, &v);
        v.value = 0x1234;
        direct(id, w, "MCI_SETVIDEO 1234h", C_SETVIDEO, F_VIDEO_ITEM | F_VIDEO_VALUE, &v);
        direct(id, w, "MCI_PLAY", MCI_PLAY, 0, none);
        drain(400);
        lstrcpy(line, "  playing");
        after(w, id);
        drain(1000);
        direct(id, w, "MCI_CLOSE", MCI_CLOSE, 0, none);
        mciSendCommand(other, MCI_CLOSE, 0, 0);
        DestroyWindow(w);
    }
    lent(&v);
}

static void run(void)
{
    HINSTANCE vfw;
    REGISTER reg;
    HDC dc;
    log_file = _lcreat(LOGFILE, 0);
    movie("C:\\PRB\\D24.AVI", 24, 5);
    movie("C:\\PRB\\D8.AVI", 8, 5);
    sound("C:\\PRB\\S.WAV");
    vfw = LoadLibrary(VFW);
    reg = (REGISTER)GetProcAddress(vfw, VFW_REGISTER);
    top = CreateWindow("STATIC", "MCIPAL", WS_POPUP | WS_VISIBLE, 0, 0, 300, 200, NULL, NULL, inst, NULL);
    dc = GetDC(NULL);
    wsprintf(line, "registered %d, %d bits a pixel, palette %d", reg ? reg() : -1,
        GetDeviceCaps(dc, BITSPIXEL) * GetDeviceCaps(dc, PLANES),
        (GetDeviceCaps(dc, RASTERCAPS) & RC_PALETTE) != 0);
    ReleaseDC(NULL, dc);
    put(line);
    SetFocus(top);
    drain(300);
    green = palette(0);
    red = palette(1);
    window("no device", NULL);
    window("a movie of 24 bits", "C:\\PRB\\D24.AVI");
    window("a movie of 8 bits", "C:\\PRB\\D8.AVI");
    window("a sound", "C:\\PRB\\S.WAV");
    plays("a movie of 24 bits", "C:\\PRB\\D24.AVI");
    plays("a movie of 8 bits", "C:\\PRB\\D8.AVI");
    more();
    put("done");
    _lclose(log_file);
}

#ifdef _WIN32
#pragma function(memset)
void *__cdecl memset(void *p, int v, size_t n)
{
    char *q = (char *)p;
    while (n--) *q++ = (char)v;
    return p;
}
void start(void)
{
    inst = GetModuleHandle(NULL);
    run();
    ExitProcess(0);
}
#else
int PASCAL WinMain(HINSTANCE i, HINSTANCE prev, LPSTR cmd, int show)
{
    inst = i;
    run();
    return 0;
}
#endif
