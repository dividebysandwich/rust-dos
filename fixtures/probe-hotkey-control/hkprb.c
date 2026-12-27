/* HKPRB.EXE: what Windows 98 SE's hot key control (msctls_hotkey32)
   does with keys, its messages and its rules, what it tells its parent,
   and what it draws. For #3768: Command & Conquer: Tiberian Sun's
   Keyboard options dialog has one. Writes C:\HKPRB\HKPRB.TXT. Built
   without the C runtime (build.cmd).

   What it draws is read back from the screen and compared with text
   that the probe draws itself, in the control's font and the colours it
   found, so the log names the text and its place instead of holding
   pixels. */
#include <windows.h>
#include <commctrl.h>

static HANDLE log;
static HWND parent, hk, button;
static HDC dc_a, dc_b;
static DWORD *bits_a, *bits_b;
static int cw, ch;
static char line[1024];

static void put(const char *fmt, ...)
{
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *p, int n)
{
    volatile char *c = (volatile char *)p;
    while (n--)
        *c++ = 0;
}

static void pump(void)
{
    MSG m;
    int i;
    /* Twice, with a pause, so that what the first round posts arrives. */
    for (i = 0; i < 2; i++) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(50);
    }
}

static LRESULT CALLBACK parent_proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (hk && m == WM_COMMAND && (HWND)l == hk)
        put("    parent: WM_COMMAND code %04X id %d\r\n", HIWORD(w), LOWORD(w));
    else if (hk && m == WM_NOTIFY && ((NMHDR *)l)->hwndFrom == hk)
        put("    parent: WM_NOTIFY code %d\r\n", ((NMHDR *)l)->code);
    else if (hk && m >= WM_CTLCOLORMSGBOX && m <= WM_CTLCOLORSTATIC && (HWND)l == hk)
        put("    parent: %s\r\n",
            m == WM_CTLCOLOREDIT     ? "WM_CTLCOLOREDIT"
            : m == WM_CTLCOLORSTATIC ? "WM_CTLCOLORSTATIC"
                                     : "WM_CTLCOLOR other");
    else if (hk && m == WM_PARENTNOTIFY)
        put("    parent: WM_PARENTNOTIFY %04X\r\n", LOWORD(w));
    return DefWindowProcA(h, m, w, l);
}

static DWORD hot(void)
{
    return (DWORD)SendMessageA(hk, HKM_GETHOTKEY, 0, 0);
}

static LPARAM key_lparam(UINT vk, int ext, int up, int alt)
{
    UINT scan = MapVirtualKeyA(vk, 0);
    LPARAM l = 1 | (scan << 16);
    if (ext)
        l |= 1 << 24;
    if (alt)
        l |= 1 << 29;
    if (up)
        l |= 0xC0000000;
    return l;
}

/* Sends the control a key message, logs what it returned and the hot
   key after it. */
static void msg(const char *what, UINT m, UINT vk, int ext)
{
    int up = m == WM_KEYUP || m == WM_SYSKEYUP;
    int alt = m == WM_SYSKEYDOWN || m == WM_SYSKEYUP;
    LRESULT r;
    put("  send %s\r\n", what);
    r = SendMessageA(hk, m, vk, key_lparam(vk, ext, up, alt));
    put("  -> returned %d, hot key %04X\r\n", (int)r, hot());
}

/* The name of a key, as GetKeyNameTextA gives it, of the scan code the
   key has, with or without the extended bit. */
static void key_name(UINT vk, int ext, char *out, int n)
{
    LONG l = MapVirtualKeyA(vk, 0) << 16;
    if (ext)
        l |= 1 << 24;
    out[0] = 0;
    GetKeyNameTextA(l, out, n);
}

static char cand[64][96];
static int ncand;

static void add(const char *s)
{
    int i;
    for (i = 0; i < ncand; i++)
        if (!lstrcmpA(cand[i], s))
            return;
    if (ncand < 64)
        lstrcpyA(cand[ncand++], s);
}

/* The candidates for modifiers `mods` (HOTKEYF_*) and the key `vk`
   (0: none), in three orders of the modifiers and two separators. */
