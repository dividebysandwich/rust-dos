/* What a DC's text and background colors do to an icon drawn on it.
   README.md says how to run it. */
#include <windows.h>

static HANDLE out;
static HWND frame;
static COLORREF ctl_text, ctl_back;

static void put(LPCSTR line) {
    DWORD n;
    WriteFile(out, line, lstrlenA(line), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_CTLCOLORSTATIC) {
        SetTextColor((HDC)wp, ctl_text);
        SetBkColor((HDC)wp, ctl_back);
        return (LRESULT)GetStockObject(LTGRAY_BRUSH);
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static void settle(void) {
    MSG msg;
    DWORD end = GetTickCount() + 200;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
        Sleep(10);
    }
}

static void quarter(HDC dc, int n, COLORREF c) {
    RECT r;
    HBRUSH b = CreateSolidBrush(c);
    SetRect(&r, n % 2 * 16, n / 2 * 16, n % 2 * 16 + 16, n / 2 * 16 + 16);
    FillRect(dc, &r, b);
    DeleteObject(b);
}

/* 32 by 32, its quarters: transparent, white, red, and the inverse of the
   screen. A mono one has black for red. */
static HICON icon(BOOL mono) {
    ICONINFO info;
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP mask = CreateBitmap(32, mono ? 64 : 32, 1, 1, NULL), color = NULL, old;
    HICON made;
    old = SelectObject(dc, mask);
    quarter(dc, 0, 0xFFFFFF);
    quarter(dc, 1, 0);
    quarter(dc, 2, 0);
    quarter(dc, 3, 0xFFFFFF);
    if (mono) {
        quarter(dc, 4, 0);
        quarter(dc, 5, 0xFFFFFF);
        quarter(dc, 6, 0);
        quarter(dc, 7, 0xFFFFFF);
    } else {
        color = CreateCompatibleBitmap(screen, 32, 32);
        SelectObject(dc, color);
        quarter(dc, 0, 0);
        quarter(dc, 1, 0xFFFFFF);
        quarter(dc, 2, 0x0000FF);
        quarter(dc, 3, 0xFFFFFF);
    }
    SelectObject(dc, old);
    info.fIcon = TRUE;
    info.xHotspot = info.yHotspot = 0;
    info.hbmMask = mask;
    info.hbmColor = color;
    made = CreateIconIndirect(&info);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
    return made;
}

static void read(LPCSTR name, HDC dc, int x, int y) {
    char line[200];
    wsprintfA(line, "%s: transparent %06lX white %06lX red %06lX inverse %06lX", name,
              GetPixel(dc, x + 8, y + 8), GetPixel(dc, x + 24, y + 8), GetPixel(dc, x + 8, y + 24),
              GetPixel(dc, x + 24, y + 24));
    put(line);
}

static void draw(LPCSTR colors, HICON i, LPCSTR kind, COLORREF text, COLORREF back) {
    static const struct {
        LPCSTR name;
        UINT flags;
    } ways[] = {{"DrawIcon", 0}, {"DrawIconEx DI_NORMAL", DI_NORMAL}, {"DrawIconEx DI_MASK", DI_MASK},
                {"DrawIconEx DI_IMAGE", DI_IMAGE}};
    char name[100], line[200];
    int n;
    RECT r;
    HDC dc = GetDC(frame);
    HWND s;
    for (n = 0; n < 4; n++) {
        SetRect(&r, 0, 0, 40, 40);
        FillRect(dc, &r, GetStockObject(LTGRAY_BRUSH));
        SetTextColor(dc, text);
        SetBkColor(dc, back);
        if (n) DrawIconEx(dc, 4, 4, i, 32, 32, 0, NULL, ways[n].flags);
        else DrawIcon(dc, 4, 4, i);
        wsprintfA(name, "%s, %s, %s", colors, kind, ways[n].name);
        read(name, dc, 4, 4);
        if (GetTextColor(dc) != text || GetBkColor(dc) != back) put("  the DC's colors changed");
    }
    ctl_text = text;
    ctl_back = back;
    s = CreateWindowA("STATIC", "", WS_CHILD | WS_VISIBLE | SS_ICON, 100, 4, 32, 32, frame, NULL,
                      GetModuleHandleA(NULL), NULL);
    SendMessageA(s, STM_SETICON, (WPARAM)i, 0);
    settle();
    wsprintfA(name, "%s, %s, a static control", colors, kind);
    read(name, dc, 100, 4);
    DestroyWindow(s);
    settle();
    /* The class has no small icon, so the caption's is this one scaled. */
    s = CreateWindowA("IconColors", "", WS_POPUP | WS_CAPTION | WS_SYSMENU, 0, 0, 100, 60, NULL, NULL,
                      GetModuleHandleA(NULL), NULL);
    SendMessageA(s, WM_SETICON, ICON_BIG, (LPARAM)i);
    SetRect(&r, 0, 50, 100, 68);
    SetTextColor(dc, text);
    SetBkColor(dc, back);
    DrawCaption(s, dc, &r, DC_ICON);
    wsprintfA(line, "%s, %s, DrawCaption: transparent %06lX white %06lX red %06lX inverse %06lX", colors,
              kind, GetPixel(dc, 6, 55), GetPixel(dc, 13, 55), GetPixel(dc, 6, 62),
              GetPixel(dc, 13, 62));
    put(line);
    if (GetTextColor(dc) != text || GetBkColor(dc) != back) put("  the DC's colors changed");
    DestroyWindow(s);
    ReleaseDC(frame, dc);
}

static void both(LPCSTR colors, COLORREF text, COLORREF back) {
    draw(colors, icon(FALSE), "color icon", text, back);
    draw(colors, icon(TRUE), "mono icon", text, back);
}

void start(void) {
    static WNDCLASSA wc;
    char line[60];
    HDC dc;
    out = CreateFileA("C:\\PRB\\ICONCOL.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    dc = GetDC(NULL);
    wsprintfA(line, "%d bits a pixel", GetDeviceCaps(dc, BITSPIXEL));
    put(line);
    ReleaseDC(NULL, dc);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(LTGRAY_BRUSH);
    wc.lpszClassName = "IconColors";
    RegisterClassA(&wc);
    frame = CreateWindowExA(WS_EX_TOPMOST, "IconColors", "", WS_POPUP | WS_VISIBLE, 0, 0, 200, 100, NULL,
                            NULL, wc.hInstance, NULL);
    settle();
    both("black on white", 0, 0xFFFFFF);
    both("white on black", 0xFFFFFF, 0);
    both("blue on gray", 0xFF0000, 0x808080);
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}
