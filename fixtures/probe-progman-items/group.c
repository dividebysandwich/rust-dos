/* Clean-room check of Program Manager's visible group items for legacy
 * installers. Run on a private Windows 98 SE disk. The shortcuts point
 * to this probe, which writes a marker when opened through one. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <ddeml.h>
#include <shellapi.h>

static HCONV conversation;
static HANDLE log_file;
static HWND folder, view, list;
/* A Win98 shared mapping for the control's public LVM_GETITEM calls.
 * Only our disposable shortcuts are queried. */
struct Query {
    LVITEMA item;
    char title[48];
    RECT rect;
};
static struct Query *query;
#define FIRST "C:\\GROUP\\ONE.TXT"
#define SECOND "C:\\GROUP\\TWO.TXT"

static void put(const char *fmt, ...)
{
    char line[512];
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
    char cls[64];
    GetClassNameA(h, cls, sizeof cls);
    if (!lstrcmpiA(cls, "SysListView32")) list = h;
    return TRUE;
}

static void state(const char *when)
{
    folder = FindWindowA("CabinetWClass", "Demo Group");
    view = folder ? FindWindowExA(folder, 0, "SHELLDLL_DefView", 0) : 0;
    list = 0;
    if (folder) EnumChildWindows(folder, child, 0);
    put("%s folder=%d visible=%d count=%d focus=%d selected=%d nsel=%d\r\n",
        when, !!folder, list && IsWindowVisible(list),
        list ? (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0) : -1,
        list ? (int)SendMessageA(list, LVM_GETNEXTITEM, -1, LVNI_FOCUSED) : -1,
        list ? (int)SendMessageA(list, LVM_GETNEXTITEM, -1, LVNI_SELECTED) : -1,
        list ? (int)SendMessageA(list, LVM_GETSELECTEDCOUNT, 0, 0) : -1);
}

static void show(const char *cmd)
{
    HDDEDATA ok = DdeClientTransaction((LPBYTE)cmd, lstrlenA(cmd) + 1,
        conversation, 0, 0, XTYP_EXECUTE, 5000, 0);
    put("%s ok=%d\r\n", cmd, !!ok);
    state("return");
    settle();
    state("settled");
}

static void bounds(const char *name, HWND h)
{
    RECT r;
    POINT p;
    GetClientRect(h, &r);
    p.x = p.y = 0;
    ClientToScreen(h, &p);
    ScreenToClient(GetParent(h), &p);
    put("%s style=%08X origin=%d,%d size=%dx%d\r\n", name,
        GetWindowLongA(h, GWL_STYLE), p.x, p.y, r.right, r.bottom);
}

static void layout(void)
{
    char cls[64];
    RECT r;
    HWND host = GetParent(list);
    HIMAGELIST images = (HIMAGELIST)SendMessageA(list, LVM_GETIMAGELIST,
        LVSIL_NORMAL, 0);
    int w = 0, h = 0;
    if (images && ImageList_GetIconSize(images, &w, &h))
        put("normal images=%dx%d\r\n", w, h);
    GetClassNameA(host, cls, sizeof cls);
    GetClientRect(folder, &r);
    put("client=%dx%d viewParent=%d hostInView=%d hostIsATL=%d images=%d\r\n",
        r.right, r.bottom, GetParent(view) == folder, IsChild(view, host),
        !lstrcmpiA(cls, "ATL Shell Embedding"),
        !!SendMessageA(list, LVM_GETIMAGELIST, LVSIL_NORMAL, 0));
    bounds("view", view);
    bounds("host", host);
    bounds("list", list);
}

static int marker(const char *path)
{
    HANDLE f = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0,
        OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, 0);
    int size;
    if (f == INVALID_HANDLE_VALUE) return GetLastError() == 2 ? 0 : -1;
    size = GetFileSize(f, 0);
    CloseHandle(f);
    return size;
}

static void counts(const char *when)
{
    put("%s first=%d second=%d\r\n", when, marker(FIRST), marker(SECOND));
}

