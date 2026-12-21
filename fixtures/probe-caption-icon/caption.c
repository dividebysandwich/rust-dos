/* Caption image selected for a class, WM_SETICON and direct drawing. */
#include <windows.h>

static HANDLE file;
static char text[1024];
static WNDCLASSA wc;

static void put(void)
{
    DWORD written;
    WriteFile(file, text, lstrlenA(text), &written, NULL);
}

/* Compare the drawn image to the four possible sampling phases of
   a 2:1 reduction. Only mismatch counts are recorded. */
static void compare(HDC d, HICON icon, int x0, int y0)
{
    HDC m = CreateCompatibleDC(d);
    HBITMAP bmp = CreateCompatibleBitmap(d, 32, 32);
    HGDIOBJ old = SelectObject(m, bmp);
    int i, x, y, j, count[4];
    static COLORREF color[32][32], mask[32][32], bgcol[16];
    PatBlt(m, 0, 0, 32, 32, BLACKNESS);
    if (!DrawIconEx(m, 0, 0, icon, 32, 32, 0, NULL, DI_NORMAL))
        ExitProcess(2);
    for (y = 0; y < 32; y++)
        for (x = 0; x < 32; x++)
            color[y][x] = GetPixel(m, x, y);
    PatBlt(m, 0, 0, 32, 32, WHITENESS);
    DrawIconEx(m, 0, 0, icon, 32, 32, 0, NULL, DI_NORMAL);
    for (y = 0; y < 32; y++)
        for (x = 0; x < 32; x++)
            mask[y][x] = GetPixel(m, x, y) ^ color[y][x];
    for (x = 0; x < 16; ++x) {
        HBRUSH b;
        RECT col = {x, 0, x + 1, 16};
        bgcol[x] = x0 ? GetPixel(d, x0 + x, y0 - 1) : 0xffffff;
        b = CreateSolidBrush(bgcol[x]);
        FillRect(m, &col, b);
        DeleteObject(b);
    }
    DrawIconEx(m, 0, 0, icon, 16, 16, 0, NULL, DI_NORMAL);
    /* The opaque colour, AND mask and output must use independent
       coordinates. Read output pixels once, so the count does not
       depend on the speed of GetPixel on a screen DC. */
    {
        static COLORREF got[16][16];
        int direct = 0;
        for (y = 0; y < 16; ++y) {
            for (x = 0; x < 16; ++x) {
                got[y][x] = GetPixel(d, x0 + x, y0 + y);
                direct += got[y][x] != GetPixel(m, x, y);
            }
        }
        wsprintfA(text, "direct_diff=%d\r\n", direct);
        put();
        for (j = 0; j < 6; j++) {
            for (i = 0; i < 4; i++) {
                count[i] = 0;
                for (y = 0; y < 16; y++) {
                    for (x = 0; x < 16; x++) {
                        int a = 2*x, b = 2*y;
                        COLORREF bit;
                        if (j < 4)
                            bit = mask[b + j/2][a + j%2];
                        else if (j == 4)
                            bit = mask[b][a] & mask[b][a+1] &
                                  mask[b+1][a] & mask[b+1][a+1];
                        else
                            bit = mask[b][a] | mask[b][a+1] |
                                  mask[b+1][a] | mask[b+1][a+1];
                        count[i] += got[y][x] !=
                            (color[b + i/2][a + i%2] ^ (bgcol[x] & bit));
                    }
                }
            }
            wsprintfA(text, "mask=%d color=%d,%d,%d,%d\r\n",
                      j, count[0], count[1], count[2], count[3]);
            put();
        }
    }
    SelectObject(m, old);
    DeleteDC(m);
    DeleteObject(bmp);
}

static void caption(HICON icon, int mode)
{
    HWND w;
    HDC d;
    MSG msg;
    DWORD start;
    wc.hIcon = mode ? NULL : icon;
    RegisterClassA(&wc);
    w = CreateWindowExA(WS_EX_TOPMOST, wc.lpszClassName, "Caption",
                        WS_OVERLAPPEDWINDOW, 50, 50, 240, 120,
                        NULL, NULL, wc.hInstance, NULL);
    if (mode && mode != 3)
        SendMessageA(w, WM_SETICON, ICON_BIG, (LPARAM)icon);
    if (mode >= 2)
        SendMessageA(w, WM_SETICON, ICON_SMALL, (LPARAM)icon);
    ShowWindow(w, SW_SHOW);
    UpdateWindow(w);
    start = GetTickCount();
    while (GetTickCount() - start < 300)
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    d = GetWindowDC(w);
    wsprintfA(text, "mode=%d bpp=%d big=%d small=%d\r\n", mode,
              GetDeviceCaps(d, BITSPIXEL),
              (HICON)SendMessageA(w, WM_GETICON, ICON_BIG, 0) == icon,
              (HICON)SendMessageA(w, WM_GETICON, ICON_SMALL, 0) == icon);
    put();
    compare(d, icon, 6, 5);
    ReleaseDC(w, d);
    DestroyWindow(w);
    UnregisterClassA(wc.lpszClassName, wc.hInstance);
}

