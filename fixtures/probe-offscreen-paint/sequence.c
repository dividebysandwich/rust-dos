#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static unsigned paints, ncpaints;
static char text[1024];

static LRESULT CALLBACK wndproc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_PAINT) {
        ++paints;
        ValidateRect(w, NULL);
        return 0;
    }
    if (msg == WM_NCPAINT) ++ncpaints;
    return DefWindowProcA(w, msg, wp, lp);
}

static void log_state(const char *label, HWND w, BOOL ok) {
    RECT r = {99, 99, 99, 99};
    char row[128];
    BOOL dirty = GetUpdateRect(w, &r, FALSE);
    wsprintfA(row, "%s: ok=%u dirty=%u [%ld,%ld,%ld,%ld] p=%u nc=%u\r\n",
        label, ok, dirty, r.left, r.top, r.right, r.bottom, paints, ncpaints);
    lstrcatA(text, row);
}

static void paint_now(const char *label, HWND w) {
    paints = ncpaints = 0;
    log_state(label, w, UpdateWindow(w));
}

static char shrink_text[1024];

static HWND popup(WNDCLASSA *wc, const char *name, int x, int y, DWORD style) {
    HWND w;
    paints = ncpaints = 0;
    w = CreateWindowExA(0, wc->lpszClassName, name, WS_POPUP | style,
        x, y, 100, 100, NULL, NULL, wc->hInstance, NULL);
    if (!w) ExitProcess(4);
    return w;
}

static void probe_moves(WNDCLASSA *wc) {
    const UINT flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
    RECT not_shown = {0, 0, 25, 100};
    HWND w = popup(wc, "off", -150, -150, WS_VISIBLE);
    log_state("create off", w, TRUE);
    log_state("explicit off", w, InvalidateRect(w, NULL, FALSE));
    paint_now("update off", w);
    log_state("move no redraw", w, SetWindowPos(w, NULL, 40, 40, 0, 0, flags));
    paint_now("update visible", w);
    DestroyWindow(w);

    w = popup(wc, "off", -150, -150, 0);
    ShowWindow(w, SW_SHOWNA);
    log_state("show off", w, TRUE);
    log_state("move redraw", w,
        SetWindowPos(w, NULL, 40, 40, 0, 0, flags & ~SWP_NOREDRAW));
    paint_now("move painted", w);
    DestroyWindow(w);
    MessageBoxA(NULL, text, "Offscreen setup/move", MB_OK);
    text[0] = 0;

    w = popup(wc, "in", 40, 40, WS_VISIBLE);
    log_state("create visible", w, TRUE);
    log_state("move off dirty", w,
        SetWindowPos(w, NULL, -150, -150, 0, 0, flags));
    paint_now("update moved", w);
    log_state("move back", w, SetWindowPos(w, NULL, 40, 40, 0, 0, flags));
    DestroyWindow(w);

    w = popup(wc, "partial", -50, 40, WS_VISIBLE);
    paint_now("initial partial", w);
    log_state("invalidate clipped", w, InvalidateRect(w, &not_shown, FALSE));
    paint_now("update clipped", w);
    DestroyWindow(w);
    MessageBoxA(NULL, text, "Existing and partial damage", MB_OK);
    lstrcpyA(text, shrink_text);
}

void entry(void) {
    const UINT flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
    WNDCLASSA wc;
    HWND w;
    MSG msg;
    BOOL ok;
    unsigned i;
    wc.style = 0;
    wc.lpfnWndProc = wndproc;
    wc.cbClsExtra = wc.cbWndExtra = 0;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hIcon = wc.hCursor = NULL;
    wc.hbrBackground = NULL;
    wc.lpszMenuName = NULL;
    wc.lpszClassName = "ResizePaint";
    if (!RegisterClassA(&wc)) ExitProcess(3);
    w = CreateWindowExA(0, wc.lpszClassName, "shrink", WS_POPUP | WS_VISIBLE,
        -150, 0, 200, 100, NULL, NULL, wc.hInstance, NULL);
    if (!w) ExitProcess(4);
    log_state("create", w, TRUE);
    ok = SetWindowPos(w, NULL, 0, 0, 100, 100, flags);
    log_state("shrink", w, ok);
    paint_now("update small", w);
    for (i = 0; i < 20 && PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE); ++i)
        DispatchMessageA(&msg);
    log_state("pump small", w, i < 20);
    ok = SetWindowPos(w, NULL, 0, 0, 200, 100, flags);
    log_state("regrow", w, ok);
    paint_now("update grown", w);
    lstrcpyA(shrink_text, text);
    text[0] = 0;
    probe_moves(&wc);
    MessageBoxA(NULL, text, "Shrink probe", MB_OK);
    ExitProcess(0);
}
