/* Galapagos' paused window on #4509: StretchBlt of a 320 by 200 bitmap
   of the screen's format to 634 by 436 in COLORONCOLOR, into a window
   and into a bitmap of the screen's format, through SRCCOPY and
   MERGECOPY with a white brush. The source's columns, then its rows,
   are coded in their colours; the log gives the source column each
   target column shows (row 0) and the source row each target row
   shows (column 0). Then a window whose class has only a 32 by 32 icon
   (RegisterClass, no small icon): the pixels of its caption's corner,
   and DrawIconEx of the icon at 16 by 16 into a bitmap. Built with
   Open Watcom's wcl386 (GALA.EXE). Writes C:\EMFPRB\GALA.TXT. */
#include <string.h>
#include <windows.h>

static HANDLE file;
static char text[4096];

static void put(void)
{
    DWORD done;
    WriteFile(file, text, lstrlenA(text), &done, NULL);
    FlushFileBuffers(file);
}

/* A 9-bit code as a colour: 3 bits in each of red, green and blue, each
   level in the middle of its step, so that 15- and 16-bit desktops keep
   it exactly. */
static int code_of(COLORREF c)
{
    return GetRValue(c) >> 5 | (GetGValue(c) >> 5) << 3 | (GetBValue(c) >> 5) << 6;
}

static COLORREF colour_of(int v)
{
    return RGB((v & 7) * 32 + 16, (v >> 3 & 7) * 32 + 16, (v >> 6 & 7) * 32 + 16);
}

/* The source coded by column (`rows` 0) or by row. */
static void code_source(HDC s, int rows)
{
    int i;
    for (i = 0; i < (rows ? 200 : 320); i++) {
        HBRUSH b = CreateSolidBrush(colour_of(i));
        HBRUSH old = SelectObject(s, b);
        if (rows)
            PatBlt(s, 0, i, 320, 1, PATCOPY);
        else
            PatBlt(s, i, 0, 1, 200, PATCOPY);
        SelectObject(s, old);
        DeleteObject(b);
    }
}

static void stretch(HINSTANCE instance)
{
    static const char *targets[2] = {"bitmap", "window"};
    HDC screen = GetDC(NULL);
    HDC s = CreateCompatibleDC(screen);
    HBITMAP sb = CreateCompatibleBitmap(screen, 320, 200);
    HWND w = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480,
                             NULL, NULL, instance, NULL);
    int t, rop, rows;
    SelectObject(s, sb);
    UpdateWindow(w);
    wsprintfA(text, "gala desktop %d bits, %dx%d\r\n", GetDeviceCaps(screen, BITSPIXEL),
              GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    put();
    for (t = 0; t < 2; t++)
        for (rop = 0; rop < 2; rop++)
            for (rows = 0; rows < 2; rows++) {
                HBITMAP tb = NULL;
                HDC d;
                int i, n, r;
                if (t == 0) {
                    d = CreateCompatibleDC(screen);
                    tb = CreateCompatibleBitmap(screen, 634, 436);
                    SelectObject(d, tb);
                } else {
                    d = GetDC(w);
                }
                code_source(s, rows);
                PatBlt(d, 0, 0, 634, 436, BLACKNESS);
                SetStretchBltMode(d, COLORONCOLOR);
                SelectObject(d, GetStockObject(WHITE_BRUSH));
                r = StretchBlt(d, 0, 0, 634, 436, s, 0, 0, 320, 200,
                               rop ? MERGECOPY : SRCCOPY);
                n = wsprintfA(text, "gala %s %s %s: %d", targets[t],
                              rop ? "MERGECOPY" : "SRCCOPY", rows ? "rows" : "columns", r);
                for (i = 0; i < (rows ? 436 : 634); i++)
                    n += wsprintfA(text + n, " %d",
                                   code_of(GetPixel(d, rows ? 0 : i, rows ? i : 0)));
                lstrcpyA(text + n, "\r\n");
                put();
                if (t == 0) {
                    DeleteDC(d);
                    DeleteObject(tb);
                } else {
                    ReleaseDC(w, d);
                }
            }
    DestroyWindow(w);
    DeleteDC(s);
    DeleteObject(sb);
    ReleaseDC(NULL, screen);
}

/* A grey pixel as its red's top four bits in hex (0 black, F white),
   anything else as a dot. */
