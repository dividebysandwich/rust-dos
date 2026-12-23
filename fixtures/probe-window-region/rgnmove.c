/* RGNMOVE.EXE: the mouse messages that windows get when SetWindowRgn
   changes which of them is under a cursor that stays where it is. Writes
   C:\RGNMOVE.LOG. */
#include <windows.h>
#include <stdio.h>

static FILE *out;
static HWND below, above, beside;

static HWND child;
static int answers, handled, paints;

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    const char *name = h == above ? "above" : h == below ? "below" : h == child ? "child" : "beside";
    if (answers) {
        /* Answers each move with the same region again. */
        paints += m == WM_PAINT;
        if (m == WM_MOUSEMOVE && h == above) {
            ++handled;
            SetWindowRgn(h, CreateRectRgn(0, 0, 200, 200), answers == 2);
        }
        return DefWindowProc(h, m, w, l);
    }
    if (m == WM_MOUSEMOVE)
        fprintf(out, " %s WM_MOUSEMOVE %d,%d", name, LOWORD(l), HIWORD(l));
    else if (m == WM_SETCURSOR)
        fprintf(out, " %s WM_SETCURSOR", name);
    else if (m == WM_NCHITTEST)
        fprintf(out, " %s WM_NCHITTEST", name);
    return DefWindowProc(h, m, w, l);
}

static DWORD last;
static int seen;

/* The messages of a second, or with `settle` until two seconds pass
   without one: a mouse can send moves of its own after a SetCursorPos. */
static void pump(const char *what, int settle)
{
    DWORD start = GetTickCount();
    MSG m;
    last = start;
    seen = 0;
    fprintf(out, "%s:", what);
    do {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            if (m.message == WM_MOUSEMOVE) {
                last = GetTickCount();
                ++seen;
            }
            DispatchMessage(&m);
            if (answers && GetTickCount() - start >= 1000) {
                fprintf(out, " and still more");
                break;
            }
        }
        Sleep(5);
    } while (settle ? GetTickCount() - last < 2000 && GetTickCount() - start < 30000
                    : GetTickCount() - start < 1000);
    fprintf(out, " = %d moves\n", seen);
    fflush(out);
}

static void region(HWND w, HRGN r, BOOL redraw, const char *what)
{
    pump("  control", 0);
    SetWindowRgn(w, r, redraw);
    pump(what, 0);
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
    below = CreateWindowEx(WS_EX_TOPMOST, "RgnMove", "", WS_POPUP | WS_VISIBLE, 50, 50, 300, 300, 0, 0, inst, 0);
    above = CreateWindowEx(WS_EX_TOPMOST, "RgnMove", "", WS_POPUP | WS_VISIBLE, 100, 100, 200, 200, 0, 0, inst, 0);
    beside = CreateWindowEx(WS_EX_TOPMOST, "RgnMove", "", WS_POPUP | WS_VISIBLE, 400, 50, 100, 100, 0, 0, inst, 0);
    SetCursorPos(250, 250);
    pump("the cursor at 250,250", 1);
    for (i = 0; i < 2; ++i) {
        fprintf(out, "%s\n", i ? "without redraw" : "with redraw");
        region(above, CreateRectRgn(0, 0, 100, 100), !i, "a region without the cursor");
        region(above, CreateRectRgn(0, 0, 80, 80), !i, "another without it");
        region(above, CreateRectRgn(100, 100, 200, 200), !i, "a region with it");
        region(above, CreateRectRgn(90, 90, 200, 200), !i, "another with it");
        region(above, 0, !i, "none");
        region(above, 0, !i, "none again");
        region(beside, CreateRectRgn(0, 0, 50, 50), !i, "a region of a window elsewhere");
        region(beside, 0, !i, "none there");
        ShowWindow(above, SW_HIDE);
        pump("hidden", 1);
        region(above, CreateRectRgn(0, 0, 150, 200), !i, "a region of the hidden window");
        region(above, 0, !i, "none for the hidden window");
        ShowWindow(above, SW_SHOWNA);
        pump("shown", 1);
    }
    child = CreateWindowEx(0, "RgnMove", "", WS_CHILD | WS_VISIBLE, 120, 120, 70, 70, above, 0, inst, 0);
    pump("a child under the cursor", 1);
    region(child, CreateRectRgn(0, 0, 10, 10), TRUE, "a region of the child without the cursor");
    region(child, CreateRectRgn(0, 0, 60, 60), TRUE, "a region of the child with it");
    region(child, 0, TRUE, "none");
    DestroyWindow(child);
    child = 0;
    SetCapture(beside);
    pump("the window beside has the capture", 1);
    region(above, CreateRectRgn(0, 0, 100, 100), TRUE, "a region without the cursor");
    region(above, 0, TRUE, "none");
    ReleaseCapture();
    pump("released", 1);
    for (answers = 1; answers < 3; ++answers) {
        fprintf(out, "a window that answers a move with SetWindowRgn%s, ", answers == 1 ? ", no redraw" : "");
        handled = paints = 0;
        SetWindowRgn(above, CreateRectRgn(0, 0, 200, 200), FALSE);
        InvalidateRect(above, 0, TRUE);
        pump("a second", 0);
        fprintf(out, "  %s, %s\n", handled > 20 ? "over 20 moves" : handled > 3 ? "4 to 20 moves" : "up to 3 moves",
                paints ? "painted" : "not painted");
    }
    answers = 0;
    SetWindowRgn(above, 0, TRUE);
    pump("then", 1);
    pump("  control", 0);
    SetWindowPos(above, 0, 400, 200, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    pump("the window moved away", 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