static void add_names(BYTE mods, UINT vk)
{
    static const UINT orders[3][3] = {{VK_CONTROL, VK_SHIFT, VK_MENU},
                                      {VK_SHIFT, VK_CONTROL, VK_MENU},
                                      {VK_MENU, VK_CONTROL, VK_SHIFT}};
    static const char *seps[2] = {" + ", "+"};
    char s[96], k[32];
    int o, p, i, ext;
    for (ext = 0; ext < 2; ext++)
        for (o = 0; o < 3; o++)
            for (p = 0; p < 2; p++) {
                s[0] = 0;
                for (i = 0; i < 3; i++) {
                    UINT v = orders[o][i];
                    BYTE f = v == VK_CONTROL ? HOTKEYF_CONTROL
                             : v == VK_SHIFT ? HOTKEYF_SHIFT
                                             : HOTKEYF_ALT;
                    if (mods & f) {
                        key_name(v, 0, k, sizeof k);
                        lstrcatA(s, k);
                        lstrcatA(s, seps[p]);
                    }
                }
                if (vk) {
                    key_name(vk, ext, k, sizeof k);
                    lstrcatA(s, k);
                }
                add(s);
            }
}

static COLORREF px(DWORD p)
{
    return RGB((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
}

static const char *sys_name(COLORREF c)
{
    if (c == GetSysColor(COLOR_WINDOW))
        return "COLOR_WINDOW";
    if (c == GetSysColor(COLOR_WINDOWTEXT))
        return "COLOR_WINDOWTEXT";
    if (c == GetSysColor(COLOR_BTNFACE))
        return "COLOR_BTNFACE";
    if (c == GetSysColor(COLOR_GRAYTEXT))
        return "COLOR_GRAYTEXT";
    if (c == GetSysColor(COLOR_BTNHIGHLIGHT))
        return "COLOR_BTNHIGHLIGHT";
    if (c == GetSysColor(COLOR_BTNSHADOW))
        return "COLOR_BTNSHADOW";
    return "other";
}

/* Draws `s` on dc_b as the control would: in `mode` 0 plain, 1 embossed
   as DrawState's DSS_DISABLED does, and counts the pixels that differ
   from the capture. */
static int differ(const char *s, int x, int y, HFONT font, COLORREF fg, COLORREF bg, int mode)
{
    HBRUSH b = CreateSolidBrush(bg);
    RECT r;
    HGDIOBJ old;
    int i, n = 0;
    SetRect(&r, 0, 0, cw, ch);
    FillRect(dc_b, &r, b);
    DeleteObject(b);
    old = SelectObject(dc_b, font);
    if (mode == 0) {
        SetBkMode(dc_b, OPAQUE);
        SetBkColor(dc_b, bg);
        SetTextColor(dc_b, fg);
        TextOutA(dc_b, x, y, s, lstrlenA(s));
    } else {
        SetBkMode(dc_b, TRANSPARENT);
        SetTextColor(dc_b, GetSysColor(COLOR_BTNHIGHLIGHT));
        TextOutA(dc_b, x + 1, y + 1, s, lstrlenA(s));
        SetTextColor(dc_b, GetSysColor(COLOR_BTNSHADOW));
        TextOutA(dc_b, x, y, s, lstrlenA(s));
    }
    SelectObject(dc_b, old);
    GdiFlush();
    for (i = 0; i < cw * ch; i++)
        if ((bits_a[i] ^ bits_b[i]) & 0xFFFFFF)
            n++;
    return n;
}

/* Reads the control back from the screen, and logs its colours, the
   text that matches it and where, and the caret. `held`: the modifiers
   the test holds, for the candidates without a key. */
static void look(const char *label, BYTE held)
{
    HDC d;
    HFONT font;
    DWORD bgp, colours[4];
    int counts[4], ncol = 0, i, j, best = 1 << 30, bx = 0, by = 0, bm = 0;
    int hidden, cx0, cx1, cy0, cy1;
    const char *bs = 0;
    COLORREF bg, fg;
    POINT caret;
    DWORD h = hot();
    UpdateWindow(hk);
    pump();
    /* Once with the caret as it is, once without it: the pixels that
       differ are the caret's, if it was on. */
    d = GetDC(hk);
    BitBlt(dc_a, 0, 0, cw, ch, d, 0, 0, SRCCOPY);
    ReleaseDC(hk, d);
    GdiFlush();
    for (i = 0; i < cw * ch; i++)
        bits_b[i] = bits_a[i];
    hidden = HideCaret(hk);
    d = GetDC(hk);
    BitBlt(dc_a, 0, 0, cw, ch, d, 0, 0, SRCCOPY);
    ReleaseDC(hk, d);
    GdiFlush();
    if (hidden)
        ShowCaret(hk);
    for (i = 0, cx0 = cw, cx1 = -1, cy0 = ch, cy1 = -1; i < cw * ch; i++)
        if ((bits_a[i] ^ bits_b[i]) & 0xFFFFFF) {
            int x = i % cw, y = i / cw;
            cx0 = x < cx0 ? x : cx0;
            cx1 = x > cx1 ? x : cx1;
            cy0 = y < cy0 ? y : cy0;
            cy1 = y > cy1 ? y : cy1;
        }
    bgp = bits_a[cw * ch - 1] & 0xFFFFFF;
    for (i = 0; i < cw * ch; i++) {
        DWORD p = bits_a[i] & 0xFFFFFF;
        if (p == bgp)
            continue;
        for (j = 0; j < ncol && colours[j] != p; j++)
            ;
        if (j == ncol) {
            if (ncol == 4)
                continue;
            colours[ncol] = p;
            counts[ncol++] = 0;
        }
        counts[j]++;
    }
    bg = px(bgp);
    put("  look %s: hot key %04X, background %06X (%s)", label, h, bg, sys_name(bg));
    for (j = 0; j < ncol; j++)
        put(", %06X (%s) x%d", px(colours[j]), sys_name(px(colours[j])), counts[j]);
    put("\r\n");
    if (cx1 >= 0)
        put("    caret drawn at %d,%d, %dx%d\r\n", cx0, cy0, cx1 - cx0 + 1, cy1 - cy0 + 1);
    fg = ncol ? px(colours[0]) : GetSysColor(COLOR_WINDOWTEXT);
    for (j = 1; j < ncol; j++)
        if (counts[j] > counts[0])
            fg = px(colours[j]);
    font = (HFONT)SendMessageA(hk, WM_GETFONT, 0, 0);
    if (!font)
        font = (HFONT)GetStockObject(SYSTEM_FONT);
    ncand = 0;
    add("None");
    add("");
    if (h)
        add_names(HIBYTE(h), LOBYTE(h));
    add_names(held, 0);
    for (i = 0; i < ncand; i++) {
        int x, y, mode;
        for (mode = 0; mode < 2; mode++)
            for (y = 0; y < 4; y++)
                for (x = 0; x < 4; x++) {
                    int n = differ(cand[i], x, y, font, fg, bg, mode);
                    if (n < best) {
                        best = n;
                        bs = cand[i];
                        bx = x;
                        by = y;
                        bm = mode;
                    }
                }
    }
    if (best == 0)
        put("    text \"%s\" at %d,%d%s\r\n", bs, bx, by, bm ? " embossed" : "");
    else
        put("    no candidate matches; nearest \"%s\" at %d,%d%s, %d pixels differ\r\n", bs, bx, by,
            bm ? " embossed" : "", best);
    if (best == 0) {
        SIZE sz;
        HGDIOBJ old = SelectObject(dc_b, font);
        GetTextExtentPoint32A(dc_b, bs, lstrlenA(bs), &sz);
        SelectObject(dc_b, old);
        GetCaretPos(&caret);
        put("    text width %d; caret at %d,%d; focus %s\r\n", sz.cx, caret.x, caret.y,
            GetFocus() == hk ? "on the control" : "elsewhere");
    }
}

/* keybd_event of `vk` (`up`: going up), then the queue emptied. */
static void press(const char *what, UINT vk, int ext, int up)
{
    DWORD f = (ext ? KEYEVENTF_EXTENDEDKEY : 0) | (up ? KEYEVENTF_KEYUP : 0);
    put("  keybd_event %s\r\n", what);
    keybd_event((BYTE)vk, (BYTE)MapVirtualKeyA(vk, 0), f, 0);
    pump();
    put("  -> hot key %04X, focus %s, GetKeyState shift %d ctrl %d alt %d\r\n", hot(),
        GetFocus() == hk ? "on the control" : "elsewhere", GetKeyState(VK_SHIFT) < 0,
        GetKeyState(VK_CONTROL) < 0, GetKeyState(VK_MENU) < 0);
}

static void set_hot(WORD v)
{
    LRESULT r;
    put("  HKM_SETHOTKEY %04X\r\n", v);
    r = SendMessageA(hk, HKM_SETHOTKEY, v, 0);
    put("  -> returned %d, hot key %04X\r\n", (int)r, hot());
}

static void rules(WORD comb, WORD mods)
{
    LRESULT r;
    put("  HKM_SETRULES %04X, %04X\r\n", comb, mods);
    r = SendMessageA(hk, HKM_SETRULES, comb, MAKELPARAM(mods, 0));
    put("  -> returned %d\r\n", (int)r);
}

/* Clears the hot key and the modifiers the control holds. */
static void clear(void)
{
    SendMessageA(hk, WM_KEYUP, VK_SHIFT, key_lparam(VK_SHIFT, 0, 1, 0));
    SendMessageA(hk, WM_KEYUP, VK_CONTROL, key_lparam(VK_CONTROL, 0, 1, 0));
    SendMessageA(hk, WM_KEYUP, VK_MENU, key_lparam(VK_MENU, 0, 1, 0));
    SendMessageA(hk, HKM_SETHOTKEY, 0, 0);
}

void start(void)
{
    WNDCLASSA wc;
    BITMAPINFO bi;
    MSG m;
    RECT r;
    BYTE ks[256], saved[256];
    LRESULT res;
    HFONT font;
    LOGFONTA lf;
    static const UINT specials[] = {VK_RETURN, VK_TAB, VK_SPACE, VK_DELETE, VK_ESCAPE, VK_BACK};
    static const char *special_names[] = {"VK_RETURN", "VK_TAB",    "VK_SPACE",
                                          "VK_DELETE", "VK_ESCAPE", "VK_BACK"};
    int i;

    CreateDirectoryA("C:\\HKPRB", 0);
    log = CreateFileA("C:\\HKPRB\\HKPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    put("hkprb: Windows %08X\r\n", GetVersion());
    InitCommonControls();

    zero(&wc, sizeof wc);
    wc.lpfnWndProc = parent_proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "HkPrbParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(WS_EX_TOPMOST, "HkPrbParent", "hkprb", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                             0, 0, 320, 200, 0, 0, wc.hInstance, 0);
    button = CreateWindowExA(0, "BUTTON", "B", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 10, 60, 60, 24,
                             parent, (HMENU)102, wc.hInstance, 0);

    put("\r\nCreate: msctls_hotkey32, WS_CHILD | WS_VISIBLE | WS_TABSTOP, id 101, 10,10 200x24\r\n");
    hk = CreateWindowExA(0, HOTKEY_CLASSA, "text", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 10, 10, 200,
                         24, parent, (HMENU)101, wc.hInstance, 0);
    put("  made %d, style %08X ex style %08X\r\n", hk != 0, GetWindowLongA(hk, GWL_STYLE),
        GetWindowLongA(hk, GWL_EXSTYLE));
    put("  class style %08X, window extra %d, background %d, cursor is IDC_ARROW %d\r\n",
        GetClassLongA(hk, GCL_STYLE), GetClassLongA(hk, GCL_CBWNDEXTRA),
        GetClassLongA(hk, GCL_HBRBACKGROUND), GetClassLongA(hk, GCL_HCURSOR) == (LONG)wc.hCursor);
    GetClientRect(hk, &r);
    GetWindowRect(hk, &r);
    put("  window %dx%d", r.right - r.left, r.bottom - r.top);
    GetClientRect(hk, &r);
    put(", client %dx%d\r\n", r.right, r.bottom);
    cw = r.right;
    ch = r.bottom;
    i = GetWindowTextA(hk, (char *)ks, sizeof ks);
    put("  window text \"%s\" (%d)\r\n", ks, i);
    font = (HFONT)SendMessageA(hk, WM_GETFONT, 0, 0);
    put("  WM_GETFONT: %s\r\n", !font                                     ? "0"
                                : font == GetStockObject(SYSTEM_FONT)     ? "SYSTEM_FONT"
                                : font == GetStockObject(DEFAULT_GUI_FONT) ? "DEFAULT_GUI_FONT"
                                                                          : "another font");
    put("  WM_GETDLGCODE: %08X\r\n", (DWORD)SendMessageA(hk, WM_GETDLGCODE, 0, 0));
    zero(&m, sizeof m);
    m.hwnd = hk;
    m.message = WM_KEYDOWN;
    m.wParam = VK_TAB;
    put("  WM_GETDLGCODE with WM_KEYDOWN VK_TAB: %08X\r\n",
        (DWORD)SendMessageA(hk, WM_GETDLGCODE, VK_TAB, (LPARAM)&m));
    put("  cursor is 0 %d, is IDC_IBEAM %d\r\n", GetClassLongA(hk, GCL_HCURSOR) == 0,
        GetClassLongA(hk, GCL_HCURSOR) == (LONG)LoadCursorA(0, IDC_IBEAM));
    put("  WM_GETTEXTLENGTH: %d\r\n", (int)SendMessageA(hk, WM_GETTEXTLENGTH, 0, 0));
    res = SendMessageA(hk, WM_SETTEXT, 0, (LPARAM) "abc");
    i = GetWindowTextA(hk, (char *)ks, sizeof ks);
    put("  WM_SETTEXT abc returned %d; window text \"%s\" (%d), WM_GETTEXTLENGTH %d\r\n",
        (int)res, ks, i, (int)SendMessageA(hk, WM_GETTEXTLENGTH, 0, 0));
    put("  HKM_GETHOTKEY: %04X\r\n", hot());
    put("  unknown message WM_USER+10: %d\r\n", (int)SendMessageA(hk, WM_USER + 10, 0, 0));

    zero(&bi, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = cw;
    bi.bmiHeader.biHeight = -ch;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    dc_a = CreateCompatibleDC(0);
    dc_b = CreateCompatibleDC(0);
    SelectObject(dc_a, CreateDIBSection(0, &bi, DIB_RGB_COLORS, (void **)&bits_a, 0, 0));
    SelectObject(dc_b, CreateDIBSection(0, &bi, DIB_RGB_COLORS, (void **)&bits_b, 0, 0));
    pump();
    look("as made, no focus", 0);

    put("\r\nFocus\r\n");
    SetForegroundWindow(parent);
    SetFocus(hk);
    pump();
    put("  foreground is the parent %d, focus on the control %d\r\n",
        GetForegroundWindow() == parent, GetFocus() == hk);
    look("focused", 0);
    SetFocus(button);
    pump();
    put("  SetFocus(button): focus on the control %d\r\n", GetFocus() == hk);
    res = SendMessageA(hk, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    SendMessageA(hk, WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
    pump();
    put("  WM_LBUTTONDOWN returned %d, focus on the control %d\r\n", (int)res, GetFocus() == hk);
    look("focused by a click", 0);

    put("\r\nKey messages sent to the control\r\n");
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    look("K", 0);
    msg("WM_KEYUP K", WM_KEYUP, 'K', 0);
    msg("WM_KEYDOWN VK_CONTROL", WM_KEYDOWN, VK_CONTROL, 0);
    look("Ctrl held", HOTKEYF_CONTROL);
    msg("WM_KEYDOWN VK_SHIFT", WM_KEYDOWN, VK_SHIFT, 0);
    look("Ctrl and Shift held", HOTKEYF_CONTROL | HOTKEYF_SHIFT);
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    look("Ctrl Shift K", HOTKEYF_CONTROL | HOTKEYF_SHIFT);
    msg("WM_KEYUP K", WM_KEYUP, 'K', 0);
    msg("WM_KEYUP VK_SHIFT", WM_KEYUP, VK_SHIFT, 0);
    msg("WM_KEYUP VK_CONTROL", WM_KEYUP, VK_CONTROL, 0);
    look("after Ctrl Shift K, all up", 0);
    msg("WM_KEYDOWN VK_SHIFT", WM_KEYDOWN, VK_SHIFT, 0);
    look("Shift held after Ctrl Shift K", HOTKEYF_SHIFT);
    msg("WM_KEYUP VK_SHIFT", WM_KEYUP, VK_SHIFT, 0);
    look("Shift up again", 0);
    msg("WM_SYSKEYDOWN VK_MENU", WM_SYSKEYDOWN, VK_MENU, 0);
    msg("WM_SYSKEYDOWN K", WM_SYSKEYDOWN, 'K', 0);
    look("Alt K", HOTKEYF_ALT);
    msg("WM_SYSKEYUP K", WM_SYSKEYUP, 'K', 0);
    msg("WM_SYSKEYUP VK_MENU", WM_SYSKEYUP, VK_MENU, 0);
    msg("WM_KEYDOWN VK_LCONTROL", WM_KEYDOWN, VK_LCONTROL, 0);
    msg("WM_KEYUP VK_LCONTROL", WM_KEYUP, VK_LCONTROL, 0);
    clear();

    put("\r\nModifiers from the thread's key state (SetKeyboardState)\r\n");
    GetKeyboardState(saved);
    for (i = 0; i < 256; i++)
        ks[i] = saved[i];
    ks[VK_CONTROL] = ks[VK_LCONTROL] = 0x80;
    SetKeyboardState(ks);
    put("  GetKeyState(VK_CONTROL) down %d\r\n", GetKeyState(VK_CONTROL) < 0);
    msg("WM_KEYDOWN J with Ctrl down in the key state only", WM_KEYDOWN, 'J', 0);
    msg("WM_KEYUP J", WM_KEYUP, 'J', 0);
    SetKeyboardState(saved);
    clear();

    put("\r\nExtended and other keys\r\n");
    msg("WM_KEYDOWN VK_INSERT extended", WM_KEYDOWN, VK_INSERT, 1);
    look("Insert extended", 0);
    msg("WM_KEYDOWN VK_INSERT not extended", WM_KEYDOWN, VK_INSERT, 0);
    look("Insert not extended", 0);
    msg("WM_KEYDOWN VK_RIGHT extended", WM_KEYDOWN, VK_RIGHT, 1);
    look("Right extended", 0);
    msg("WM_KEYDOWN VK_CONTROL", WM_KEYDOWN, VK_CONTROL, 0);
    msg("WM_KEYDOWN VK_HOME extended", WM_KEYDOWN, VK_HOME, 1);
    look("Ctrl Home extended", HOTKEYF_CONTROL);
    msg("WM_KEYUP VK_CONTROL", WM_KEYUP, VK_CONTROL, 0);
    msg("WM_KEYDOWN VK_F5", WM_KEYDOWN, VK_F5, 0);
    look("F5", 0);
    msg("WM_KEYDOWN VK_NUMPAD5", WM_KEYDOWN, VK_NUMPAD5, 0);
    look("Num 5", 0);
    msg("WM_KEYDOWN VK_OEM_PERIOD (BEh)", WM_KEYDOWN, 0xBE, 0);
    look("period", 0);
    for (i = 0; i < 6; i++) {
        msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
        put("  send WM_KEYDOWN %s\r\n", special_names[i]);
        res = SendMessageA(hk, WM_KEYDOWN, specials[i],
                           key_lparam(specials[i], specials[i] == VK_DELETE, 0, 0));
        put("  -> returned %d, hot key %04X, focus on the control %d\r\n", (int)res, hot(),
            GetFocus() == hk);
        pump();
    }
    look("after VK_BACK", 0);
    msg("WM_KEYDOWN VK_SHIFT", WM_KEYDOWN, VK_SHIFT, 0);
    msg("WM_KEYDOWN VK_SPACE", WM_KEYDOWN, VK_SPACE, 0);
    look("Shift then Space", HOTKEYF_SHIFT);
    msg("WM_KEYUP VK_SHIFT", WM_KEYUP, VK_SHIFT, 0);
    clear();
    put("  send WM_CHAR a (scan 1Eh)\r\n");
    res = SendMessageA(hk, WM_CHAR, 'a', 1 | (0x1E << 16));
    put("  -> returned %d, hot key %04X\r\n", (int)res, hot());
    put("  send WM_SYSCHAR a (scan 1Eh)\r\n");
    res = SendMessageA(hk, WM_SYSCHAR, 'a', 1 | (0x1E << 16) | (1 << 29));
    put("  -> returned %d, hot key %04X\r\n", (int)res, hot());
    clear();

    put("\r\nHKM_SETHOTKEY\r\n");
    set_hot(0x064B);
    look("set 064B", 0);
    set_hot(0x082D);
    look("set 082D", 0);
    set_hot(0x002D);
    look("set 002D", 0);
    set_hot(0xFF4B);
    look("set FF4B", 0);
    set_hot(0x0300);
    look("set 0300", 0);
    set_hot(0);
    look("set 0", 0);
    msg("WM_KEYDOWN VK_CONTROL", WM_KEYDOWN, VK_CONTROL, 0);
    set_hot(0x0141);
    look("set 0141 with Ctrl held", HOTKEYF_CONTROL);
    msg("WM_KEYUP VK_CONTROL", WM_KEYUP, VK_CONTROL, 0);
    look("Ctrl up after set 0141", 0);
    clear();

    put("\r\nHKM_SETRULES\r\n");
    rules(HKCOMB_NONE | HKCOMB_S, HOTKEYF_CONTROL | HOTKEYF_ALT);
    put("  hot key after the rules %04X\r\n", hot());
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    look("K under the rules", 0);
    msg("WM_KEYDOWN VK_SHIFT", WM_KEYDOWN, VK_SHIFT, 0);
    look("Shift held under the rules", HOTKEYF_SHIFT);
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    look("Shift K under the rules", HOTKEYF_SHIFT);
    msg("WM_KEYDOWN VK_CONTROL", WM_KEYDOWN, VK_CONTROL, 0);
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    look("Ctrl Shift K under the rules", HOTKEYF_SHIFT | HOTKEYF_CONTROL);
    msg("WM_KEYUP VK_SHIFT", WM_KEYUP, VK_SHIFT, 0);
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    msg("WM_KEYUP VK_CONTROL", WM_KEYUP, VK_CONTROL, 0);
    set_hot(0x014B);
    set_hot(0x004B);
    clear();
    rules(HKCOMB_NONE, 0);
    msg("WM_KEYDOWN K, rules HKCOMB_NONE and 0", WM_KEYDOWN, 'K', 0);
    look("K under HKCOMB_NONE, 0", 0);
    clear();
    rules(HKCOMB_C, HOTKEYF_ALT);
    msg("WM_KEYDOWN VK_CONTROL", WM_KEYDOWN, VK_CONTROL, 0);
    look("Ctrl held under HKCOMB_C, ALT", HOTKEYF_CONTROL);
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    msg("WM_KEYUP VK_CONTROL", WM_KEYUP, VK_CONTROL, 0);
    clear();
    rules(HKCOMB_A, HOTKEYF_CONTROL | HOTKEYF_EXT);
    msg("WM_SYSKEYDOWN VK_MENU", WM_SYSKEYDOWN, VK_MENU, 0);
    msg("WM_SYSKEYDOWN K", WM_SYSKEYDOWN, 'K', 0);
    msg("WM_SYSKEYUP VK_MENU", WM_SYSKEYUP, VK_MENU, 0);
    clear();
    rules(0, 0);

    put("\r\nDisabled\r\n");
    msg("WM_KEYDOWN K", WM_KEYDOWN, 'K', 0);
    EnableWindow(hk, FALSE);
    pump();
    look("disabled", 0);
    msg("WM_KEYDOWN J while disabled", WM_KEYDOWN, 'J', 0);
    msg("WM_KEYDOWN VK_SHIFT while disabled", WM_KEYDOWN, VK_SHIFT, 0);
    msg("WM_KEYUP VK_SHIFT while disabled", WM_KEYUP, VK_SHIFT, 0);
    set_hot(0x024A);
    look("set 024A while disabled", 0);
    SetFocus(button);
    res = SendMessageA(hk, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 5));
    SendMessageA(hk, WM_LBUTTONUP, 0, MAKELPARAM(5, 5));
    put("  WM_LBUTTONDOWN while disabled returned %d, focus on the control %d\r\n", (int)res,
        GetFocus() == hk);
    EnableWindow(hk, TRUE);
    pump();
    look("enabled again", 0);
    clear();

    put("\r\nFonts\r\n");
    zero(&lf, sizeof lf);
    lf.lfHeight = -16;
    lf.lfWeight = FW_BOLD;
    lstrcpyA(lf.lfFaceName, "Arial");
    font = CreateFontIndirectA(&lf);
    res = SendMessageA(hk, WM_SETFONT, (WPARAM)font, TRUE);
    put("  WM_SETFONT Arial returned %d; WM_GETFONT is it %d\r\n", (int)res,
        SendMessageA(hk, WM_GETFONT, 0, 0) == (LRESULT)font);
    set_hot(0x034B);
    look("Arial", 0);
    res = SendMessageA(hk, WM_SETFONT, (WPARAM)GetStockObject(DEFAULT_GUI_FONT), TRUE);
    set_hot(0x034B);
    look("DEFAULT_GUI_FONT", 0);
    res = SendMessageA(hk, WM_SETFONT, 0, TRUE);
    put("  WM_SETFONT 0 returned %d; WM_GETFONT %s\r\n", (int)res,
        SendMessageA(hk, WM_GETFONT, 0, 0) ? "not 0" : "0");
    look("font 0", 0);
    SendMessageA(hk, WM_SETFONT, (WPARAM)GetStockObject(DEFAULT_GUI_FONT), TRUE);
    clear();

    put("\r\nHKM_SETHOTKEY on a control without the focus\r\n");
    SetFocus(button);
    pump();
    set_hot(0x0247);
    look("set 0247 without focus", 0);
    clear();

    put("\r\nReal keys (keybd_event)\r\n");
    SetForegroundWindow(parent);
    SetFocus(hk);
    pump();
    put("  foreground is the parent %d, focus on the control %d\r\n",
        GetForegroundWindow() == parent, GetFocus() == hk);
    press("Ctrl down", VK_CONTROL, 0, 0);
    look("Ctrl held", HOTKEYF_CONTROL);
    press("Shift down", VK_SHIFT, 0, 0);
    press("K down", 'K', 0, 0);
    look("Ctrl Shift K", HOTKEYF_CONTROL | HOTKEYF_SHIFT);
    press("K up", 'K', 0, 1);
    press("Shift up", VK_SHIFT, 0, 1);
    press("Ctrl up", VK_CONTROL, 0, 1);
    look("all up", 0);
    press("Alt down", VK_MENU, 0, 0);
    press("K down", 'K', 0, 0);
    press("K up", 'K', 0, 1);
    press("Alt up", VK_MENU, 0, 1);
    look("Alt K", 0);
    SetFocus(hk);
    pump();
    press("Insert down, extended", VK_INSERT, 1, 0);
    press("Insert up, extended", VK_INSERT, 1, 1);
    look("Insert", 0);
    press("Insert down, not extended (Num 0)", VK_INSERT, 0, 0);
    press("Insert up, not extended", VK_INSERT, 0, 1);
    look("Num 0", 0);
    press("A down", 'A', 0, 0);
    press("A up", 'A', 0, 1);
    look("A", 0);
    press("F5 down", VK_F5, 0, 0);
    press("F5 up", VK_F5, 0, 1);
    press("Space down", VK_SPACE, 0, 0);
    press("Space up", VK_SPACE, 0, 1);
    look("Space", 0);

    put("\r\nGetKeyNameTextA by scan code (normal / extended)\r\n");
    for (i = 1; i < 0x59; i++) {
        char a[32], b[32];
        a[0] = b[0] = 0;
        GetKeyNameTextA(i << 16, a, sizeof a);
        GetKeyNameTextA((i << 16) | (1 << 24), b, sizeof b);
        put("  %02X: \"%s\" / \"%s\"\r\n", i, a, b);
    }

    put("\r\ndone\r\n");
    CloseHandle(log);
    DestroyWindow(parent);
    ExitProcess(0);
}
