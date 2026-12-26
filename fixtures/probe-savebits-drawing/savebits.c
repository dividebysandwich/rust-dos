/* What a window of class style CS_SAVEBITS leaves when it hides, after
   something was drawn under it: the update regions, and the pixels.
   README.md says how to run it. */
#include <windows.h>

static HANDLE out;
static HWND frame, own, button, other, kid;
static HINSTANCE instance;
/* What WM_PAINT does: 0 as DefWindowProc, 1 fill all of it, 2 write its
   rectangle to `painted`. */
static int paint_mode;
static char painted[200];

static void put(LPCSTR line) {
    DWORD n;
    WriteFile(out, line, lstrlenA(line), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_PAINT && hwnd == frame && paint_mode) {
        PAINTSTRUCT ps;
        RECT r;
        BeginPaint(hwnd, &ps);
        GetClientRect(hwnd, &r);
        if (paint_mode == 1) FillRect(ps.hdc, &r, GetStockObject(BLACK_BRUSH));
        else if (lstrlenA(painted) < 150)
            wsprintfA(painted + lstrlenA(painted), " (%d,%d)-(%d,%d)", ps.rcPaint.left, ps.rcPaint.top,
                      ps.rcPaint.right, ps.rcPaint.bottom);
        EndPaint(hwnd, &ps);
        return 0;
    }
    if (msg == WM_TIMER && hwnd == frame) {
        if (wp == 1) {
            HDC dc = GetDC(frame);
            RECT r;
            SetRect(&r, 60, 60, 70, 70);
            FillRect(dc, &r, GetStockObject(BLACK_BRUSH));
            ReleaseDC(frame, dc);
            KillTimer(frame, 1);
        } else {
            KillTimer(frame, 2);
            painted[0] = 0;
            PostMessageA(frame, WM_KEYDOWN, VK_ESCAPE, 0x00010001L);
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static void settle(void) {
    MSG msg;
    DWORD end = GetTickCount() + 300;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
        Sleep(10);
    }
}

static void update(LPSTR line, LPCSTR name, HWND hwnd) {
    HRGN rgn = CreateRectRgn(0, 0, 0, 0);
    RECT r;
    int kind = GetUpdateRgn(hwnd, rgn, FALSE);
    GetRgnBox(rgn, &r);
    wsprintfA(line + lstrlenA(line), " %s %d (%d,%d)-(%d,%d)", name, kind, r.left, r.top, r.right,
              r.bottom);
    DeleteObject(rgn);
}

static COLORREF at(HWND hwnd, int x, int y) {
    POINT p;
    HDC dc = GetDC(NULL);
    COLORREF c;
    p.x = x;
    p.y = y;
    ClientToScreen(hwnd, &p);
    c = GetPixel(dc, p.x, p.y);
    ReleaseDC(NULL, dc);
    return c;
}

static void box(HDC dc, int l, int t, int r, int b) {
    RECT rect;
    SetRect(&rect, l, t, r, b);
    FillRect(dc, &rect, GetStockObject(BLACK_BRUSH));
}

#define CASES 32
static LPCSTR names[CASES] = {
    "nothing drawn",
    "GetDC, FillRect wholly under",
    "GetDC, FillRect partly under",
    "GetDC, FillRect beside",
    "GetDC, two FillRects, around the window's corner",
    "own DC, FillRect wholly under, no ReleaseDC",
    "EnableWindow of a button under",
    "SetWindowText of a button under",
    "InvalidateRect and WM_PAINT under",
    "GetDC of the other window, FillRect wholly under",
    "GetDC, drawn and undone before the window shows",
    "GetDC before the window shows, FillRect and ReleaseDC under it",
    "GetDC, clip region (60,60)-(70,70), FillRect all over",
    "BeginPaint of (60,60)-(70,70), FillRect all over",
    "GetPixel under",
    "BitBlt from a memory DC wholly under",
    "TextOut wholly under",
    "GetWindowDC, FillRect of (60,60)-(70,70) of the window",
    "ExtFloodFill from beside, of the white around too",
    "ExtFloodFill inside a black frame beside",
    "Rectangle beside, 5 pixels from the window",
    "GetWindowDC, FillRect of (70,90)-(80,100) of the window",
    "TextOut in the window's middle",
    "TextOut that ends 5 pixels from the window",
    "LineTo that ends 1 pixel from the window",
    "two DCs one after the other, a FillRect each",
    "the screen's DC, FillRect wholly under",
    "BitBlt to a memory DC from under",
    "a CS_PARENTDC child beside, FillRect of its parent under",
    "SetPixel under",
    "SetPixelV under",
    "PatBlt under that changes no pixel",
};

/* The window lies over client (50,50)-(150,130) of the frame, or of
   `own`. */
static void one(int n, DWORD style, LPCSTR kind) {
    char line[400];
    WNDCLASSA wc;
    HWND top, below = n == 5 ? own : n == 9 ? other : frame;
    HDC dc, before = NULL;
    POINT p;
    ZeroMemory(&wc, sizeof wc);
    wc.style = style;
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = GetStockObject(LTGRAY_BRUSH);
    wc.lpszClassName = kind;
    RegisterClassA(&wc);
    EnableWindow(button, TRUE);
    SetWindowTextA(button, "One");
    SetWindowPos(below, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    InvalidateRect(frame, NULL, TRUE);
    InvalidateRect(own, NULL, TRUE);
    InvalidateRect(other, NULL, TRUE);
    settle();
    p.x = p.y = 50;
    ClientToScreen(below, &p);
    if (n == 10) {
        dc = GetDC(frame);
        box(dc, 60, 60, 70, 70);
        ReleaseDC(frame, dc);
    }
    if (n == 11) before = GetDC(frame);
    /* Beside the window that covers the frame, and its corner over it. */
    if (n == 28) MoveWindow(kid, 10, 10, 20, 20, TRUE), settle();
    top = CreateWindowExA(WS_EX_TOPMOST, kind, "", WS_POPUP, p.x, p.y, 100, 80, NULL, NULL, instance,
                          NULL);
    ShowWindow(top, SW_SHOWNOACTIVATE);
    settle();
    switch (n) {
    case 1: case 5: case 9:
        dc = GetDC(below);
        box(dc, 60, 60, 70, 70);
        if (n != 5) ReleaseDC(below, dc);
        break;
    case 2:
        dc = GetDC(frame);
        box(dc, 20, 60, 70, 70);
        ReleaseDC(frame, dc);
        break;
    case 3:
        dc = GetDC(frame);
        box(dc, 10, 10, 30, 30);
        ReleaseDC(frame, dc);
        break;
    case 4:
        dc = GetDC(frame);
        box(dc, 40, 100, 60, 110);
        box(dc, 90, 125, 100, 140);
        ReleaseDC(frame, dc);
        break;
    case 6: EnableWindow(button, FALSE); break;
    case 7: SetWindowTextA(button, "Two"); break;
    case 8: {
        RECT r;
        SetRect(&r, 60, 60, 70, 70);
        InvalidateRect(frame, &r, TRUE);
        UpdateWindow(frame);
        break;
    }
    case 12: {
        HRGN clip = CreateRectRgn(60, 60, 70, 70);
        dc = GetDC(frame);
        SelectClipRgn(dc, clip);
        box(dc, 0, 0, 200, 200);
        ReleaseDC(frame, dc);
        DeleteObject(clip);
        break;
    }
    case 13: {
        RECT r;
        SetRect(&r, 60, 60, 70, 70);
        paint_mode = 1;
        InvalidateRect(frame, &r, TRUE);
        UpdateWindow(frame);
        paint_mode = 0;
        break;
    }
    case 14:
        dc = GetDC(frame);
        GetPixel(dc, 65, 65);
        ReleaseDC(frame, dc);
        break;
    case 15: {
        HDC mem;
        HBITMAP b, old;
        dc = GetDC(frame);
        mem = CreateCompatibleDC(dc);
        b = CreateCompatibleBitmap(dc, 10, 10);
        old = SelectObject(mem, b);
        BitBlt(dc, 60, 60, 10, 10, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(b);
        DeleteDC(mem);
        ReleaseDC(frame, dc);
        break;
    }
    case 16:
        dc = GetDC(frame);
        TextOutA(dc, 60, 60, "MMM", 3);
        ReleaseDC(frame, dc);
        break;
    case 17:
        dc = GetWindowDC(frame);
        box(dc, 60, 60, 70, 70);
        ReleaseDC(frame, dc);
        break;
    case 18: case 19:
        dc = GetDC(frame);
        if (n == 19) {
            RECT r;
            SetRect(&r, 10, 10, 31, 31);
            FrameRect(dc, &r, GetStockObject(BLACK_BRUSH));
        }
        SelectObject(dc, GetStockObject(GRAY_BRUSH));
        ExtFloodFill(dc, 20, 20, RGB(255, 255, 255), FLOODFILLSURFACE);
        ReleaseDC(frame, dc);
        break;
    case 20:
        dc = GetDC(frame);
        Rectangle(dc, 20, 60, 45, 70);
        ReleaseDC(frame, dc);
        break;
    case 21:
        dc = GetWindowDC(frame);
        box(dc, 70, 90, 80, 100);
        ReleaseDC(frame, dc);
        break;
    case 22: case 23: {
        SIZE size;
        dc = GetDC(frame);
        GetTextExtentPoint32A(dc, "MMM", 3, &size);
        TextOutA(dc, n == 22 ? 80 : 45 - size.cx, 70, "MMM", 3);
        ReleaseDC(frame, dc);
        break;
    }
    case 24:
        dc = GetDC(frame);
        MoveToEx(dc, 20, 65, NULL);
        LineTo(dc, 49, 65);
        ReleaseDC(frame, dc);
        break;
    case 25:
        dc = GetDC(frame);
        box(dc, 60, 60, 70, 70);
        ReleaseDC(frame, dc);
        dc = GetDC(frame);
        box(dc, 100, 100, 110, 110);
        ReleaseDC(frame, dc);
        break;
    case 26:
        dc = GetDC(NULL);
        box(dc, p.x + 10, p.y + 10, p.x + 20, p.y + 20);
        ReleaseDC(NULL, dc);
        break;
    case 27: {
        HDC mem;
        HBITMAP b, old;
        dc = GetDC(frame);
        mem = CreateCompatibleDC(dc);
        b = CreateCompatibleBitmap(dc, 10, 10);
        old = SelectObject(mem, b);
        BitBlt(mem, 0, 0, 10, 10, dc, 60, 60, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(b);
        DeleteDC(mem);
        ReleaseDC(frame, dc);
        break;
    }
    case 28:
        dc = GetDC(kid);
        box(dc, 50, 50, 60, 60);
        ReleaseDC(kid, dc);
        break;
    case 29:
        dc = GetDC(frame);
        SetPixel(dc, 65, 65, 0);
        ReleaseDC(frame, dc);
        break;
    case 30:
        dc = GetDC(frame);
        SetPixelV(dc, 65, 65, 0);
        ReleaseDC(frame, dc);
        break;
    case 31:
        dc = GetDC(frame);
        PatBlt(dc, 60, 60, 10, 10, 0xAA0029);
        ReleaseDC(frame, dc);
        break;
    case 11:
        box(before, 60, 60, 70, 70);
        ReleaseDC(frame, before);
        break;
    }
    GdiFlush();
    /* No message is taken from here on until the regions are read. */
    ShowWindow(top, SW_HIDE);
    wsprintfA(line, "%s, %s:", kind, names[n]);
    update(line, "update region", below);
    if (n == 6 || n == 7) update(line, "button", button);
    wsprintfA(line + lstrlenA(line), " pixel %06lX", at(below, 65, 65));
    put(line);
    if (n == 6 || n == 7) {
        /* The button's text, in the columns of its middle. */
        int x, y, dark = 0, gray = 0;
        settle();
        for (y = 75; y < 95; y++)
            for (x = 65; x < 135; x++) {
                COLORREF c = at(frame, x, y);
                dark += c == GetSysColor(COLOR_BTNTEXT);
                gray += c == GetSysColor(COLOR_GRAYTEXT);
            }
        wsprintfA(line, "  then the button has %d pixels of its text's color and %d of gray text's",
                  dark, gray);
        put(line);
    }
    DestroyWindow(top);
    settle();
}

/* A menu over client (50,50) of the frame. With `draw`, the frame draws
   under it. */
static void menu(BOOL draw) {
    char line[300];
    HMENU m = CreatePopupMenu();
    POINT p;
    AppendMenuA(m, MF_STRING, 1, "A long menu item");
    AppendMenuA(m, MF_STRING, 2, "Another");
    AppendMenuA(m, MF_STRING, 3, "The third");
    SetForegroundWindow(frame);
    InvalidateRect(frame, NULL, TRUE);
    settle();
    p.x = p.y = 50;
    ClientToScreen(frame, &p);
    paint_mode = 2;
    if (draw) SetTimer(frame, 1, 500, NULL);
    SetTimer(frame, 2, 1000, NULL);
    TrackPopupMenu(m, 0, p.x, p.y, 0, frame, NULL);
    settle();
    paint_mode = 0;
    wsprintfA(line, "a menu, %s: WM_PAINT of%s", (LPSTR)(draw ? "FillRect under" : "nothing drawn"),
              painted[0] ? painted : " nothing");
    put(line);
    DestroyMenu(m);
}

void start(void) {
    WNDCLASSA wc;
    int i;
    instance = GetModuleHandleA(NULL);
    out = CreateFileA("C:\\PRB\\SAVEBITS.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    ZeroMemory(&wc, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszClassName = "SaveBitsFrame";
    RegisterClassA(&wc);
    wc.style = CS_OWNDC;
    wc.lpszClassName = "SaveBitsOwn";
    RegisterClassA(&wc);
    own = CreateWindowA("SaveBitsOwn", "Own", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 20, 250, 220, NULL,
                        NULL, instance, NULL);
    other = CreateWindowA("SaveBitsFrame", "Other", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 250, 250, 200,
                          NULL, NULL, instance, NULL);
    frame = CreateWindowA("SaveBitsFrame", "Frame", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 20, 250, 220,
                          NULL, NULL, instance, NULL);
    button = CreateWindowA("BUTTON", "One", WS_CHILD | WS_VISIBLE, 60, 72, 80, 26, frame, NULL, instance,
                           NULL);
    wc.style = CS_PARENTDC;
    wc.lpszClassName = "SaveBitsKid";
    RegisterClassA(&wc);
    kid = CreateWindowA("SaveBitsKid", "", WS_CHILD | WS_VISIBLE, 10, 150, 20, 20, frame, NULL, instance, NULL);
    settle();
    for (i = 0; i < CASES; i++) one(i, CS_SAVEBITS, "SAVEBITS");
    one(0, 0, "plain");
    one(1, 0, "plain");
    menu(FALSE);
    menu(TRUE);
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}

/* The compiler calls it for the zeroed structures. */
#pragma function(memset)
void *__cdecl memset(void *p, int c, size_t n) {
    BYTE *b = p;
    while (n--) *b++ = (BYTE)c;
    return p;
}
