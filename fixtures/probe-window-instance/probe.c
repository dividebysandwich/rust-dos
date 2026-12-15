#include <windows.h>

static HANDLE file;
static HINSTANCE exe;
static const char *test;

static int instance(HWND w) {
    HINSTANCE h = (HINSTANCE)GetWindowLongA(w, GWL_HINSTANCE);
    return h == exe ? 1 : h ? 2 : 0;
}

static void check(HWND parent, HWND child) {
    char line[120];
    DWORD wrote;
    HBITMAP image = (HBITMAP)SendMessageA(child, STM_GETIMAGE, IMAGE_BITMAP, 0);
    BITMAP bm;
    int width = GetObjectA(image, sizeof bm, &bm) ? bm.bmWidth : 0;
    int n = wsprintfA(line, "%s parent=%d child=%d width=%d\r\n", test,
                      instance(parent), instance(child), width);
    WriteFile(file, line, n, &wrote, NULL);
}

static INT_PTR CALLBACK dialog(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_INITDIALOG) {
        check(w, GetDlgItem(w, 200));
        if (lp) EndDialog(w, 1);
        return TRUE;
    }
    return FALSE;
}

static int parents;
static HWND message_parent;
static int listed(HWND p, HWND w) {
    HWND h = GetWindow(p, GW_CHILD);
    int i;
    for (i = 0; i < 512 && h; i++) {
        if (h == w) return 1;
        h = GetWindow(h, GW_HWNDNEXT);
    }
    return h ? -1 : 0;
}

static int kind(HWND h) {
    return h == NULL ? 0 : h == HWND_MESSAGE ? 1 :
           h == GetDesktopWindow() ? 2 : h == (HWND)0xfffd ? 3 : 4;
}

static LRESULT CALLBACK observe(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_NCCREATE || msg == WM_CREATE) {
        CREATESTRUCTA *cs = (CREATESTRUCTA *)lp;
        char line[120];
        DWORD wrote;
        int n = wsprintfA(line, "%s %s stored=%d struct=%d\r\n", test,
                          msg == WM_NCCREATE ? "nc" : "create", instance(w),
                          cs->hInstance == exe ? 1 : cs->hInstance ? 2 : 0);
        WriteFile(file, line, n, &wrote, NULL);
        if (parents) {
            n = wsprintfA(line, "%s given=%d\r\n", test, kind(cs->hwndParent));
            WriteFile(file, line, n, &wrote, NULL);
        }
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static HHOOK hook;
static HINSTANCE other;

static int module(HINSTANCE h) {
    return h == exe ? 1 : h == other ? 2 : h ? 3 : 0;
}

static void record(const char *event, int a, int b) {
    char line[120];
    DWORD wrote;
    int n = wsprintfA(line, "%s %s %d %d\r\n", test, event, a, b);
    WriteFile(file, line, n, &wrote, NULL);
}

static LRESULT CALLBACK on_create(int code, WPARAM wp, LPARAM lp) {
    if (code == HCBT_CREATEWND) {
        CREATESTRUCTA *cs = ((CBT_CREATEWNDA *)lp)->lpcs;
        record("cbt", instance((HWND)wp), module(cs->hInstance));
    }
    return CallNextHookEx(hook, code, wp, lp);
}

static LRESULT CALLBACK mdi(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_NCCREATE || msg == WM_CREATE) {
        CREATESTRUCTA *cs = (CREATESTRUCTA *)lp;
        MDICREATESTRUCTA *mcs = cs->lpCreateParams;
        record("mdi-window", instance(w), module((HINSTANCE)GetClassLongA(w, GCL_HMODULE)));
        record(msg == WM_NCCREATE ? "mdi-nc" : "mdi-create",
               module(cs->hInstance), mcs ? module(mcs->hOwner) : -1);
    }
    return DefMDIChildProcA(w, msg, wp, lp);
}

static void shadow(const char *name, ATOM atom, HINSTANCE h) {
    HWND w;
    SetLastError(12345);
    w = CreateWindowA(name, "", WS_POPUP, 0, 0, 20, 20, NULL, NULL, h, NULL);
    if (!w) record("name-failed", 0, GetLastError());
    else record("name", instance(w), module((HINSTANCE)GetClassLongA(w, GCL_HMODULE)));
    DestroyWindow(w);
    SetLastError(12345);
    w = CreateWindowA(MAKEINTATOM(atom), "", WS_POPUP, 0, 0, 20, 20,
                      NULL, NULL, h, NULL);
    if (!w) record("atom-failed", 0, GetLastError());
    else record("atom", instance(w), module((HINSTANCE)GetClassLongA(w, GCL_HMODULE)));
    DestroyWindow(w);
}

