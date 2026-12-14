/* Clean-room check of Program Manager's visible group items for legacy
 * installers. Run on a private Windows 98 SE disk. The shortcuts point
 * to this probe, which writes a marker when opened through one. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <ddeml.h>

static HCONV conversation;
static HANDLE log_file;
static HWND folder, view, list;

static void put(const char *fmt, ...)
{
    char line[256];
    DWORD written;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log_file, line, n, &written, 0);
    FlushFileBuffers(log_file);
}

static HDDEDATA CALLBACK callback(UINT type, UINT format, HCONV conv,
    HSZ a, HSZ b, HDDEDATA data, ULONG_PTR one, ULONG_PTR two)
{
    return 0;
}

static void settle(void)
{
    DWORD end = GetTickCount() + 5200;
    MSG msg;
    while ((LONG)(end - GetTickCount()) > 0) {
        if (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        } else {
            Sleep(50);
        }
    }
}

static BOOL CALLBACK child(HWND h, LPARAM unused)
{
    char cls[64], parent[64];
    GetClassNameA(h, cls, sizeof cls);
    GetClassNameA(GetParent(h), parent, sizeof parent);
    if (!lstrcmpiA(cls, "SysListView32")) {
        list = h;
        put("  %s -> %s visible=%d count=%d\r\n", parent, cls,
            IsWindowVisible(h), (int)SendMessageA(h, LVM_GETITEMCOUNT, 0, 0));
    }
    return TRUE;
}

static void show(const char *cmd)
{
    HDDEDATA ok = DdeClientTransaction((LPBYTE)cmd, lstrlenA(cmd) + 1,
        conversation, 0, 0, XTYP_EXECUTE, 5000, 0);
    settle();
    folder = FindWindowA("CabinetWClass", "Demo Group");
    view = folder ? FindWindowExA(folder, 0, "SHELLDLL_DefView", 0) : 0;
    list = 0;
    if (folder) EnumChildWindows(folder, child, 0);
    put("%s ok=%d folder=%d view=%d list=%d count=%d\r\n", cmd, !!ok,
        !!folder, !!view, !!list,
        list ? (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0) : -1);
}

static void activate(void)
{
    RECT r;
    POINT p;
    GetClientRect(list, &r);
    put("visible=%d viewStyle=%08X listStyle=%08X images=%d\r\n",
        IsWindowVisible(list), GetWindowLongA(view, GWL_STYLE),
        GetWindowLongA(list, GWL_STYLE),
        !!SendMessageA(list, LVM_GETIMAGELIST, LVSIL_NORMAL, 0));
    SetForegroundWindow(folder);
    settle();
    p.x = 35;
    p.y = 20;
    ClientToScreen(list, &p);
    SetCursorPos(p.x, p.y);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    settle();
    put("double click opened probe=%d\r\n",
        GetFileAttributesA("C:\\GROUP\\OPEN.TXT") != INVALID_FILE_ATTRIBUTES);
}

void start(void)
{
    DWORD id = 0;
    HSZ service;
    const char *s = GetCommandLineA();
    while (*s && *s != '/') ++s;
    if (!lstrcmpiA(s, "/item")) {
        CloseHandle(CreateFileA("C:\\GROUP\\OPEN.TXT", GENERIC_WRITE, 0,
            0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0));
        ExitProcess(0);
    }
    log_file = CreateFileA("C:\\GROUP\\GROUP.TXT", GENERIC_WRITE,
        FILE_SHARE_READ, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    settle();
    DdeInitializeA(&id, callback, APPCMD_CLIENTONLY, 0);
    service = DdeCreateStringHandleA(id, "PROGMAN", CP_WINANSI);
    conversation = DdeConnect(id, service, service, 0);
    show("[CreateGroup(Demo Group)]");
    show("[AddItem(C:\\GROUP\\GROUP.EXE /item,First)]");
    if (list) activate();
    show("[AddItem(C:\\GROUP\\GROUP.EXE /item,Second)]");
    if (list) {
        DeleteFileA("C:\\GROUP\\OPEN.TXT");
        SetForegroundWindow(folder);
        SendMessageA(list, WM_KEYDOWN, VK_HOME, 0);
        SendMessageA(list, WM_KEYDOWN, VK_RETURN, 0);
        settle();
        put("Enter opened first=%d\r\n",
            GetFileAttributesA("C:\\GROUP\\OPEN.TXT") != INVALID_FILE_ATTRIBUTES);
        SetWindowPos(folder, 0, 0, 0, 230, 220, SWP_NOMOVE | SWP_NOZORDER);
        settle();
    }
    show("[AddItem(C:\\GROUP\\GROUP.EXE,Third)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE,Fourth)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE,Fifth)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE,Sixth)]");
    put("six items vertical scroll=%d\r\n",
        !!(GetWindowLongA(list, GWL_STYLE) & WS_VSCROLL));
    show("[DeleteItem(Third)][DeleteItem(Fourth)]"
         "[DeleteItem(Fifth)][DeleteItem(Sixth)]");
    show("[DeleteItem(First)]");
    show("[ReplaceItem(Second)]");
    put("empty vertical scroll=%d\r\n",
        !!(GetWindowLongA(list, GWL_STYLE) & WS_VSCROLL));
    show("[AddItem(C:\\GROUP\\GROUP.EXE /item,Second)]");
    if (folder) PostMessageA(folder, WM_CLOSE, 0, 0);
    settle();
    show("[ShowGroup(Demo Group,1)]");
    show("[DeleteGroup(Demo Group)][CreateGroup(Demo Group)]");
    {
        char cmd[] = "[DeleteGroup(Demo Group)]";
        DdeClientTransaction((LPBYTE)cmd, sizeof cmd, conversation,
            0, 0, XTYP_EXECUTE, 5000, 0);
    }
    put("immediate recreation in separate request:\r\n");
    show("[CreateGroup(Demo Group)]");
    show("[DeleteGroup(Demo Group)]");
    show("[CreateGroup(Demo Group)][DeleteGroup(Demo Group)]");
    DdeDisconnect(conversation);
    DdeFreeStringHandle(id, service);
    DdeUninitialize(id);
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
