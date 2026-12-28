/* bgpal3: what bgpal2.c leaves open about palettes behind another one.
   See README.md. Writes C:\PRB\BGPAL3.TXT. */
#define BGPAL3
#include "bgpal2.c"

static void say(const char *what, UINT v)
{
    char buf[120];
    wsprintfA(buf, "  %s %04x\r\n", what, v);
    put(buf);
}

/* A palette of n colours, whose entry 20 to 24 are its colour 20 and 30 to
   32 its colour 2, with the flags `f` for all but those, which have `g`.
   With 256 entries the static colours are at the ends. */
static HPALETTE repeats(int n, int tag, BYTE f, BYTE g)
{
    HDC dc = GetDC(NULL);
    int i;
    GetSystemPaletteEntries(dc, 0, 256, sys);
    ReleaseDC(NULL, dc);
    lp.ver = 0x300;
    lp.n = (WORD)n;
    for (i = 0; i < n; i++) {
        color(&lp.e[i], i, tag, f);
        if (i >= 20 && i < 25)
            color(&lp.e[i], 20, tag, g);
        if (i >= 30 && i < 33)
            color(&lp.e[i], 2, tag, g);
        if (n == 256 && (i < 10 || i > 245)) {
            lp.e[i] = sys[i];
            lp.e[i].peFlags = 0;
        }
    }
    return CreatePalette((LOGPALETTE *)&lp);
}

/* More ways to draw the first n colours of the palette `p`, selected in
   `dc`, the DC of the window `w`, without realizing it. */
static void more(HWND w, HDC dc, HPALETTE p, int n)
{
    static BYTE deep[256 * 3];
    char buf[120];
    PALETTEENTRY e[256];
    BITMAPINFOHEADER h;
    HDC mem;
    HBITMAP bmp;
    HGDIOBJ old;
    HPALETTE was;
    RECT r;
    int i;

    GetPaletteEntries(p, 0, n, e);
    for (i = 0; i < n; i++) {
        HBRUSH b = CreateSolidBrush(PALETTERGB(e[i].peRed, e[i].peGreen, e[i].peBlue));
        old = SelectObject(dc, b);
        PatBlt(dc, i, 0, 1, 1, PATCOPY);
        SelectObject(dc, old);
        DeleteObject(b);
    }
    read_row(w, n);
    runs("    palrgb", row, n);
    for (i = 0; i < n; i++) {
        HPEN b = CreatePen(PS_SOLID, 1, PALETTEINDEX(i));
        old = SelectObject(dc, b);
        MoveToEx(dc, i, 0, NULL);
        LineTo(dc, i, 1);
        SelectObject(dc, old);
        DeleteObject(b);
    }
    read_row(w, n);
    runs("    pen   ", row, n);
    for (i = 0; i < n; i++) {
        SetRect(&r, i, 0, i + 1, 1);
        SetBkColor(dc, PALETTEINDEX(i));
        ExtTextOutA(dc, 0, 0, ETO_OPAQUE, &r, "", 0, NULL);
    }
    read_row(w, n);
    runs("    textbk", row, n);
    old = SelectObject(dc, GetStockObject(OEM_FIXED_FONT));
    SetBkMode(dc, TRANSPARENT);
    for (i = 0; i < n; i++) {
        SetRect(&r, i, 0, i + 1, 1);
        SetTextColor(dc, PALETTEINDEX(i));
        ExtTextOutA(dc, i - 2, -4, ETO_CLIPPED, &r, "\xdb", 1, NULL);
    }
    SetBkMode(dc, OPAQUE);
    SetTextColor(dc, 0);
    SetBkColor(dc, 0xffffff);
    SelectObject(dc, old);
    read_row(w, n);
    runs("    text  ", row, n);
    memset(&h, 0, sizeof(h));
    h.biSize = 40;
    h.biWidth = 256;
    h.biHeight = 1;
    h.biPlanes = 1;
    h.biBitCount = 24;
    for (i = 0; i < n; i++) {
        deep[3 * i] = e[i].peBlue;
        deep[3 * i + 1] = e[i].peGreen;
        deep[3 * i + 2] = e[i].peRed;
    }
    SetDIBitsToDevice(dc, 0, 0, n, 1, 0, 0, 0, 1, deep, (BITMAPINFO *)&h,
                      DIB_RGB_COLORS);
    read_row(w, n);
    runs("    dib24 ", row, n);
    /* An 8-bit DIB of colours one off the palette's. */
    fill_info(n);
    rgb_info.h = pal_info.h;
    for (i = 0; i < n; i++) {
        rgb_info.color[i].rgbRed = e[i].peRed;
        rgb_info.color[i].rgbGreen = e[i].peGreen;
        rgb_info.color[i].rgbBlue = (BYTE)(e[i].peBlue + 1);
    }
    SetDIBitsToDevice(dc, 0, 0, n, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&rgb_info, DIB_RGB_COLORS);
    read_row(w, n);
    runs("    diboff", row, n);
    /* A DDB drawn through the palette. */
    mem = CreateCompatibleDC(dc);
    bmp = CreateCompatibleBitmap(dc, 256, 1);
    old = SelectObject(mem, bmp);
    was = SelectPalette(mem, p, TRUE);
    fill_info(n);
    SetDIBitsToDevice(mem, 0, 0, 256, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&pal_info, DIB_PAL_COLORS);
    BitBlt(dc, 0, 0, n, 1, mem, 0, 0, SRCCOPY);
    read_row(w, n);
    runs("    blt   ", row, n);
    wsprintfA(buf, "    nearest in a memory DC %06lx\r\n",
              GetNearestColor(mem, PALETTEINDEX(n - 1)));
    put(buf);
    SelectPalette(mem, was, TRUE);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    wsprintfA(buf, "    nearest palrgb %06lx/%06lx past the end %06lx\r\n",
              GetNearestColor(dc, PALETTERGB(e[n - 1].peRed, e[n - 1].peGreen,
                                             e[n - 1].peBlue)),
              GetNearestColor(dc, PALETTERGB(e[n - 1].peRed, e[n - 1].peGreen,
                                             e[n - 1].peBlue + 1)),
              GetNearestColor(dc, PALETTEINDEX(n)));
    put(buf);
}