static void more(void) {
    WNDCLASSA wc = {0};
    CLIENTCREATESTRUCT client = {NULL, 1000};
    HWND frame, area, child;
    int i;
    ATOM a, b, foreign;
    MDICREATESTRUCTA request = {0};
    other = GetModuleHandleA("GDI32");
    wc.hInstance = exe;
    wc.lpfnWndProc = mdi;
    wc.lpszClassName = "MdiProbe";
    RegisterClassA(&wc);
    frame = CreateWindowA("Static", "", WS_OVERLAPPEDWINDOW, 0, 0, 200, 150,
                          NULL, NULL, exe, NULL);
    area = CreateWindowA("MDICLIENT", "", WS_CHILD, 0, 0, 200, 150,
                         frame, NULL, exe, &client);
    for (i = 0; i < 2; i++) {
        HINSTANCE h = i ? exe : NULL;
        test = i ? "hook exe" : "hook null";
        hook = SetWindowsHookExA(WH_CBT, on_create, NULL, GetCurrentThreadId());
        child = CreateWindowExA(0, "Observe", "", WS_CHILD, 0, 0, 10, 10,
                                frame, NULL, h, NULL);
        UnhookWindowsHookEx(hook);
        DestroyWindow(child);
        test = i ? "mdi exe" : "mdi null";
        child = CreateMDIWindowA("MdiProbe", "", WS_CHILD, 0, 0, 60, 50,
                                 area, h, 0);
        DestroyWindow(child);
        test = i ? "message exe" : "message null";
        request.szClass = "MdiProbe";
        request.szTitle = "";
        request.hOwner = h;
        request.cx = 60;
        request.cy = 50;
        request.style = WS_CHILD;
        child = (HWND)SendMessageA(area, WM_MDICREATE, 0, (LPARAM)&request);
        DestroyWindow(child);
    }
    DestroyWindow(frame);

    wc.hInstance = other;
    wc.lpfnWndProc = observe;
    wc.lpszClassName = "OtherOnly";
    foreign = RegisterClassA(&wc);
    frame = CreateWindowA("Static", "", WS_POPUP, 0, 0, 80, 80,
                          NULL, NULL, other, NULL);
    test = "other";
    record("parent", module((HINSTANCE)GetWindowLongA(frame, GWL_HINSTANCE)),
           !!foreign);
    for (i = 0; i < 3; i++) {
        HINSTANCE h = i == 2 ? other : i ? exe : NULL;
        test = i == 2 ? "child other" : i ? "child exe" : "child null";
        SetLastError(12345);
        child = CreateWindowA("Observe", "", WS_CHILD, 0, 0, 20, 20,
                              frame, NULL, h, NULL);
        if (!child) record("parent-failed", 0, GetLastError());
        else record("parent-test", instance(child),
               module((HINSTANCE)GetClassLongA(child, GCL_HMODULE)));
        DestroyWindow(child);
        test = i == 2 ? "foreign other" : i ? "foreign exe" : "foreign null";
        if (foreign) shadow("OtherOnly", foreign, h);
    }
    DestroyWindow(frame);
    test = "unknown";
    SetLastError(12345);
    child = CreateWindowA("NoSuchClass", "", WS_POPUP, 0, 0, 20, 20,
                          NULL, NULL, NULL, NULL);
    record("class", !!child, GetLastError());
    wc.hInstance = exe;
    wc.lpfnWndProc = DefWindowProcA;
    wc.lpszClassName = "Static";
    a = RegisterClassA(&wc);
    wc.hInstance = other;
    wc.lpszClassName = "TwoModules";
    b = RegisterClassA(&wc);
    wc.hInstance = exe;
    test = "local";
    record("registered", !!a, !!b && !!RegisterClassA(&wc));
    for (i = 0; i < 3; i++) {
        HINSTANCE h = i == 2 ? other : i ? exe : NULL;
        test = i == 2 ? "static other" : i ? "static exe" : "static null";
        if (a) shadow("Static", a, h);
        test = i == 2 ? "two other" : i ? "two exe" : "two null";
        if (b) shadow("TwoModules", b, h);
    }
}