static char letter(COLORREF c)
{
    int r = GetRValue(c), g = GetGValue(c), b = GetBValue(c);
    if (c == CLR_INVALID)
        return '?';
    if (r != g || g != b)
        return '.';
    return "0123456789ABCDEF"[r >> 4];
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProcA(w, m, wp, lp);
}

static void caption_icon(HINSTANCE instance)
{
    HDC screen = GetDC(NULL);
    HBITMAP colour = CreateCompatibleBitmap(screen, 32, 32);
    HBITMAP mask = CreateBitmap(32, 32, 1, 1, NULL);
    HDC m = CreateCompatibleDC(screen);
    ICONINFO ii;
    HICON icon;
    WNDCLASSA wc;
    HWND w;
    HDC d;
    MSG msg;
    DWORD until;
    int x, y, n;
    /* Opaque everywhere (an AND mask of 0). Left half: columns white
       where x is odd; right half: rows white where y is odd. */
    SelectObject(m, mask);
    PatBlt(m, 0, 0, 32, 32, BLACKNESS);
    SelectObject(m, colour);
    for (y = 0; y < 32; y++)
        for (x = 0; x < 32; x++)
            SetPixel(m, x, y, (x < 16 ? x : y) & 1 ? RGB(255, 255, 255) : RGB(0, 0, 0));
    DeleteDC(m);
    ii.fIcon = TRUE;
    ii.xHotspot = ii.yHotspot = 16;
    ii.hbmMask = mask;
    ii.hbmColor = colour;
    icon = CreateIconIndirect(&ii);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hIcon = icon;
    wc.hCursor = LoadCursorA(NULL, IDC_ARROW);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = "GalaIcon";
    RegisterClassA(&wc);
    w = CreateWindowExA(WS_EX_TOPMOST, "GalaIcon", "Icon", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0,
                        0, 240, 120, NULL, NULL, instance, NULL);
    UpdateWindow(w);
    until = GetTickCount() + 1500;
    while (GetTickCount() < until)
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    wsprintfA(text, "gala caption: icon %d, frame %d, caption %d, small icon %dx%d\r\n",
              icon != NULL, GetSystemMetrics(SM_CXFRAME), GetSystemMetrics(SM_CYCAPTION),
              GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
    put();
    d = GetWindowDC(w);
    for (y = 0; y < 26; y++) {
        n = wsprintfA(text, "gala caption row %2d: ", y);
        for (x = 0; x < 26; x++)
            text[n++] = letter(GetPixel(d, x, y));
        lstrcpyA(text + n, "\r\n");
        put();
    }
    ReleaseDC(w, d);
    {
        HDC b = CreateCompatibleDC(screen);
        HBITMAP bb = CreateCompatibleBitmap(screen, 16, 16);
        int r;
        SelectObject(b, bb);
        PatBlt(b, 0, 0, 16, 16, BLACKNESS);
        r = DrawIconEx(b, 0, 0, icon, 16, 16, 0, NULL, DI_NORMAL);
        wsprintfA(text, "gala DrawIconEx 16: %d\r\n", r);
        put();
        for (y = 0; y < 16; y++) {
            n = wsprintfA(text, "gala DrawIconEx row %2d: ", y);
            for (x = 0; x < 16; x++)
                text[n++] = letter(GetPixel(b, x, y));
            lstrcpyA(text + n, "\r\n");
            put();
        }
        DeleteDC(b);
        DeleteObject(bb);
    }
    DestroyWindow(w);
    ReleaseDC(NULL, screen);
}

int WINAPI WinMain(HINSTANCE instance, HINSTANCE prev, LPSTR cmd, int show)
{
    file = CreateFileA("C:\\EMFPRB\\GALA.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    wsprintfA(text, "GetVersion %08lX\r\n", GetVersion());
    put();
    {
        /* The 86Box image's desktop is 8 bits; Galapagos ran at 16. */
        DEVMODEA mode;
        memset(&mode, 0, sizeof mode);
        mode.dmSize = sizeof mode;
        mode.dmBitsPerPel = 16;
        mode.dmFields = DM_BITSPERPEL;
        wsprintfA(text, "gala ChangeDisplaySettings 16: %ld\r\n",
                  ChangeDisplaySettingsA(&mode, 0));
        put();
    }
    stretch(instance);
    caption_icon(instance);
    ChangeDisplaySettingsA(NULL, 0);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    return 0;
}
