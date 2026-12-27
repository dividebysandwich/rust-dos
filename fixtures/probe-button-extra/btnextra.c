/*
 * Probe of USER32 "Button" control extra bytes at offset 0 on Windows 98 SE (#4393).
 * Built without the C runtime (see build.cmd).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE g_log;
static char g_buf[512];
static int g_cmd_count;
static WNDPROC g_old_proc;
static WORD g_sub_down_word;
static WORD g_sub_up_word;

static void write_str(const char *s) {
    DWORD n = 0, written = 0;
    while (s[n]) n++;
    WriteFile(g_log, s, n, &written, NULL);
}

static void write_fmt(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(g_buf, fmt, ap);
    va_end(ap);
    write_str(g_buf);
}

static void log_btn(const char *label, HWND hwnd) {
    WORD w0 = GetWindowWord(hwnd, 0);
    DWORD l0 = (DWORD)GetWindowLongA(hwnd, 0);
    LRESULT chk = SendMessageA(hwnd, BM_GETCHECK, 0, 0);
    LRESULT st = SendMessageA(hwnd, BM_GETSTATE, 0, 0);
    write_fmt("%s: w0=%04X l0=%08X chk=%d st=%04X cmds=%d\r\n",
              label, (unsigned)w0, (unsigned)l0, (int)chk, (unsigned)st, g_cmd_count);
}

static LRESULT CALLBACK parent_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_COMMAND) {
        g_cmd_count++;
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}

static LRESULT CALLBACK sub_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == BM_SETSTATE) {
        WORD w = GetWindowWord(hwnd, 0);
        if (wp) {
            g_sub_down_word = w;
            w |= 0x0004;
        } else {
            g_sub_up_word = w;
            w &= (WORD)~0x0004;
        }
        SetWindowWord(hwnd, 0, w);
        return 0;
    }
    return CallWindowProcA(g_old_proc, hwnd, msg, wp, lp);
}

void __stdcall start(void) {
    WNDCLASSA wc;
    HWND parent, chk, push;
    int i;
    char *p = (char *)&wc;
    for (i = 0; i < (int)sizeof(wc); i++) p[i] = 0;

    CreateDirectoryA("C:\\BTNEXTRA", NULL);
    g_log = CreateFileA("C:\\BTNEXTRA\\BTNEXTRA.TXT", GENERIC_WRITE, 0, NULL,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (g_log == INVALID_HANDLE_VALUE) ExitProcess(1);

    write_fmt("version=%08X\r\n", GetVersion());

    wc.lpfnWndProc = parent_proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "BtnExtraParent";
    RegisterClassA(&wc);

    parent = CreateWindowExA(0, "BtnExtraParent", "P", WS_POPUP | WS_VISIBLE,
                             10, 10, 200, 200, NULL, NULL, wc.hInstance, NULL);
    chk = CreateWindowExA(0, "Button", "C", WS_CHILD | WS_VISIBLE | BS_CHECKBOX,
                          10, 10, 80, 30, parent, (HMENU)101, wc.hInstance, NULL);
    push = CreateWindowExA(0, "Button", "B", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
                           10, 50, 80, 30, parent, (HMENU)102, wc.hInstance, NULL);

    write_fmt("cbWndExtra=%d\r\n", (int)GetClassLongA(push, GCL_CBWNDEXTRA));

    log_btn("chk_init", chk);
    SendMessageA(chk, BM_SETCHECK, 1, 0);
    log_btn("chk_setcheck_1", chk);
    SetWindowWord(chk, 0, 0);
    log_btn("chk_sww_0", chk);
    SetWindowWord(chk, 0, 1);
    log_btn("chk_sww_1", chk);
    SetWindowWord(chk, 0, 0x0085);
    log_btn("chk_sww_0085", chk);

    /* 32-bit SetWindowLongA with non-zero upper 16 bits */
    SetWindowLongA(chk, 0, 0x12340005);
    log_btn("chk_swl_12340005", chk);

    /* BS_3STATE with BM_SETCHECK(2) (BST_INDETERMINATE) */
    {
        HWND tri = CreateWindowExA(0, "Button", "3", WS_CHILD | WS_VISIBLE | BS_3STATE,
                                   10, 90, 80, 30, parent, (HMENU)103, wc.hInstance, NULL);
        SendMessageA(tri, BM_SETCHECK, 2, 0);
        log_btn("tri_setcheck_2", tri);
        DestroyWindow(tri);
    }

    log_btn("push_init", push);
    SendMessageA(push, BM_SETSTATE, 1, 0);
    log_btn("push_setstate_1", push);
    SendMessageA(push, BM_SETSTATE, 0, 0);
    log_btn("push_setstate_0", push);

    SendMessageA(push, WM_SETFOCUS, 0, 0);
    log_btn("push_setfocus", push);
    SendMessageA(push, WM_KILLFOCUS, 0, 0);
    log_btn("push_killfocus", push);

    SendMessageA(push, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    log_btn("push_lbtndown", push);
    SendMessageA(push, WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
    log_btn("push_lbtnup", push);

    /* Does WM_LBUTTONUP preserve unrelated high bits (e.g. 0x0080)? */
    SetWindowWord(push, 0, 0x0080);
    SendMessageA(push, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    log_btn("push_0080_down", push);
    SendMessageA(push, WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
    log_btn("push_0080_up", push);

    /* Keyboard VK_SPACE press and release */
    SetWindowWord(push, 0, 0);
    SendMessageA(push, WM_KEYDOWN, VK_SPACE, 0);
    log_btn("push_space_down", push);
    SendMessageA(push, WM_KEYUP, VK_SPACE, 0);
    log_btn("push_space_up", push);

    /* Capture loss while pressed with 0x0080 set */
    SetWindowWord(push, 0, 0x0080);
    SendMessageA(push, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    log_btn("push_cap_down", push);
    ReleaseCapture();
    log_btn("push_cap_lost", push);

    /* Subclassed button intercepting BM_SETSTATE via SetWindowWord(hwnd, 0) */
    SetWindowWord(push, 0, 0);
    g_cmd_count = 0;
    g_sub_down_word = 0xFFFF;
    g_sub_up_word = 0xFFFF;
    g_old_proc = (WNDPROC)SetWindowLongA(push, GWL_WNDPROC, (LONG)sub_proc);
    SendMessageA(push, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    log_btn("sub_down", push);
    SendMessageA(push, WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
    log_btn("sub_up", push);
    write_fmt("sub_seen: down_w0=%04X up_w0=%04X\r\n",
              (unsigned)g_sub_down_word, (unsigned)g_sub_up_word);

    DestroyWindow(parent);
    write_str("done\r\n");
    CloseHandle(g_log);
    ExitProcess(0);
}