static int icon(int i, POINT *p)
{
    RECT *r = &query->rect;
    r->left = LVIR_ICON;
    if (!SendMessageA(list, LVM_GETITEMRECT, i, (LPARAM)r)) return 0;
    p->x = (r->left + r->right) / 2;
    p->y = (r->top + r->bottom) / 2;
    return 1;
}

static void inspect(void)
{
    int i, count = (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0);
    HDC dc = GetDC(list);
    SHFILEINFOA info;
    int bare = SHGetFileInfoA("C:\\GROUP\\BARE.EXE", 0, &info, sizeof info,
        SHGFI_SYSICONINDEX | SHGFI_LARGEICON) ? info.iIcon : -1;
    for (i = 0; i < count; ++i) {
        POINT p;
        COLORREF color;
        RECT *r = &query->rect;
        query->item.mask = LVIF_TEXT | LVIF_IMAGE;
        query->item.iItem = i;
        query->item.pszText = query->title;
        query->item.cchTextMax = sizeof query->title;
        if (!SendMessageA(list, LVM_GETITEMA, 0, (LPARAM)&query->item)
            || !icon(i, &p)) {
            put("query failed item=%d\r\n", i);
            continue;
        }
        put("icon origin=%d,%d\r\n", r->left, r->top);
        color = GetPixel(dc, p.x, p.y);
        if (!lstrcmpA(query->title, "Third")) {
            int x, y, painted = 0;
            COLORREF bg = GetPixel(dc, 0, 0);
            for (x = p.x - 12; x < p.x + 12; ++x)
                for (y = p.y - 12; y < p.y + 12; ++y)
                    if (GetPixel(dc, x, y) != bg) ++painted;
            put("bare fallback painted=%d matchesShell=%d\r\n", painted > 0,
                bare >= 0 && query->item.iImage == bare);
        }
        put("item=%d first=%d second=%d third=%d rect=%dx%d red=%d green=%d\r\n",
            i, !lstrcmpA(query->title, "First"),
            !lstrcmpA(query->title, "Second"), !lstrcmpA(query->title, "Third"),
            r->right - r->left, r->bottom - r->top,
            color == RGB(255,0,0), color == RGB(0,255,0));
    }
    ReleaseDC(list, dc);
}

static void click(int item)
{
    POINT p;
    RECT r;
    int i;
    SetForegroundWindow(folder);
    settle();
    if (item < 0) {
        GetClientRect(list, &r);
        p.x = r.right - 12;
        p.y = r.bottom - 12;
    } else if (!icon(item, &p)) {
        put("no hit point\r\n");
        return;
    }
    ClientToScreen(list, &p);
    SetCursorPos(p.x, p.y);
    for (i = 0; i < 2; ++i) {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }
    settle();
    counts(item < 0 ? "empty double-click" : "double-click item 1");
    state("after click");
}

