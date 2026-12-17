/* Win98 SE edge-case probe for synchronous painting of WS_EX_TRANSPARENT windows.
   Writes C:\PRB\UPE.TXT. Built without the C runtime (MSVC x86 + subsys.py). */
#include <windows.h>

static HANDLE log_handle;
static int recording;

static HWND g_parent;
static HWND g_foreground;
static HWND g_fg_child;
static HWND g_sibling;
static HWND g_top_fg;
static HWND g_top_sib;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD written;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    if (n > 0) {
        SetFilePointer(log_handle, 0, 0, FILE_END);
        WriteFile(log_handle, line, (DWORD)n, &written, NULL);
        FlushFileBuffers(log_handle);
    }
}

static const char *wnd_name(HWND w)
{
    if (!w) return "null";
    if (w == g_parent) return "parent";
    if (w == g_foreground) return "foreground";
    if (w == g_fg_child) return "fg_child";
    if (w == g_sibling) return "sibling";
    if (w == g_top_fg) return "top_fg";
    if (w == g_top_sib) return "top_sib";
    return "other";
}

static unsigned is_dirty(HWND w)
{
    return (w && GetUpdateRect(w, NULL, FALSE)) ? 1 : 0;
}

static void reset_globals(void)
{
    g_parent = NULL;
    g_foreground = NULL;
    g_fg_child = NULL;
    g_sibling = NULL;
    g_top_fg = NULL;
    g_top_sib = NULL;
}

static LRESULT CALLBACK wnd_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    PAINTSTRUCT ps;
    if (msg == WM_NCPAINT) {
        if (recording)
            put("  ncpaint %s\r\n", wnd_name(w));
        return DefWindowProcA(w, msg, wp, lp);
    }
    if (msg == WM_ERASEBKGND) {
        if (recording)
            put("  erase %s\r\n", wnd_name(w));
        return 1;
    }
    if (msg == WM_PAINT) {
        if (recording)
            put("  paint %s\r\n", wnd_name(w));
        BeginPaint(w, &ps);
        EndPaint(w, &ps);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessageA(&m);
    }
}

