/* The page that Windows 98 SE puts before a process's first small view
   (mapv2.c), and what was left open after it. Started without arguments
   it logs, in order:
   - "steps": the arena's regions that aren't free (80000000 to
     BFFFFFFF), walked at the start, after a write to the log, after a
     CreateFileMappingA that fails, after one that works (one page,
     paged, not viewed), and after its view; each walk after the first
     logs only the regions that came (+) and went (-);
   - "last error": FlushViewOfFile and VirtualAlloc(MEM_COMMIT) with the
     last error set to DEAD before each, read in its own statement, on
     the page before the view, on a free arena address, on a private
     page, on a view's old address and on a view;
   - "commit": VirtualAlloc(MEM_COMMIT) with PAGE_READONLY, then
     PAGE_NOACCESS, on the page before the view, on a one-page view, on
     a committed SEC_RESERVE view and on a private page, each followed
     by VirtualQuery, IsBadReadPtr and IsBadWritePtr;
   - "fit": 40 one-page views; two neighbours let go low and one page
     higher up, then one page viewed: the lowest or the smallest hole;
   - "Ex": a one-page view let go, then MapViewOfFileEx of another one-
     page mapping at that address;
   - "child": this program started as "child", which walks at its start,
     after a CreateFileMappingA and after its view, logs to the same
     file, and writes the address of the page before its
     view to C:\MAPV\CHILDP.TXT; after it exits, VirtualQuery of that
     page and a walk;
   - "unmap": UnmapViewOfFile on the page before the first view, and
     VirtualQuery after it and after every view is gone.
   Appends to C:\MAPV\MAPV3.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[65536];
static char *out = text;
static const char *log_name = "C:\\MAPV\\MAPV3.TXT";

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\MAPV", NULL);
    file = CreateFileA(log_name, GENERIC_WRITE, 0, NULL, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL,
                       NULL);
    if (file != INVALID_HANDLE_VALUE) {
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
    out = text;
}

static void query(const char *what, DWORD at)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD n = VirtualQuery((void *)at, &m, sizeof m);
    out += wsprintfA(out, "  %s %08lx: VirtualQuery = %lu, base %08lx, alloc %08lx, "
                     "alloc prot %lx, size %lx, state %lx, prot %lx, type %lx; "
                     "IsBadReadPtr %d, IsBadWritePtr %d\r\n",
                     what, at, n, (DWORD)m.BaseAddress, (DWORD)m.AllocationBase,
                     m.AllocationProtect, m.RegionSize, m.State, m.Protect, m.Type,
                     IsBadReadPtr((void *)at, 1), IsBadWritePtr((void *)at, 1));
}

#define MAX_REGIONS 400
static DWORD seen[MAX_REGIONS][3];
static int seen_count;
static DWORD now[MAX_REGIONS][3];

static int same(DWORD *x, DWORD *y)
{
    return x[0] == y[0] && x[1] == y[1] && x[2] == y[2];
}

static void line(char sign, DWORD *r)
{
    out += wsprintfA(out, "  %c %08lx size %lx alloc %08lx %s\r\n", sign, r[0], r[1],
                     r[2] & ~1u, r[2] & 1 ? "committed" : "reserved");
    if (out - text > 60000)
        save();
}

static void walk(const char *when)
{
    int count = 0, i, j;
    DWORD at = 0x80000000;
    while (at < 0xC0000000 && count < MAX_REGIONS) {
        MEMORY_BASIC_INFORMATION m;
        if (!VirtualQuery((void *)at, &m, sizeof m) || !m.RegionSize)
            break;
        if (m.State != MEM_FREE) {
            now[count][0] = (DWORD)m.BaseAddress;
            now[count][1] = m.RegionSize;
            now[count][2] = (DWORD)m.AllocationBase | (m.State == MEM_COMMIT ? 1 : 0);
            count++;
        }
        at = (DWORD)m.BaseAddress + m.RegionSize;
    }
    out += wsprintfA(out, " walk %s: %d regions\r\n", when, count);
    for (i = 0; i < count; i++) {
        for (j = 0; j < seen_count && !same(seen[j], now[i]); j++)
            ;
        if (j == seen_count)
            line('+', now[i]);
    }
    for (j = 0; j < seen_count; j++) {
        for (i = 0; i < count && !same(seen[j], now[i]); i++)
            ;
        if (i == count)
            line('-', seen[j]);
    }
    for (i = 0; i < count; i++) {
        seen[i][0] = now[i][0];
        seen[i][1] = now[i][1];
        seen[i][2] = now[i][2];
    }
    seen_count = count;
}

static HANDLE paged(DWORD protect, DWORD size)
{
    return CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, protect, 0, size, NULL);
}

static BYTE *view_of(const char *what, HANDLE mapping)
{
    BYTE *view = (BYTE *)MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, 0);
    if (what)
        out += wsprintfA(out, " %s: mapping %08lx, view %08lx\r\n", what, (DWORD)mapping,
                         (DWORD)view);
    return view;
}

static void flush(const char *what, DWORD at)
{
    BOOL r;
    DWORD e;
    SetLastError(0xDEAD);
    r = FlushViewOfFile((void *)at, 0);
    e = GetLastError();
    out += wsprintfA(out, "  FlushViewOfFile(%s %08lx) = %d, last error %lx\r\n", what, at, r,
                     e);
}

static void commit(const char *what, DWORD at, DWORD protect)
{
    void *r;
    DWORD e;
    SetLastError(0xDEAD);
    r = VirtualAlloc((void *)at, 0x1000, MEM_COMMIT, protect);
    e = GetLastError();
    out += wsprintfA(out, "  VirtualAlloc(%s %08lx, MEM_COMMIT, %lx) = %08lx, last error "
                     "%lx\r\n", what, at, protect, (DWORD)r, e);
    query("   after", at);
}

static void child(void)
{
    HANDLE m;
    BYTE *view;
    DWORD page;
    out += wsprintfA(out, "child:\r\n");
    walk("at the child's start");
    m = paged(PAGE_READWRITE, 0x4A);
    walk("after the child's CreateFileMappingA");
    view = view_of("child's view", m);
    walk("after the child's view");
    page = view ? (DWORD)view - 0x1000 : 0;
    if (view)
        query("child's page before", page);
    save();
    log_name = "C:\\MAPV\\CHILDP.TXT";
    out += wsprintfA(out, "%08lx", page);
    save();
}

static DWORD read_child_page(void)
{
    char buf[16];
    DWORD got = 0, at = 0, i;
    HANDLE file = CreateFileA("C:\\MAPV\\CHILDP.TXT", GENERIC_READ, 0, NULL, OPEN_EXISTING,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 0;
    ReadFile(file, buf, 8, &got, NULL);
    CloseHandle(file);
    for (i = 0; i < got; i++) {
        char c = buf[i];
        at = at * 16 + (DWORD)(c >= 'a' ? c - 'a' + 10 : c - '0');
    }
    return at;
}

void entry(void)
{
    const char *p;
    HANDLE m1, bad, r, a, maps[40];
    BYTE *first, *v, *views[40], *rv;
    DWORD page, priv, gone, child_page, e;
    BOOL ok;
    int i, low = -1, high = -1;
    for (p = GetCommandLineA(); *p; p++)
        if (p[0] == 'c' && p[1] == 'h' && p[2] == 'i' && p[3] == 'l' && p[4] == 'd') {
            child();
            ExitProcess(0);
        }

    out += wsprintfA(out, "GetVersion %08lx\r\nsteps:\r\n", GetVersion());
    walk("at the start");
    save();
    walk("after a write to the log");
    SetLastError(0xDEAD);
    bad = CreateFileMappingA((HANDLE)0x1234, NULL, PAGE_READWRITE, 0, 0x1000, NULL);
    e = GetLastError();
    out += wsprintfA(out, " CreateFileMappingA(bad handle) = %08lx, last error %lx\r\n",
                     (DWORD)bad, e);
    walk("after the failed CreateFileMappingA");
    m1 = paged(PAGE_READWRITE, 0x4A);
    out += wsprintfA(out, " CreateFileMappingA(one page) = %08lx\r\n", (DWORD)m1);
    walk("after CreateFileMappingA");
    first = view_of("first view", m1);
    walk("after MapViewOfFile");
    save();
    if (!first) {
        ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
        ExitProcess(0);
    }
    page = (DWORD)first - 0x1000;
    query("page before", page);

    out += wsprintfA(out, "last error:\r\n");
    priv = (DWORD)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    a = paged(PAGE_READWRITE, 0x1000);
    v = view_of("a view let go", a);
    gone = (DWORD)v;
    UnmapViewOfFile(v);
    CloseHandle(a);
    flush("page before", page);
    flush("free arena", 0xBE000000);
    flush("private", priv);
    flush("old view", gone);
    flush("view", (DWORD)first);
    commit("free arena", 0xBE000000, PAGE_READWRITE);
    save();

    out += wsprintfA(out, "commit:\r\n");
    a = paged(PAGE_READWRITE, 0x1000);
    v = view_of("one-page view", a);
    r = paged(PAGE_READWRITE | SEC_RESERVE, 0x1000);
    rv = view_of("SEC_RESERVE view", r);
    commit("SEC_RESERVE view, first commit", (DWORD)rv, PAGE_READWRITE);
    commit("page before", page, PAGE_READONLY);
    commit("page before", page, PAGE_NOACCESS);
    commit("one-page view", (DWORD)v, PAGE_READONLY);
    commit("one-page view", (DWORD)v, PAGE_NOACCESS);
    commit("SEC_RESERVE view", (DWORD)rv, PAGE_READONLY);
    commit("SEC_RESERVE view", (DWORD)rv, PAGE_NOACCESS);
    commit("private", priv, PAGE_READONLY);
    commit("private", priv, PAGE_NOACCESS);
    UnmapViewOfFile(v);
    CloseHandle(a);
    UnmapViewOfFile(rv);
    CloseHandle(r);
    save();

    out += wsprintfA(out, "fit:\r\n");
    for (i = 0; i < 40; i++) {
        maps[i] = paged(PAGE_READWRITE, 0x1000);
        views[i] = view_of(NULL, maps[i]);
    }
    for (i = 1; i + 3 < 40 && low < 0; i++)
        if (views[i] == views[i - 1] + 0x1000 && views[i + 1] == views[i] + 0x1000 &&
            views[i + 2] == views[i] + 0x2000)
            low = i;
    for (i = low + 5; low >= 0 && i + 1 < 40 && high < 0; i++)
        if (views[i] == views[i - 1] + 0x1000 && views[i + 1] == views[i] + 0x1000)
            high = i;
    out += wsprintfA(out, " views %08lx to %08lx, two-page hole at %d, one-page at %d\r\n",
                     (DWORD)views[0], (DWORD)views[39], low, high);
    if (low >= 0 && high >= 0) {
        UnmapViewOfFile(views[low]);
        CloseHandle(maps[low]);
        UnmapViewOfFile(views[low + 1]);
        CloseHandle(maps[low + 1]);
        UnmapViewOfFile(views[high]);
        CloseHandle(maps[high]);
        out += wsprintfA(out, " let go %08lx and %08lx, and %08lx\r\n", (DWORD)views[low],
                         (DWORD)views[low + 1], (DWORD)views[high]);
        maps[low] = paged(PAGE_READWRITE, 0x1000);
        views[low] = view_of("one page", maps[low]);
        maps[low + 1] = maps[high] = NULL;
        views[low + 1] = views[high] = NULL;
    }
    for (i = 0; i < 40; i++)
        if (views[i]) {
            UnmapViewOfFile(views[i]);
            CloseHandle(maps[i]);
        }
    save();

    out += wsprintfA(out, "Ex:\r\n");
    a = paged(PAGE_READWRITE, 0x1000);
    v = view_of("one page", a);
    gone = (DWORD)v;
    UnmapViewOfFile(v);
    CloseHandle(a);
    a = paged(PAGE_READWRITE, 0x1000);
    SetLastError(0xDEAD);
    v = (BYTE *)MapViewOfFileEx(a, FILE_MAP_WRITE, 0, 0, 0, (void *)gone);
    e = GetLastError();
    out += wsprintfA(out, " MapViewOfFileEx(at %08lx) = %08lx, last error %lx\r\n", gone,
                     (DWORD)v, e);
    if (v)
        UnmapViewOfFile(v);
    CloseHandle(a);
    save();

    out += wsprintfA(out, "child:\r\n");
    {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char name[MAX_PATH], cmd[MAX_PATH + 32];
        GetModuleFileNameA(NULL, name, sizeof name);
        wsprintfA(cmd, "%s child", name);
        ZeroMemory(&si, sizeof si);
        si.cb = sizeof si;
        walk("before the child");
        save();
        if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 60000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        } else {
            out += wsprintfA(out, " CreateProcessA failed %lu\r\n", GetLastError());
        }
    }
    child_page = read_child_page();
    out += wsprintfA(out, " the child has exited; the page before its view was %08lx\r\n",
                     child_page);
    if (child_page)
        query("child's page", child_page);
    walk("after the child");
    save();

    out += wsprintfA(out, "unmap:\r\n");
    SetLastError(0xDEAD);
    ok = UnmapViewOfFile((void *)page);
    e = GetLastError();
    out += wsprintfA(out, " UnmapViewOfFile(page before) = %d, last error %lx\r\n", ok, e);
    query("page before", page);
    UnmapViewOfFile(first);
    CloseHandle(m1);
    query("page before, every view gone", page);
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