/* Move the device origin and draw only part of the icon. Compare
   inside the clip with the same samples from the uncut drawing,
   and outside with the untouched white background. */
static void translated(HDC screen, HDC original, HICON icon)
{
    HDC d = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 28, 27);
    HGDIOBJ old = SelectObject(d, bmp);
    int x, y, inside = 0, outside = 0;
    PatBlt(d, 0, 0, 28, 27, WHITENESS);
    SaveDC(d);
    SetViewportOrgEx(d, 3, 5, NULL);
    IntersectClipRect(d, 5, 3, 17, 15);
    DrawIconEx(d, 2, 1, icon, 16, 16, 0, NULL, DI_NORMAL);
    RestoreDC(d, -1);
    for (y = 0; y < 27; y++) {
        for (x = 0; x < 28; x++) {
            COLORREF c = GetPixel(d, x, y);
            if (x >= 8 && x < 20 && y >= 8 && y < 20)
                inside += c != GetPixel(original, x - 5, y - 6);
            else
                outside += c != 0xffffff;
        }
    }
    wsprintfA(text, "translated clip inside=%d outside=%d\r\n",
              inside, outside);
    put();
    SelectObject(d, old);
    DeleteObject(bmp);
    DeleteDC(d);
}

static void run(HICON icon)
{
    HINSTANCE inst = GetModuleHandleA(NULL);
    HDC screen = GetDC(NULL);
    HBITMAP bmp = CreateCompatibleBitmap(screen, 17, 16);
    HDC m = CreateCompatibleDC(screen);
    HGDIOBJ old = SelectObject(m, bmp);
    int i;
    wc.hInstance = inst;
    wc.lpszClassName = "CaptionProbe";
    wc.lpfnWndProc = DefWindowProcA;
    wc.hCursor = LoadCursorA(NULL, IDC_ARROW);
    for (i = 0; i < 4; i++)
        caption(icon, i);
    PatBlt(m, 0, 0, 17, 16, WHITENESS);
    wsprintfA(text, "direct=%d\r\n",
              DrawIconEx(m, 0, 0, icon, 16, 16, 0, NULL, DI_NORMAL));
    put();
    compare(m, icon, 0, 0);
    translated(screen, m, icon);
    {
        static BITMAPINFO info;
        void *bits;
        HBITMAP dib;
        info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        info.bmiHeader.biWidth = 16;
        info.bmiHeader.biHeight = 16;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 24;
        dib = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &bits, NULL, 0);
        SelectObject(m, dib);
        PatBlt(m, 0, 0, 16, 16, WHITENESS);
        wsprintfA(text, "dib=%d\r\n",
                  DrawIconEx(m, 0, 0, icon, 16, 16, 0, NULL, DI_NORMAL));
        put();
        compare(m, icon, 0, 0);
        SelectObject(m, bmp);
        DeleteObject(dib);
    }
    SelectObject(m, old);
    DeleteDC(m);
    DeleteObject(bmp);
    ReleaseDC(NULL, screen);
}

static DEVMODEA mode;

void start(void)
{
    file = CreateFileA("C:\\CAP.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    mode.dmSize = sizeof mode;
    mode.dmBitsPerPel = 16;
    mode.dmFields = DM_BITSPERPEL;
    wsprintfA(text, "change16=%ld\r\n", ChangeDisplaySettingsA(&mode, 0));
    put();
    wsprintfA(text, "solid=%d\r\n", SystemParametersInfoA(0x1009, 0, NULL, 0));
    put();
    run(LoadIconA(GetModuleHandleA(NULL), MAKEINTRESOURCEA(128)));
#ifdef COMPARE_LOCAL
    {
        HICON a = LoadImageA(NULL, "C:\\FIRST.ICO", IMAGE_ICON, 32, 32,
                             LR_LOADFROMFILE);
        HICON b = LoadImageA(NULL, "C:\\SECOND.ICO", IMAGE_ICON, 32, 32,
                             LR_LOADFROMFILE);
        if (a)
            run(a);
        if (b)
            run(b);
    }
#endif
    ChangeDisplaySettingsA(NULL, 0);
    lstrcpyA(text, "done\r\n");
    put();
    CloseHandle(file);
    ExitProcess(0);
}
