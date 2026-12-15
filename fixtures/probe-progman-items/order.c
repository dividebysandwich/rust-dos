/* Additional Win98 SE samples for group ordering and Web View bounds.
 * Reuse the same DDE, list and logging helpers. */
#define start group_start
#include "group.c"
#undef start

static int title_id(const char *text)
{
    static const char *names[] = {
        "First", "Second", "Third", "Fourth", "Fifth", "Sixth"
    };
    int i;
    for (i = 0; i < 6; ++i)
        if (!lstrcmpiA(text, names[i])) return i + 1;
    return 0;
}

static void order(void)
{
    WIN32_FIND_DATAA data;
    HANDLE files;
    int i;
    put("list:");
    for (i = 0; i < 6; ++i) {
        query->item.mask = LVIF_TEXT;
        query->item.iItem = i;
        query->item.pszText = query->title;
        query->item.cchTextMax = sizeof query->title;
        put(" %d", SendMessageA(list, LVM_GETITEMA, 0,
            (LPARAM)&query->item) ? title_id(query->title) : 0);
    }
    put(" directory:");
    files = FindFirstFileA(
        "C:\\WINDOWS\\Start Menu\\Programs\\Demo Group\\*.lnk", &data);
    if (files != INVALID_HANDLE_VALUE) {
        do {
            int n = lstrlenA(data.cFileName);
            if (n > 4) data.cFileName[n - 4] = 0;
            put(" %d", title_id(data.cFileName));
        } while (FindNextFileA(files, &data));
        FindClose(files);
    }
    put("\r\n");
}

static int resize(int width, int height)
{
    RECT r;
    POINT p;
    HWND host = GetParent(list);
    SetWindowPos(folder, 0, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER);
    Sleep(800);
    GetClientRect(view, &r);
    p.x = p.y = 0;
    ClientToScreen(host, &p);
    ScreenToClient(view, &p);
    put("view=%dx%d host origin=%d,%d\r\n", r.right, r.bottom, p.x, p.y);
    return p.x > 2;
}

/* Run on a fresh disk without any resizing. */
static void focus(void)
{
    show("[DeleteItem(First)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Third)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,First)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Fourth)]");
    if (list) order();
    show("[DeleteItem(Third)][AddItem(C:\\GROUP\\ORDER.EXE,Third)]");
    if (list) order();
    show("[DeleteItem(First)][DeleteItem(Fifth)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]");
    if (list) order();
    show("[DeleteGroup(Demo Group)]");
    show("[CreateGroup(Demo Group)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Second)]");
    show("[DeleteItem(First)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fourth)]");
    if (list) order();
    show("[DeleteItem(Sixth)][DeleteItem(Fourth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fourth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]");
    if (list) order();
}

/* Vary just the number of additions to one unfocused survivor. */
static void batch(void)
{
    show("[DeleteItem(First)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]");
    show("[DeleteItem(Sixth)][DeleteItem(Third)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]");
    show("[DeleteItem(Sixth)][DeleteItem(Third)][DeleteItem(First)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]");
    show("[DeleteGroup(Demo Group)]");
    show("[CreateGroup(Demo Group)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fourth)]");
}

void start(void)
{
    DWORD id = 0;
    HSZ service;
    int low, high, mid, step;
    query = MapViewOfFile(CreateFileMappingA(INVALID_HANDLE_VALUE, 0,
        PAGE_READWRITE, 0, sizeof *query, "GroupProbeItems"),
        FILE_MAP_WRITE, 0, 0, sizeof *query);
    if (!query) ExitProcess(1);
    log_file = CreateFileA("C:\\GROUP\\ORDER.TXT", GENERIC_WRITE,
        FILE_SHARE_READ, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    settle();
    DdeInitializeA(&id, callback, APPCMD_CLIENTONLY, 0);
    service = DdeCreateStringHandleA(id, "PROGMAN", CP_WINANSI);
    conversation = DdeConnect(id, service, service, 0);
    show("[CreateGroup(Demo Group)]");
#ifdef FOUR
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]");
#else
    show("[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Second)]");
#ifdef BATCH
    batch();
#elif defined(FOCUS)
    focus();
#else
    if (list) {
        resize(512, 220);
        layout();
        resize(230, 461);
        layout();
        low = 170;
        high = 512;
        for (step = 0; step < 10 && high - low > 1; ++step) {
            mid = (low + high) / 2;
            if (resize(mid, 461)) high = mid;
            else low = mid;
        }
        resize(low, 461);
        resize(high, 461);
        resize(512, 461);
    }
    show("[DeleteItem(First)]");
    show("[AddItem(C:\\GROUP\\ORDER.EXE,Sixth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Third)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,First)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fifth)]"
         "[AddItem(C:\\GROUP\\ORDER.EXE,Fourth)]");
    if (list) order();
    if (folder) PostMessageA(folder, WM_CLOSE, 0, 0);
    settle();
    show("[ShowGroup(Demo Group,1)]");
    if (list) order();
#endif
#endif
    show("[DeleteGroup(Demo Group)]");
    DdeDisconnect(conversation);
    DdeFreeStringHandle(id, service);
    DdeUninitialize(id);
    put("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
