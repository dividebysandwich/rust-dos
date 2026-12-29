#define STRICT
#include <windows.h>
#include <string.h>

static HFILE output;
static HWND root, other, raised, pane, canvas;
static unsigned phase;

static void put(LPCSTR text)
{
    _lwrite(output, text, lstrlen(text));
}

static LPCSTR label(HWND window)
{
    if (window == root) return "parent";
    if (window == other) return "other";
    if (window == raised) return "document";
    if (window == pane) return "pane";
    if (window == canvas) return "canvas";
    return "?";
}

static void region(LPCSTR event, HWND window, int kind, RECT *rect)
{
    char line[120];
    wsprintf(line, "%u %s %s %d (%d %d %d %d)\r\n", phase,
             event, label(window), kind, rect->left, rect->top,
             rect->right, rect->bottom);
    put(line);
}

static LRESULT CALLBACK WindowProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_ERASEBKGND) {
        RECT clip = {0, 0, 0, 0};
        int kind = GetClipBox((HDC)wp, &clip);
        if (phase)
            region("erase", hwnd, kind, &clip);
        if (phase && hwnd == canvas && kind != NULLREGION && kind != ERROR)
            ValidateRect(hwnd, &clip);
        return 1;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        if (phase)
            region("paint", hwnd, paint.fErase, &paint.rcPaint);
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static void drain(void)
{
    MSG msg;
    unsigned limit = 100;
    while (limit-- && PeekMessage(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
}

static HWND child(HINSTANCE instance, HWND parent, DWORD extra, int x, int y,
                  int width, int height)
{
    return CreateWindow("ZPaint", "", WS_CHILD | WS_VISIBLE | extra, x, y,
                        width, height, parent, 0, instance, 0);
}

static void measure(HINSTANCE instance, DWORD clipping, BOOL raise)
{
    RECT rect;
    BOOL pending;
    root = CreateWindow("ZPaint", "Restack probe",
                        WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
                        40, 40, 440, 340, 0, 0, instance, 0);
    raised = child(instance, root, WS_CLIPSIBLINGS | clipping, 10, 10, 360, 250);
    pane = child(instance, raised, clipping, 0, 0, 350, 240);
    canvas = child(instance, pane, WS_BORDER, 60, 60, 100, 80);
    other = child(instance, root, WS_CLIPSIBLINGS | WS_BORDER, 40, 40, 210, 170);
    if (!root || !raised || !pane || !canvas || !other) {
        put("CreateWindow failed\r\n");
        return;
    }
    SetWindowPos(other, HWND_TOP, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    drain();
    ValidateRect(root, 0);
    ValidateRect(other, 0);
    ValidateRect(raised, 0);
    ValidateRect(pane, 0);
    ValidateRect(canvas, 0);
    put(clipping ? "clip descendants " : "unclipped descendants ");
    put(raise ? "raise\r\n" : "lower sibling\r\n");
    phase = 1;
    if (raise)
        BringWindowToTop(raised);
    else
        SetWindowPos(other, HWND_BOTTOM, 0, 0, 0, 0,
                     SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    phase = 2;
    SetRectEmpty(&rect);
    pending = GetUpdateRect(canvas, &rect, FALSE);
    region("pending", canvas, pending, &rect);
    drain();
    phase = 0;
    DestroyWindow(root);
    drain();
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    (void)previous;
    (void)cmd;
    (void)show;
    output = _lcreat("C:\\ZPAINT.TXT", 0);
    if (output == HFILE_ERROR)
        return 1;
    memset(&wc, 0, sizeof(wc));
    wc.hInstance = instance;
    wc.lpfnWndProc = WindowProc;
    wc.lpszClassName = "ZPaint";
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    if (!RegisterClass(&wc))
        return 2;
    measure(instance, 0, TRUE);
    measure(instance, 0, FALSE);
    measure(instance, WS_CLIPCHILDREN, TRUE);
    measure(instance, WS_CLIPCHILDREN, FALSE);
    put("done\r\n");
    _lclose(output);
    return 0;
}