static WNDCLASSA wc;
void entry(void) {
    DWORD wrote;
    HWND w, c;
    int i;
    const char *name = MAKEINTRESOURCEA(110);
    const DLGTEMPLATE *tmpl;
    exe = GetModuleHandleA(NULL);
    tmpl = LockResource(LoadResource(exe, FindResourceA(exe, name, RT_DIALOG)));
    file = CreateFileA("C:\\DTEST\\OUT.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    wc.lpfnWndProc = observe;
    wc.hInstance = exe;
    wc.lpszClassName = "Observe";
    RegisterClassA(&wc);
    for (i = 0; i < 2; i++) {
        HINSTANCE h = i ? exe : NULL;
        test = i ? "popup exe" : "popup null";
        w = CreateWindowExA(0, "Observe", "", WS_POPUP, 0, 0, 30, 30,
                            NULL, NULL, h, NULL);
        test = i ? "custom child exe" : "custom child null";
        c = CreateWindowExA(0, "Observe", "", WS_CHILD, 0, 0, 20, 20,
                            w, NULL, h, NULL);
        DestroyWindow(w);
        test = i ? "modal exe" : "modal null";
        DialogBoxParamA(h, name, NULL, dialog, 1);
        test = i ? "modal indirect exe" : "modal indirect null";
        DialogBoxIndirectParamA(h, tmpl, NULL, dialog, 1);
        test = i ? "modeless exe" : "modeless null";
        w = CreateDialogParamA(h, name, NULL, dialog, 0);
        DestroyWindow(w);
        test = i ? "modeless indirect exe" : "modeless indirect null";
        w = CreateDialogIndirectParamA(h, tmpl, NULL, dialog, 0);
        DestroyWindow(w);
        test = i ? "child exe" : "child null";
        w = CreateWindowA("Static", "", WS_POPUP, 0, 0, 30, 30,
                          NULL, NULL, exe, NULL);
        c = CreateWindowA("Static", "#101", WS_CHILD | SS_BITMAP,
                          0, 0, 20, 20, w, NULL, h, NULL);
        check(w, c);
        DestroyWindow(w);
    }
    w = CreateWindowA("Static", "", WS_POPUP, 0, 0, 30, 30,
                      NULL, NULL, exe, NULL);
    hook = SetWindowsHookExA(WH_CBT, on_create, NULL, GetCurrentThreadId());
    for (i = 0; i < 10; i++) {
        HMENU menu = i == 1 ? CreateMenu() : i == 0 ? NULL : (HMENU)1;
        DWORD style = i == 3 ? WS_CHILD : i == 4 ? WS_POPUP :
                      WS_BORDER | WS_VSCROLL | LBS_NOTIFY;
        test = i == 0 ? "no menu" : i == 1 ? "valid menu" :
               i == 2 ? "invalid menu" : i == 3 ? "child id" :
               i == 4 ? "invalid popup" : "invalid exe";
        if (i >= 6) {
            menu = i == 6 ? (HMENU)w : i == 7 ? (HMENU)42 :
                   i == 8 ? (HMENU)1 : CreateMenu();
            style = WS_POPUP | (i == 8 ? WS_CHILD : 0);
            test = i == 6 ? "window as menu" : i == 7 ? "bad number" :
                   i == 8 ? "popup child" : "valid custom";
        }
        SetLastError(12345);
        c = CreateWindowA(i >= 6 ? "Observe" : "ListBox", "", style,
                          0, 0, 100, 100,
                          i == 3 ? w : NULL, menu, i == 5 ? exe : NULL, NULL);
        record("created/error", !!c, GetLastError());
        if (c) {
            record("instance", instance(c), 0);
            DestroyWindow(c);
        }
    }
    parents = 1;
    for (i = 0; i < 12; i++) {
        HWND parent = i >= 10 ? HWND_MESSAGE : i >= 8 ? (HWND)0xfffd :
                      i >= 6 ? GetDesktopWindow() :
                      i & 1 ? HWND_MESSAGE : (HWND)0xdeadbeef;
        HMENU menu = i >= 2 && i != 6 && i != 8 && i < 10 ? (HMENU)1 : NULL;
        DWORD style = i == 10 ? 0 : i == 11 ? WS_POPUP | WS_CHILD :
                      i >= 4 && i != 6 && i != 8 ? WS_CHILD : WS_POPUP;
        test = i == 10 ? "overlapped" : i == 11 ? "both" :
               i == 8 ? "short popup" : i == 9 ? "short child" :
               i == 6 ? "desktop popup" : i == 7 ? "desktop child" :
               i == 0 ? "bad parent" : i == 1 ? "message parent" :
               i == 2 ? "bad parent menu" : i == 3 ? "message parent menu" :
               i == 4 ? "bad parent child" : "message parent child";
        SetLastError(12345);
        c = CreateWindowA("Observe", "", style, 0, 0, 100, 100,
                          parent, menu, NULL, NULL);
        record("created/error", !!c, GetLastError());
        if (c) {
            HWND p = GetParent(c);
            if (p && p != GetDesktopWindow()) {
                char class_name[80];
                class_name[0] = 0;
                GetClassNameA(p, class_name, sizeof class_name);
                if (!message_parent) message_parent = p;
                record("same/real", p == message_parent, IsChild(p, c) != 0);
                record("style", GetWindowLongA(p, GWL_STYLE), kind(GetParent(p)));
                record("message/listed", lstrcmpiA(class_name, "Message") == 0,
                       listed(GetDesktopWindow(), p));
            }
            record("listed", listed(GetDesktopWindow(), c),
                   message_parent ? listed(message_parent, c) : -1);
            record("parent/owner", kind(p), kind(GetWindow(c, GW_OWNER)));
            record("valid/child", !!IsWindow(GetParent(c)), !!IsChild(parent, c));
            record("desktop/child", IsChild(GetDesktopWindow(), c) != 0,
                   !!(GetWindowLongA(c, GWL_STYLE) & WS_CHILD));
            DestroyWindow(c);
        }
    }
    record("survives", IsWindow(message_parent) != 0, 0);
    parents = 0;
    UnhookWindowsHookEx(hook);
    DestroyWindow(w);
    more();
    WriteFile(file, "done\r\n", 6, &wrote, NULL);
    CloseHandle(file);
    ExitProcess(0);
}
