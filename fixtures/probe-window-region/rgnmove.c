/* RGNMOVE.EXE: the mouse messages that windows get when SetWindowRgn
   changes which of them is under a cursor that stays where it is. Writes
   C:\RGNMOVE.LOG. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND below, above;

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *name = h == above ? "above" : h == below ? "below" : "?";
    if (m == WM_MOUSEMOVE)
        fprintf(out, " %s WM_MOUSEMOVE %d,%d", name, LOWORD(l), HIWORD(l));
    else if (m == WM_SETCURSOR)
        fprintf(out, " %s WM_SETCURSOR", name);
    else if (m == WM_NCHITTEST)
        fprintf(out, " %s WM_NCHITTEST", name);
    return DefWindowProc(h, m, w, l);
}

static void pump(const char *what)
{
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
        Sleep(5);
    } while (GetTickCount() - start < 500);
    fprintf(out, "  (%s)\n", what);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    int i;
    out = fopen("C:\\RGNMOVE.LOG", "w");
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = GetStockObject(GRAY_BRUSH);
    wc.hCursor = LoadCursor(0, IDC_ARROW);
    wc.lpszClassName = "RgnMove";
    RegisterClass(&wc);
    below = CreateWindow("RgnMove", "", WS_POPUP | WS_VISIBLE, 50, 50, 300, 300, 0, 0, inst, 0);
    above = CreateWindow("RgnMove", "", WS_POPUP | WS_VISIBLE, 100, 100, 200, 200, 0, 0, inst, 0);
    SetCursorPos(250, 250);
    pump("the cursor at 250,250");
    pump("nothing");
    for (i = 0; i < 2; ++i) {
        SetWindowRgn(above, CreateRectRgn(0, 0, 100, 100), !i);
        pump(i ? "a region without the cursor, no redraw" : "a region without the cursor, redraw");
        SetWindowRgn(above, CreateRectRgn(100, 100, 200, 200), !i);
        pump(i ? "a region with it, no redraw" : "a region with it, redraw");
        SetWindowRgn(above, CreateRectRgn(90, 90, 200, 200), !i);
        pump(i ? "another with it, no redraw" : "another with it, redraw");
        SetWindowRgn(above, 0, !i);
        pump(i ? "none, no redraw" : "none, redraw");
    }
    SetWindowPos(above, 0, 400, 100, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    pump("the window moved away");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