/* Draw with `p` selected in the DC of `w`, behind, without realizing. */
static void look(const char *what, HWND w, HPALETTE p, int n)
{
    HDC dc = GetDC(w);
    HPALETTE old = SelectPalette(dc, p, TRUE);
    put("  ");
    put(what);
    put("\r\n");
    window(w, dc, p, n);
    more(w, dc, p, n);
    ddb(p, n);
    SelectPalette(dc, old, TRUE);
    ReleaseDC(w, dc);
}

/* Select `p` in the DC of the window in front, and don't realize it. */
static void select_only(HPALETTE p)
{
    HDC dc = GetDC(dialog);
    HPALETTE old = SelectPalette(dc, p, FALSE);
    say("selected in front, was", (UINT)old);
    SelectPalette(dc, old, TRUE);
    ReleaseDC(dialog, dc);
}

/* Run this program again: with 'k' it leaves its palette, with 'd' it
   deletes it. */
static void child(char what)
{
    char cmd[300];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD code = 0;
    int n = GetModuleFileNameA(NULL, cmd, 260);
    cmd[n] = ' ';
    cmd[n + 1] = what;
    cmd[n + 2] = 0;
    memset(&si, 0, sizeof(si));
    si.cb = sizeof(si);
    if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        put("  no child\r\n");
        return;
    }
    while (WaitForSingleObject(pi.hProcess, 20) == WAIT_TIMEOUT)
        pump();
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    say("the child's palette", code);
}

