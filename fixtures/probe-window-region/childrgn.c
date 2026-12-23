/* CHILDRGN.EXE: where a child draws and is hit when the window it is in
   has a region (SetWindowRgn). Logs C:\CHILDRGN.LOG. */

#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND top, child, inner;
static HINSTANCE inst;

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    return DefWindowProc(w, m, a, b);
}

static void pump(void)
{
    MSG m;
    int i;
    for (i = 0; i < 20; ++i) {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
        Sleep(5);
    }
}

static char name(HWND w)
{
    return w == top ? 'T' : w == child ? 'C' : w == inner ? 'I' : '-';
}

/* Row 50 and column 50 of the 100x100 window at 100, 100, every 10
   pixels: the color seen on the screen and the window hit there. */
static void look(const char *what)
{
    HDC dc = GetDC(0);
    int k, i;
    fprintf(out, "%s:", what);
    for (k = 0; k < 2; ++k) {
        fprintf(out, k ? ", down " : " across ");
        for (i = 5; i < 100; i += 10) {
            POINT p;
            COLORREF c;
            p.x = 100 + (k ? 55 : i);
            p.y = 100 + (k ? i : 55);
            c = GetPixel(dc, p.x, p.y);
            fprintf(out, "%c%c ", c == RGB(255, 0, 0) ? 'r' : c == RGB(0, 255, 0) ? 'g'
                    : c == RGB(0, 0, 255) ? 'b' : c == RGB(255, 255, 0) ? 'y' : '.',
                    name(WindowFromPoint(p)));
        }
    }
    ReleaseDC(0, dc);
    fprintf(out, "\n");
}

static void box(HWND w, const char *what)
{
    HDC dc = GetDC(w);
    RECT r;
    int kind = GetClipBox(dc, &r);
    fprintf(out, "  %s: %d, %ld %ld %ld %ld\n", what, kind, r.left, r.top, r.right, r.bottom);
    ReleaseDC(w, dc);
}

static void draw(HWND w)
{
    HDC dc = GetDC(w);
    RECT r = {0, 0, 200, 200};
    HBRUSH b = CreateSolidBrush(RGB(255, 255, 0));
    FillRect(dc, &r, b);
    DeleteObject(b);
    ReleaseDC(w, dc);
}

static void class(const char *n, COLORREF c, UINT style)
{
    WNDCLASS k;
    ZeroMemory(&k, sizeof k);
    k.style = style;
    k.lpfnWndProc = proc;
    k.hInstance = inst;
    k.hbrBackground = CreateSolidBrush(c);
    k.lpszClassName = n;
    RegisterClass(&k);
}

static void run(const char *what, DWORD style, DWORD childstyle, const char *childclass)
{
    HWND back = CreateWindowEx(0, "BACK", "", WS_POPUP | WS_VISIBLE, 50, 50, 250, 250, 0, 0, inst, 0);
    fprintf(out, "== %s\n", what);
    top = CreateWindowEx(0, "TOP", "", WS_POPUP | style, 100, 100, 100, 100, back, 0, inst, 0);
    child = CreateWindowEx(0, childclass, "", WS_CHILD | WS_VISIBLE | childstyle, 10, 10, 80, 80, top, 0, inst, 0);
    inner = CreateWindowEx(0, "INNER", "", WS_CHILD | WS_VISIBLE, 0, 40, 80, 10, child, 0, inst, 0);
    SetWindowRgn(top, CreateRectRgn(20, 30, 70, 80), TRUE);
    ShowWindow(top, SW_SHOWNA);
    pump();
    look("shown");
    box(top, "top's clip box");
    box(child, "child's");
    box(inner, "inner's");
    draw(child);
    look("child drawn on");
    draw(inner);
    look("inner drawn on");
    SetWindowRgn(child, CreateRectRgn(0, 0, 40, 80), TRUE);
    pump();
    look("a region of the child's too");
    box(child, "child's");
    box(inner, "inner's");
    SetWindowRgn(top, 0, TRUE);
    pump();
    look("the top's taken away");
    box(inner, "inner's");
    DestroyWindow(back);
    pump();
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE prev, LPSTR line, int show)
{
    inst = i;
    out = fopen("C:\\CHILDRGN.LOG", "w");
    class("BACK", RGB(1, 2, 3), 0);
    class("TOP", RGB(255, 0, 0), 0);
    class("CHILD", RGB(0, 255, 0), 0);
    class("OWNDC", RGB(0, 255, 0), CS_OWNDC);
    class("PARENTDC", RGB(0, 255, 0), CS_PARENTDC);
    class("INNER", RGB(0, 0, 255), 0);
    run("plain", 0, 0, "CHILD");
    run("clipchildren", WS_CLIPCHILDREN, WS_CLIPSIBLINGS, "CHILD");
    run("own DC", 0, 0, "OWNDC");
    run("parent's DC", 0, 0, "PARENTDC");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