/* Case 1: RDW_ERASENOW alone and RDW_UPDATENOW | RDW_ERASENOW */
static void case1(HINSTANCE inst, const char *label, int on_parent, UINT flags)
{
    reset_globals();
    g_parent = CreateWindowA("UPETEST", "Parent", WS_OVERLAPPEDWINDOW,
                             20, 20, 300, 240, NULL, NULL, inst, NULL);
    g_foreground = CreateWindowExA(WS_EX_TRANSPARENT, "UPETEST", "Foreground",
                                   WS_CHILD | WS_VISIBLE,
                                   10, 10, 100, 90, g_parent, NULL, inst, NULL);
    g_sibling = CreateWindowA("UPETEST", "Sibling", WS_CHILD | WS_VISIBLE,
                              110, 10, 60, 90, g_parent, NULL, inst, NULL);
    SetWindowPos(g_sibling, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(g_parent, SW_SHOW);
    UpdateWindow(g_parent);
    pump();
    ValidateRect(g_parent, NULL);
    ValidateRect(g_foreground, NULL);
    ValidateRect(g_sibling, NULL);

    InvalidateRect(g_foreground, NULL, TRUE);
    InvalidateRect(g_sibling, NULL, TRUE);

    put("case1 %s first=%s\r\n", label, wnd_name(GetWindow(g_parent, GW_CHILD)));
    put("  before parent=%u foreground=%u sibling=%u\r\n",
        is_dirty(g_parent), is_dirty(g_foreground), is_dirty(g_sibling));
    recording = 1;
    RedrawWindow(on_parent ? g_parent : g_foreground, NULL, NULL, flags);
    recording = 0;
    put("  after parent=%u foreground=%u sibling=%u\r\n",
        is_dirty(g_parent), is_dirty(g_foreground), is_dirty(g_sibling));

    DestroyWindow(g_parent);
    pump();
}

/* Case 2: Dirty child inside a deferred WS_EX_TRANSPARENT child */
static void case2_impl(HINSTANCE inst, const char *prefix, const char *label,
                       unsigned op, int clean_fg, int clean_sib, DWORD fg_ex_style)
{
    reset_globals();
    g_parent = CreateWindowA("UPETEST", "Parent", WS_OVERLAPPEDWINDOW,
                             20, 20, 300, 240, NULL, NULL, inst, NULL);
    g_foreground = CreateWindowExA(fg_ex_style, "UPETEST", "Foreground",
                                   WS_CHILD | WS_VISIBLE,
                                   10, 10, 100, 90, g_parent, NULL, inst, NULL);
    g_fg_child = CreateWindowA("UPETEST", "FgChild", WS_CHILD | WS_VISIBLE,
                               5, 5, 40, 40, g_foreground, NULL, inst, NULL);
    g_sibling = CreateWindowA("UPETEST", "Sibling", WS_CHILD | WS_VISIBLE,
                              110, 10, 60, 90, g_parent, NULL, inst, NULL);
    SetWindowPos(g_sibling, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(g_parent, SW_SHOW);
    UpdateWindow(g_parent);
    pump();
    ValidateRect(g_parent, NULL);
    ValidateRect(g_foreground, NULL);
    ValidateRect(g_fg_child, NULL);
    ValidateRect(g_sibling, NULL);

    InvalidateRect(g_parent, NULL, FALSE);
    if (clean_fg) {
        ValidateRect(g_foreground, NULL);
    } else {
        InvalidateRect(g_foreground, NULL, FALSE);
    }
    InvalidateRect(g_fg_child, NULL, FALSE);
    if (clean_sib) {
        ValidateRect(g_sibling, NULL);
    } else {
        InvalidateRect(g_sibling, NULL, FALSE);
    }

    put("%s %s first=%s\r\n", prefix, label, wnd_name(GetWindow(g_parent, GW_CHILD)));
    put("  before parent=%u foreground=%u fg_child=%u sibling=%u\r\n",
        is_dirty(g_parent), is_dirty(g_foreground),
        is_dirty(g_fg_child), is_dirty(g_sibling));
    recording = 1;
    if (op == 0)
        UpdateWindow(g_parent);
    else if (op == 1)
        RedrawWindow(g_parent, NULL, NULL, RDW_UPDATENOW | RDW_ALLCHILDREN);
    else if (op == 2)
        UpdateWindow(g_foreground);
    else if (op == 3)
        RedrawWindow(g_foreground, NULL, NULL, RDW_UPDATENOW | RDW_ALLCHILDREN);
    else
        RedrawWindow(g_foreground, NULL, NULL, RDW_UPDATENOW);
    recording = 0;
    put("  after parent=%u foreground=%u fg_child=%u sibling=%u\r\n",
        is_dirty(g_parent), is_dirty(g_foreground),
        is_dirty(g_fg_child), is_dirty(g_sibling));

    DestroyWindow(g_parent);
    pump();
}

static void case2(HINSTANCE inst, const char *label, unsigned op)
{
    case2_impl(inst, "case2", label, op, 0, 0, WS_EX_TRANSPARENT);
}

static void case2_clean_fg(HINSTANCE inst, const char *label, unsigned op)
{
    case2_impl(inst, "case2_clean_fg", label, op, 1, 0, WS_EX_TRANSPARENT);
}

static void case2_clean_fg_clean_sib(HINSTANCE inst, const char *label, unsigned op)
{
    case2_impl(inst, "case2_clean_fg_clean_sib", label, op, 1, 1, WS_EX_TRANSPARENT);
}

static void case2_clean_opaque(HINSTANCE inst, const char *label, unsigned op)
{
    case2_impl(inst, "case2_clean_opaque", label, op, 1, 0, 0);
}

static unsigned is_below(HWND upper, HWND lower)
{
    HWND cur = GetWindow(upper, GW_HWNDNEXT);
    while (cur) {
        if (cur == lower)
            return 1;
        cur = GetWindow(cur, GW_HWNDNEXT);
    }
    return 0;
}

/* Case 3: Top-level WS_EX_TRANSPARENT windows */
static void case3(HINSTANCE inst, const char *label, DWORD fg_style, int use_rdw)
{
    reset_globals();
    g_top_sib = CreateWindowA("UPETEST", "TopSib", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                              40, 40, 200, 150, NULL, NULL, inst, NULL);
    g_top_fg = CreateWindowExA(WS_EX_TRANSPARENT, "UPETEST", "TopFg", fg_style,
                               20, 20, 200, 150, NULL, NULL, inst, NULL);
    SetWindowPos(g_top_fg, HWND_TOP, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetWindowPos(g_top_sib, g_top_fg, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    ShowWindow(g_top_sib, SW_SHOWNA);
    ShowWindow(g_top_fg, SW_SHOWNA);
    UpdateWindow(g_top_sib);
    UpdateWindow(g_top_fg);
    pump();
    ValidateRect(g_top_sib, NULL);
    ValidateRect(g_top_fg, NULL);

    InvalidateRect(g_top_fg, NULL, FALSE);
    InvalidateRect(g_top_sib, NULL, FALSE);

    put("case3 %s created=%u sib_below_fg=%u fg_vis=%u sib_vis=%u\r\n",
        label, g_top_fg != NULL ? 1 : 0, is_below(g_top_fg, g_top_sib),
        IsWindowVisible(g_top_fg) ? 1 : 0, IsWindowVisible(g_top_sib) ? 1 : 0);
    put("  before top_fg=%u top_sib=%u\r\n",
        is_dirty(g_top_fg), is_dirty(g_top_sib));
    recording = 1;
    if (use_rdw)
        RedrawWindow(g_top_fg, NULL, NULL, RDW_UPDATENOW);
    else
        UpdateWindow(g_top_fg);
    recording = 0;
    put("  after top_fg=%u top_sib=%u\r\n",
        is_dirty(g_top_fg), is_dirty(g_top_sib));

    if (g_top_fg) DestroyWindow(g_top_fg);
    if (g_top_sib) DestroyWindow(g_top_sib);
    pump();
}

/* Case 4: Hidden (!WS_VISIBLE) dirty lower sibling */
static void case4(HINSTANCE inst, const char *label, int mode)
{
    reset_globals();
    g_parent = CreateWindowA("UPETEST", "Parent", WS_OVERLAPPEDWINDOW,
                             20, 20, 300, 240, NULL, NULL, inst, NULL);
    g_foreground = CreateWindowExA(WS_EX_TRANSPARENT, "UPETEST", "Foreground",
                                   WS_CHILD | WS_VISIBLE,
                                   10, 10, 100, 90, g_parent, NULL, inst, NULL);
    g_sibling = CreateWindowA("UPETEST", "Sibling", WS_CHILD | WS_VISIBLE,
                              110, 10, 60, 90, g_parent, NULL, inst, NULL);
    SetWindowPos(g_sibling, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(g_parent, SW_SHOW);
    UpdateWindow(g_parent);
    pump();
    ValidateRect(g_parent, NULL);
    ValidateRect(g_foreground, NULL);
    ValidateRect(g_sibling, NULL);

    if (mode == 0) {
        InvalidateRect(g_foreground, NULL, FALSE);
        InvalidateRect(g_sibling, NULL, FALSE);
        ShowWindow(g_sibling, SW_HIDE);
    } else if (mode == 1) {
        ShowWindow(g_sibling, SW_HIDE);
        InvalidateRect(g_foreground, NULL, FALSE);
        RedrawWindow(g_sibling, NULL, NULL, RDW_INTERNALPAINT | RDW_NOCHILDREN);
    } else if (mode == 2) {
        InvalidateRect(g_foreground, NULL, FALSE);
        InvalidateRect(g_sibling, NULL, FALSE);
        SetWindowLongA(g_sibling, GWL_STYLE,
                       GetWindowLongA(g_sibling, GWL_STYLE) & ~WS_VISIBLE);
    } else {
        InvalidateRect(g_foreground, NULL, FALSE);
        RedrawWindow(g_sibling, NULL, NULL, RDW_INTERNALPAINT | RDW_NOCHILDREN);
        ShowWindow(g_sibling, SW_HIDE);
    }

    put("case4 %s sib_vis=%u\r\n", label, IsWindowVisible(g_sibling) ? 1 : 0);
    put("  before foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));
    recording = 1;
    UpdateWindow(g_foreground);
    recording = 0;
    put("  after foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));

    if (mode == 3) {
        ShowWindow(g_sibling, SW_SHOW);
        put("  after_show sibling=%u\r\n", is_dirty(g_sibling));
        ValidateRect(g_sibling, NULL);
        put("  after_val sibling=%u\r\n", is_dirty(g_sibling));
        recording = 1;
        UpdateWindow(g_sibling);
        recording = 0;
        put("  after_update_sib sibling=%u\r\n", is_dirty(g_sibling));
    }

    DestroyWindow(g_parent);
    pump();
}

/* Case 5: Transparent child with RDW_INTERNALPAINT only */
static void case5(HINSTANCE inst)
{
    reset_globals();
    g_parent = CreateWindowA("UPETEST", "Parent", WS_OVERLAPPEDWINDOW,
                             20, 20, 300, 240, NULL, NULL, inst, NULL);
    g_foreground = CreateWindowExA(WS_EX_TRANSPARENT, "UPETEST", "Foreground",
                                   WS_CHILD | WS_VISIBLE,
                                   10, 10, 100, 90, g_parent, NULL, inst, NULL);
    g_sibling = CreateWindowA("UPETEST", "Sibling", WS_CHILD | WS_VISIBLE,
                              110, 10, 60, 90, g_parent, NULL, inst, NULL);
    SetWindowPos(g_sibling, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(g_parent, SW_SHOW);
    UpdateWindow(g_parent);
    pump();
    ValidateRect(g_parent, NULL);
    ValidateRect(g_foreground, NULL);
    ValidateRect(g_sibling, NULL);

    ValidateRect(g_foreground, NULL);
    RedrawWindow(g_foreground, NULL, NULL, RDW_INTERNALPAINT | RDW_NOCHILDREN);
    InvalidateRect(g_sibling, NULL, FALSE);

    put("case5 internal_paint_only first=%s\r\n",
        wnd_name(GetWindow(g_parent, GW_CHILD)));
    put("  before1 foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));
    recording = 1;
    UpdateWindow(g_foreground);
    recording = 0;
    put("  after1 foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));

    ValidateRect(g_sibling, NULL);
    put("  before2 foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));
    recording = 1;
    UpdateWindow(g_foreground);
    recording = 0;
    put("  after2 foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));

    DestroyWindow(g_parent);
    pump();
}

/* Case 6: Direct UpdateWindow(foreground) with dirty sibling ABOVE it */
static void case6(HINSTANCE inst)
{
    reset_globals();
    g_parent = CreateWindowA("UPETEST", "Parent", WS_OVERLAPPEDWINDOW,
                             20, 20, 300, 240, NULL, NULL, inst, NULL);
    g_foreground = CreateWindowExA(WS_EX_TRANSPARENT, "UPETEST", "Foreground",
                                   WS_CHILD | WS_VISIBLE,
                                   10, 10, 100, 90, g_parent, NULL, inst, NULL);
    g_sibling = CreateWindowA("UPETEST", "Sibling", WS_CHILD | WS_VISIBLE,
                              110, 10, 60, 90, g_parent, NULL, inst, NULL);
    SetWindowPos(g_foreground, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    ShowWindow(g_parent, SW_SHOW);
    UpdateWindow(g_parent);
    pump();
    ValidateRect(g_parent, NULL);
    ValidateRect(g_foreground, NULL);
    ValidateRect(g_sibling, NULL);

    InvalidateRect(g_foreground, NULL, FALSE);
    InvalidateRect(g_sibling, NULL, FALSE);

    put("case6 direct_update_below0 first=%s\r\n",
        wnd_name(GetWindow(g_parent, GW_CHILD)));
    put("  before foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));
    recording = 1;
    UpdateWindow(g_foreground);
    recording = 0;
    put("  after foreground=%u sibling=%u\r\n",
        is_dirty(g_foreground), is_dirty(g_sibling));

    DestroyWindow(g_parent);
    pump();
}

static WNDCLASSA g_wc;

void __stdcall start(void)
{
    HINSTANCE inst = GetModuleHandleA(NULL);
    log_handle = CreateFileA("C:\\PRB\\UPE.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                             NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_handle == INVALID_HANDLE_VALUE)
        ExitProcess(1);

    g_wc.lpfnWndProc = wnd_proc;
    g_wc.hInstance = inst;
    g_wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    g_wc.lpszClassName = "UPETEST";
    if (!RegisterClassA(&g_wc)) {
        put("RegisterClassA failed\r\n");
        CloseHandle(log_handle);
        ExitProcess(2);
    }

    /* Case 1 */
    case1(inst, "parent_erasenow", 1, RDW_ERASENOW | RDW_ALLCHILDREN);
    case1(inst, "fg_erasenow", 0, RDW_ERASENOW);
    case1(inst, "parent_updatenow_erasenow", 1,
          RDW_UPDATENOW | RDW_ERASENOW | RDW_ALLCHILDREN);
    case1(inst, "fg_updatenow_erasenow", 0, RDW_UPDATENOW | RDW_ERASENOW);

    /* Case 2 */
    case2(inst, "update_parent", 0);
    case2(inst, "rdw_parent_allchildren", 1);
    case2(inst, "update_fg", 2);
    case2_clean_fg(inst, "update_parent", 0);
    case2_clean_fg(inst, "rdw_parent_allchildren", 1);
    case2_clean_fg(inst, "update_fg", 2);
    case2_clean_fg(inst, "rdw_fg_allchildren", 3);
    case2_clean_fg(inst, "rdw_fg_updatenow_only", 4);
    case2_clean_fg_clean_sib(inst, "update_fg", 2);
    case2_clean_opaque(inst, "update_fg", 2);

    /* Case 3 */
    case3(inst, "overlapped_update", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0);
    case3(inst, "overlapped_rdw", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 1);
    case3(inst, "popup_update", WS_POPUP | WS_VISIBLE, 0);
    case3(inst, "popup_child_update", WS_POPUP | WS_CHILD | WS_VISIBLE, 0);

    /* Case 4 */
    case4(inst, "hidden_invalidated", 0);
    case4(inst, "hidden_internalpaint", 1);
    case4(inst, "hidden_style_dirty", 2);
    case4(inst, "hidden_internal_before_hide", 3);

    /* Case 5 */
    case5(inst);

    /* Case 6 */
    case6(inst);

    put("done\r\n");
    CloseHandle(log_handle);
    ExitProcess(0);
}
