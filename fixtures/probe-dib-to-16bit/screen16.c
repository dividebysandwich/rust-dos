/* SCREEN16.EXE: the 16-bit pixels that GDI makes on the screen, through a
   window's DC, beside those that it makes in a compatible bitmap, by each
   way that takes a colour or a picture, and what comes back from the
   screen. Logs C:\SCREEN16.LOG. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HDC window, sheet, from;
static HBITMAP bits;
static WORD got[8];

static struct {
    BITMAPINFOHEADER h;
    DWORD q[256];
} info;

static void head(int bpp)
{
    memset(&info.h, 0, sizeof info.h);
    info.h.biSize = sizeof info.h;
    info.h.biWidth = info.h.biHeight = 1;
    info.h.biPlanes = 1;
    info.h.biBitCount = (WORD)bpp;
}

/* `c` in red, green and blue order from the top, as a DIB has it. */
static DWORD quad(COLORREF c)
{
    return (DWORD)GetRValue(c) << 16 | GetGValue(c) << 8 | GetBValue(c);
}

static void section(HDC to, int x, int bpp, DWORD v)
{
    HBITMAP d, old;
    void *mem;
    head(bpp);
    info.q[0] = v;
    d = CreateDIBSection(window, (BITMAPINFO *)&info, 0, &mem, 0, 0);
    *(DWORD *)mem = bpp == 8 ? 0 : v;
    old = SelectObject(from, d);
    BitBlt(to, x, 0, 1, 1, from, 0, 0, SRCCOPY);
    DeleteObject(SelectObject(from, old));
}

/* The colour by each way, on `to`; the pixels, read through a compatible
   bitmap, and GetPixel's of the first. */
static void ways(HDC to, COLORREF c, const char *name)
{
    HPEN p = CreatePen(PS_SOLID, 1, c), was;
    RECT r;
    HBITMAP copy, old;
    HDC dc;
    DWORD px = 0;
    int i;
    PatBlt(to, 0, 0, 8, 1, BLACKNESS);
    SetPixel(to, 0, 0, c);
    was = SelectObject(to, p);
    MoveToEx(to, 1, 0, 0);
    LineTo(to, 2, 0);
    DeleteObject(SelectObject(to, was));
    SetRect(&r, 2, 0, 3, 1);
    SetBkColor(to, c);
    ExtTextOut(to, 0, 0, ETO_OPAQUE, &r, "", 0, 0);
    section(to, 3, 8, quad(c));
    section(to, 4, 32, quad(c));
    section(to, 5, 16, quad(c) & 0x7FFF);
    head(8);
    info.q[0] = quad(c);
    SetDIBitsToDevice(to, 6, 0, 1, 1, 0, 0, 0, 1, &px, (BITMAPINFO *)&info, 0);
    head(24);
    px = quad(c);
    StretchDIBits(to, 7, 0, 1, 1, 0, 0, 1, 1, &px, (BITMAPINFO *)&info, 0, SRCCOPY);
    dc = CreateCompatibleDC(window);
    copy = CreateCompatibleBitmap(window, 8, 1);
    old = SelectObject(dc, copy);
    BitBlt(dc, 0, 0, 8, 1, to, 0, 0, SRCCOPY);
    GdiFlush();
    GetBitmapBits(copy, sizeof got, got);
    DeleteObject(SelectObject(dc, old));
    DeleteDC(dc);
    fprintf(out, "%s %06lX:", name, quad(c));
    for (i = 0; i < 8; ++i)
        fprintf(out, " %04X", got[i]);
    fprintf(out, " GetPixel");
    for (i = 0; i < 8; ++i)
        fprintf(out, " %06lX", quad(GetPixel(to, i, 0)));
    fprintf(out, " nearest %06lX\n", quad(GetNearestColor(to, c)));
}

/* A blit of the screen's pixels to a 32-bit section. */
static void deeper(COLORREF c)
{
    HBITMAP d, old;
    DWORD *mem;
    head(32);
    d = CreateDIBSection(window, (BITMAPINFO *)&info, 0, (void **)&mem, 0, 0);
    old = SelectObject(from, d);
    SetPixel(window, 0, 0, c);
    BitBlt(from, 0, 0, 1, 1, window, 0, 0, SRCCOPY);
    GdiFlush();
    fprintf(out, "screen's %06lX in 32 bits %08lX", quad(c), *mem);
    *mem = 0xFF8040;
    PatBlt(window, 0, 0, 1, 1, WHITENESS);
    SetPixel(window, 0, 0, c);
    BitBlt(window, 0, 0, 1, 1, from, 0, 0, SRCINVERT);
    fprintf(out, " XOR FF8040 GetPixel %06lX\n", quad(GetPixel(window, 0, 0)));
    DeleteObject(SelectObject(from, old));
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const COLORREF colours[] = {
        RGB(0, 0, 0),       RGB(1, 1, 1),       RGB(2, 2, 2),       RGB(3, 3, 3),
        RGB(4, 4, 4),       RGB(5, 6, 7),       RGB(8, 8, 8),       RGB(11, 12, 13),
        RGB(127, 127, 127), RGB(128, 128, 128), RGB(192, 192, 192), RGB(212, 208, 200),
        RGB(0x12, 0x34, 0x56), RGB(0x30, 0x66, 0xEA), RGB(250, 251, 252), RGB(255, 255, 255),
        RGB(0, 0, 128),     RGB(255, 0, 0),     RGB(0, 255, 0),     RGB(0, 0, 255),
    };
    DEVMODE dm;
    WNDCLASS wc;
    HWND h;
    MSG m;
    int i;
    out = fopen("C:\\SCREEN16.LOG", "w");
    memset(&dm, 0, sizeof dm);
    dm.dmSize = sizeof dm;
    dm.dmBitsPerPel = 16;
    dm.dmPelsWidth = 640;
    dm.dmPelsHeight = 480;
    dm.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    fprintf(out, "mode %ld\n", ChangeDisplaySettings(&dm, 0));
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = DefWindowProc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "Screen16";
    RegisterClass(&wc);
    h = CreateWindowEx(WS_EX_TOPMOST, "Screen16", "", WS_POPUP | WS_VISIBLE, 40, 40, 64, 64,
                       0, 0, inst, 0);
    UpdateWindow(h);
    SetCursorPos(400, 400);
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    window = GetDC(h);
    fprintf(out, "%d bits\n", GetDeviceCaps(window, BITSPIXEL));
    sheet = CreateCompatibleDC(window);
    from = CreateCompatibleDC(window);
    bits = CreateCompatibleBitmap(window, 8, 1);
    SelectObject(sheet, bits);
    for (i = 0; i < sizeof colours / sizeof colours[0]; ++i) {
        ways(window, colours[i], "screen");
        ways(sheet, colours[i], "bitmap");
        deeper(colours[i]);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