void start(void)
{
    DWORD id = 0;
    HSZ service;
    const char *s = GetCommandLineA();
    while (*s && *s != '/') ++s;
    if (!lstrcmpiA(s, "/one") || !lstrcmpiA(s, "/two")) {
        DWORD n;
        HANDLE f = CreateFileA(!lstrcmpiA(s, "/one") ? FIRST : SECOND,
            GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_ALWAYS, 0, 0);
        SetFilePointer(f, 0, 0, FILE_END);
        WriteFile(f, "X", 1, &n, 0);
        CloseHandle(f);
        ExitProcess(0);
    }
    query = MapViewOfFile(CreateFileMappingA(INVALID_HANDLE_VALUE, 0,
        PAGE_READWRITE, 0, sizeof *query, "GroupProbeItems"),
        FILE_MAP_WRITE, 0, 0, sizeof *query);
    if (!query) ExitProcess(1);
    log_file = CreateFileA("C:\\GROUP\\GROUP.TXT", GENERIC_WRITE,
        FILE_SHARE_READ, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    settle();
    DdeInitializeA(&id, callback, APPCMD_CLIENTONLY, 0);
    service = DdeCreateStringHandleA(id, "PROGMAN", CP_WINANSI);
    conversation = DdeConnect(id, service, service, 0);
    counts("initial");
    show("[CreateGroup(Demo Group)]");
    show("[AddItem(C:\\GROUP\\GROUP.EXE /one,First)]");
    show("[AddItem(C:\\GROUP\\GROUP.EXE /two,Second,C:\\GROUP\\GROUP.EXE,1)]");
    if (list) {
        layout();
        inspect();
        click(-1);
        click(1);
    }
    show("[AddItem(C:\\GROUP\\GROUP.EXE /one,Spare)]");
    show("[AddItem(C:\\GROUP\\BARE.EXE /one,Third)]");
    if (list) inspect();
    show("[ShowGroup(Demo Group,1)]");
    show("[CreateGroup(Other Group)][AddItem(C:\\GROUP\\GROUP.EXE /one,Other)]");
    show("[DeleteGroup(Other Group)]");
    show("[CreateGroup(Demo Group)]");
    show("[ReplaceItem(Third)]");
    show("[DeleteItem(Spare)]");
    show("[DeleteItem(First)]");
    if (list) {
        SetForegroundWindow(folder);
        SendMessageA(list, WM_KEYDOWN, VK_RETURN, 0);
        settle();
        counts("Enter");
        SetWindowPos(folder, 0, 0, 0, 512, 461, SWP_NOMOVE | SWP_NOZORDER);
        settle();
        layout();
        SetWindowPos(folder, 0, 0, 0, 230, 220, SWP_NOMOVE | SWP_NOZORDER);
        settle();
        layout();
    }
    show("[AddItem(C:\\GROUP\\GROUP.EXE /one,First)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE /one,Third)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE /one,Fourth)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE /one,Fifth)]"
         "[AddItem(C:\\GROUP\\GROUP.EXE /one,Sixth)]");
    if (list) {
        query->item.mask = LVIF_TEXT;
        query->item.iItem = 0;
        query->item.pszText = query->title;
        query->item.cchTextMax = sizeof query->title;
        put("survivor at 0=%d\r\n",
            SendMessageA(list, LVM_GETITEMA, 0, (LPARAM)&query->item)
            && !lstrcmpA(query->title, "Second"));
    }
    put("six items vertical scroll=%d\r\n",
        !!(GetWindowLongA(list, GWL_STYLE) & WS_VSCROLL));
    show("[DeleteItem(Third)][DeleteItem(Fourth)]"
         "[DeleteItem(Fifth)][DeleteItem(Sixth)]");
    show("[DeleteItem(First)]");
    show("[ReplaceItem(Second)]");
    put("empty vertical scroll=%d\r\n",
        !!(GetWindowLongA(list, GWL_STYLE) & WS_VSCROLL));
    show("[AddItem(C:\\GROUP\\GROUP.EXE /two,Second)]");
    if (folder) PostMessageA(folder, WM_CLOSE, 0, 0);
    settle();
    show("[ShowGroup(Demo Group,1)]");
    show("[DeleteGroup(Demo Group)][CreateGroup(Demo Group)]");
    {
        char cmd[] = "[DeleteGroup(Demo Group)]";
        HDDEDATA ok = DdeClientTransaction((LPBYTE)cmd, sizeof cmd, conversation,
            0, 0, XTYP_EXECUTE, 5000, 0);
        put("separate DeleteGroup ok=%d\r\n", !!ok);
    }
    put("immediate recreation in separate request:\r\n");
    show("[CreateGroup(Demo Group)]");
    show("[DeleteGroup(Demo Group)]");
    show("[CreateGroup(Demo Group)][DeleteGroup(Demo Group)]");
    {
        char cls[64];
        HWND top = GetForegroundWindow();
        GetClassNameA(top, cls, sizeof cls);
        put("foreground dialog=%d\r\n",
            IsWindowVisible(top) && !lstrcmpA(cls, "#32770"));
    }
    DdeDisconnect(conversation);
    DdeFreeStringHandle(id, service);
    DdeUninitialize(id);
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