static void in_child(HINSTANCE inst, char what)
{
    HWND w = CreateWindowA("bgpal", "child", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                           30, 30, 300, 100, NULL, NULL, inst, NULL);
    HPALETTE p;
    HDC dc;
    int i;
    for (i = 0; i < 50 && GetForegroundWindow() != w; i++) {
        SetForegroundWindow(w);
        pump();
    }
    p = make(236, 0x99, 5, 0);
    dc = GetDC(w);
    SelectPalette(dc, p, FALSE);
    RealizePalette(dc);
    if (what == 'd') {
        SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), TRUE);
        DeleteObject(p);
    }
    ReleaseDC(w, dc);
    DestroyWindow(w);
    ExitProcess((UINT)p);
}

#ifndef BGPAL4
static void cases3(BYTE f)
{
    static const char wheres[] = "wfsmo";
    static const char *names[] = {"in the owner's DC", "bForceBackground",
                                  "in GetDC(NULL)", "in a memory DC",
                                  "in another window"};
    HPALETTE a, b, c;
    HGDIOBJ g, h;
    HDC dc;
    int i;

    for (i = 0; i < 5; i++) {
        put(names[i]);
        put(": ");
        a = begin("the old one's handle", 236, f);
        DeleteObject(a);
        b = make(236, 0x77, f, 0);
        step("new, behind", wheres[i] == 'o' ? 'w' : wheres[i],
             wheres[i] == 'o' ? other : owner, b, 236, 0);
        DeleteObject(b);
    }

    a = begin("a brush and a region after the deletion", 236, f);
    DeleteObject(a);
    g = CreateSolidBrush(0x123456);
    h = CreateRectRgn(0, 0, 5, 5);
    say("brush", (UINT)g);
    say("region", (UINT)h);
    b = make(236, 0x77, f, 0);
    c = make(236, 0x33, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    DeleteObject(g);
    DeleteObject(h);
    a = make(236, 0x44, f, 0);
    step("one after they went", 'w', owner, a, 236, 0);
    DeleteObject(b);
    DeleteObject(c);
    DeleteObject(a);

    for (i = 0; i < 2; i++) {
        a = begin(i ? "deleted, another 8-bit mode, then made"
                    : "deleted, 16 bits and back, then made", 236, f);
        DeleteObject(a);
        if (i) {
            mode(8, 800, 600);
        } else {
            mode(16, 640, 480);
            mode(8, 640, 480);
        }
        front(dialog);
        b = make(236, 0x77, f, 0);
        c = make(236, 0x33, f, 0);
        step("new, behind", 'w', owner, b, 236, 0);
        step("third, behind", 'w', owner, c, 236, 0);
        DeleteObject(b);
        DeleteObject(c);
        if (i)
            mode(8, 640, 480);
    }

    a = begin("deleted while selected, then released", 236, f);
    dc = GetDC(other);
    SelectPalette(dc, a, TRUE);
    say("DeleteObject", DeleteObject(a));
    ReleaseDC(other, dc);
    b = make(236, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 236, 0);
    say("DeleteObject again", DeleteObject(a));
    c = make(236, 0x33, f, 0);
    step("third, behind", 'w', owner, c, 236, 0);
    DeleteObject(b);
    DeleteObject(c);

    for (i = 0; i < 2; i++) {
        a = begin(i ? "a child that deletes its palette"
                    : "a child that leaves its palette", 236, f);
        child(i ? 'd' : 'k');
        front(dialog);
        b = make(236, 0x77, f, 0);
        c = make(236, 0x33, f, 0);
        step("new, behind", 'w', owner, b, 236, 0);
        step("third, behind", 'w', owner, c, 236, 0);
        step("old again", 'w', owner, a, 236, 0);
        DeleteObject(a);
        DeleteObject(b);
        DeleteObject(c);
    }

    a = begin("the one in front goes behind", 236, f);
    step("old, behind", 'w', owner, a, 236, 0);
    b = make(236, 0x77, f, 0);
    select_only(b);
    step("old, behind", 'w', owner, a, 236, 0);
    step("old again", 'w', owner, a, 236, 0);
    step("new, front", 'w', dialog, b, 236, 0);
    step("old, behind", 'w', owner, a, 236, 0);
    DeleteObject(a);
    DeleteObject(b);

    a = begin("another selected in front, not realized", 100, f);
    b = make(50, 0x77, f, 0);
    c = make(50, 0x33, f, 0);
    step("new, behind", 'w', owner, b, 50, 0);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("new again", 'w', owner, b, 50, 0);
    select_only(c);
    step("new again", 'w', owner, b, 50, 0);
    step("new again", 'w', owner, b, 50, 0);
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(c);

    a = begin("UnrealizeObject behind 100 colours", 100, f);
    b = make(50, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 50, 0);
    for (i = 0; i < 4; i++) {
        UnrealizeObject(b);
        step("unrealized", 'w', owner, b, 50, 1);
    }
    DeleteObject(b);
    b = make(50, 0x33, f, 0);
    step("third, behind", 'w', owner, b, 50, 0);
    DeleteObject(a);
    DeleteObject(b);

    a = begin("some new colours behind 100", 100, f);
    b = make(50, 0x77, f, 0);
    step("new, behind", 'w', owner, b, 50, 0);
    for (i = 0; i < 5; i++)
        color(&lp.e[i], i, 0x44, f);
    SetPaletteEntries(b, 10, 5, lp.e);
    step("5 other colours", 'w', owner, b, 50, 1);
    ResizePalette(b, 40);
    step("resized to 40", 'w', owner, b, 40, 1);
    DeleteObject(a);
    DeleteObject(b);

    a = begin("drawn without realizing", 100, f);
    b = make(150, 0x77, f, 0);
    look("never realized", owner, b, 150);
    step("new, behind", 'w', owner, b, 150, 0);
    look("behind", owner, b, 150);
    c = make(120, 0x33, f, 0);
    step("third, front", 'w', dialog, c, 120, 0);
    look("behind another now", owner, b, 150);
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(c);
}

/* Repeated colours with every flag, first realized in front or behind. */
static void repeated(void)
{
    static const BYTE flags[][2] = {{0, 0}, {1, 1}, {4, 4}, {5, 5},
                                    {4, 0}, {0, 4}, {1, 0}, {0, 1}};
    char buf[80];
    HPALETTE a, b;
    int i, n;
    for (n = 50; n <= 256; n += 206)
        for (i = 0; i < 8; i++) {
            wsprintfA(buf, "%d entries, flags %d, repeats %d: ", n, flags[i][0],
                      flags[i][1]);
            put(buf);
            a = begin("first in front", 100, 0);
            b = repeats(n, 0x77, flags[i][0], flags[i][1]);
            step("new, front", 'w', dialog, b, n, 1);
            DeleteObject(b);
            DeleteObject(a);
            put(buf);
            a = begin("first behind", 100, 0);
            b = repeats(n, 0x77, flags[i][0], flags[i][1]);
            step("new, behind", 'w', owner, b, n, 1);
            step("new, front", 'w', dialog, b, n, 1);
            DeleteObject(b);
            DeleteObject(a);
        }
}

void __stdcall start(void)
{
    WNDCLASSA wc;
    char buf[80];
    const char *arg = GetCommandLineA();
    int n = lstrlenA(arg);

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "bgpal";
    RegisterClassA(&wc);
    if (n > 2 && arg[n - 2] == ' ' && (arg[n - 1] == 'k' || arg[n - 1] == 'd'))
        in_child(wc.hInstance, arg[n - 1]);
    out = CreateFileA("C:\\PRB\\BGPAL3.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(buf, "Windows %08lx\r\n", GetVersion());
    put(buf);
    mode(8, 640, 480);
    other = CreateWindowA("bgpal", "other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 310, 400, 100, NULL, NULL, wc.hInstance, NULL);
    owner = CreateWindowA("bgpal", "owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 20, 400, 130, NULL, NULL, wc.hInstance, NULL);
    dialog = CreateWindowA("bgpal", "dialog", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                           20, 160, 400, 130, owner, NULL, wc.hInstance, NULL);
    pump();
    cases3(5);
    cases3(0);
    repeated();
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
#endif
