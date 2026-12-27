/* More of where Windows 98 SE puts views of file mappings, for what
   mapv.c left open. Started without arguments it logs, in order:
   - "walk": the regions of the shared arena (80000000 to BFFFFFFF) that
     aren't free, before it maps anything;
   - "first": a one-page mapping, its view and what VirtualQuery,
     IsBadReadPtr, IsBadWritePtr, FlushViewOfFile and VirtualAlloc
     (MEM_COMMIT, PAGE_READONLY) give for the page before it; the walk
     again from 16 pages before the view, while it is mapped;
   - "holes": three one-page views, the first and third let go (unmapped
     and closed), then a one-page view and a 0x20000-byte view;
   - "create vs map": mapping A made and not viewed, then B made and
     viewed, then A viewed; then C viewed and unmapped with its handle
     still open, and D made and viewed;
   - "kinds": a small read/write view right after a read-only view
     (PAGE_READONLY, FILE_MAP_READ), a copy-on-write view (PAGE_WRITECOPY,
     FILE_MAP_COPY) and a SEC_RESERVE page-file mapping's view, and what
     lies just before each;
   - "other process": a one-page view with a marker, kept, then this
     program started again as "child ADDRESS", which logs VirtualQuery and
     IsBadReadPtr of the parent's view, its first bytes if readable, and a
     small view of its own with the page before it;
   - "after": the page before the first view again, once every view is
     gone.
   Appends to C:\MAPV\MAPV2.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[65536];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\MAPV", NULL);
    file = CreateFileA("C:\\MAPV\\MAPV2.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, NULL);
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
                     "alloc prot %lx, size %lx, state %lx, prot %lx, type %lx\r\n",
                     what, at, n, (DWORD)m.BaseAddress, (DWORD)m.AllocationBase,
                     m.AllocationProtect, m.RegionSize, m.State, m.Protect, m.Type);
}

/* The regions from `from` to `to` that aren't free. */
static void walk(DWORD from, DWORD to)
{
    DWORD at = from;
    int lines = 0;
    while (at < to && lines < 300) {
        MEMORY_BASIC_INFORMATION m;
        if (!VirtualQuery((void *)at, &m, sizeof m) || !m.RegionSize)
            break;
        if (m.State != MEM_FREE) {
            out += wsprintfA(out, "  region %08lx size %lx alloc %08lx state %lx prot %lx "
                             "type %lx\r\n", (DWORD)m.BaseAddress, m.RegionSize,
                             (DWORD)m.AllocationBase, m.State, m.Protect, m.Type);
            lines++;
            if (out - text > 60000)
                save();
        }
        at = (DWORD)m.BaseAddress + m.RegionSize;
    }
    save();
}

/* What lies just before `view`. */
static void before(BYTE *view)
{
    int bad = IsBadReadPtr(view - 2, 2);
    query("view-1", (DWORD)view - 1);
    out += wsprintfA(out, "  IsBadReadPtr(view-2, 2) = %d, IsBadWritePtr(view-2, 2) = %d\r\n",
                     bad, IsBadWritePtr(view - 2, 2));
    if (!bad)
        out += wsprintfA(out, "  bytes at view-2: %02x %02x\r\n", view[-2], view[-1]);
}

static HANDLE paged(DWORD protect, DWORD size)
{
    return CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, protect, 0, size, NULL);
}

static BYTE *view_of(const char *what, HANDLE mapping, DWORD access)
{
    BYTE *view = (BYTE *)MapViewOfFile(mapping, access, 0, 0, 0);
    out += wsprintfA(out, " %s: mapping %08lx, view %08lx (error %lu)\r\n", what,
                     (DWORD)mapping, (DWORD)view, view ? 0 : GetLastError());
    return view;
}

/* A file of one page of zeros, opened for `access`. */
static HANDLE page_file(const char *name, DWORD access)
{
    HANDLE file;
    DWORD written;
    static BYTE zeros[4096];
    file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    WriteFile(file, zeros, sizeof zeros, &written, NULL);
    CloseHandle(file);
    return CreateFileA(name, access, 0, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
}

static void child(const char *line)
{
    DWORD at = 0;
    const char *p = line;
    HANDLE mine;
    BYTE *view;
    while (*p && !(p[0] == 'd' && p[1] == ' '))
        p++;
    if (*p)
        p += 2;
    for (; *p; p++) {
        char c = *p;
        if (c >= '0' && c <= '9')
            at = at * 16 + (DWORD)(c - '0');
        else if (c >= 'a' && c <= 'f')
            at = at * 16 + (DWORD)(c - 'a' + 10);
    }
    out += wsprintfA(out, "child: parent's view %08lx\r\n", at);
    query("parent's view", at);
    if (!IsBadReadPtr((void *)at, 4))
        out += wsprintfA(out, "  IsBadReadPtr = 0, first dword %08lx\r\n", *(DWORD *)at);
    else
        out += wsprintfA(out, "  IsBadReadPtr = 1\r\n");
    mine = paged(PAGE_READWRITE, 0x4A);
    view = view_of("child's own one-page view", mine, FILE_MAP_WRITE);
    if (view)
        before(view);
    save();
}

void entry(void)
{
    const char *line = GetCommandLineA();
    const char *p;
    HANDLE m1, m2, m3, a, b, c, d, file, kept;
    BYTE *v1, *v2, *v3, *va, *vb, *vc, *vd, *first, *small;
    DWORD page;
    for (p = line; *p; p++)
        if (p[0] == 'c' && p[1] == 'h' && p[2] == 'i' && p[3] == 'l' && p[4] == 'd') {
            child(p);
            ExitProcess(0);
        }

    out += wsprintfA(out, "GetVersion %08lx\r\nwalk before any mapping:\r\n", GetVersion());
    walk(0x80000000, 0xC0000000);

    out += wsprintfA(out, "first:\r\n");
    m1 = paged(PAGE_READWRITE, 0x4A);
    first = view_of("one-page view", m1, FILE_MAP_WRITE);
    if (!first) {
        save();
        ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
        ExitProcess(0);
    }
    page = (DWORD)first - 0x1000;
    before(first);
    SetLastError(0);
    out += wsprintfA(out, "  FlushViewOfFile(page before, 0) = %d (error %lu)\r\n",
                     FlushViewOfFile((void *)page, 0), GetLastError());
    SetLastError(0);
    out += wsprintfA(out, "  VirtualAlloc(page before, 1000, MEM_COMMIT, PAGE_READONLY) = "
                     "%08lx (error %lu)\r\n",
                     (DWORD)VirtualAlloc((void *)page, 0x1000, MEM_COMMIT, PAGE_READONLY),
                     GetLastError());
    query("page before, after VirtualAlloc", page);
    out += wsprintfA(out, " walk from 16 pages before the view:\r\n");
    walk((DWORD)first - 0x10000, (DWORD)first + 0x10000);

    out += wsprintfA(out, "holes:\r\n");
    m2 = paged(PAGE_READWRITE, 0x1000);
    v2 = view_of("P1", m2, FILE_MAP_WRITE);
    m3 = paged(PAGE_READWRITE, 0x1000);
    v3 = view_of("P2", m3, FILE_MAP_WRITE);
    a = paged(PAGE_READWRITE, 0x1000);
    va = view_of("P3", a, FILE_MAP_WRITE);
    UnmapViewOfFile(v2);
    CloseHandle(m2);
    UnmapViewOfFile(va);
    CloseHandle(a);
    out += wsprintfA(out, " P1 and P3 let go\r\n");
    m2 = paged(PAGE_READWRITE, 0x1000);
    v2 = view_of("next one-page", m2, FILE_MAP_WRITE);
    if (v2)
        before(v2);
    a = paged(PAGE_READWRITE, 0x20000);
    va = view_of("next 0x20000", a, FILE_MAP_WRITE);
    if (va)
        before(va);
    UnmapViewOfFile(v2);
    CloseHandle(m2);
    UnmapViewOfFile(va);
    CloseHandle(a);
    UnmapViewOfFile(v3);
    CloseHandle(m3);
    save();

    out += wsprintfA(out, "create vs map:\r\n");
    a = paged(PAGE_READWRITE, 0x1000);
    out += wsprintfA(out, " A made, not viewed: %08lx\r\n", (DWORD)a);
    b = paged(PAGE_READWRITE, 0x1000);
    vb = view_of("B", b, FILE_MAP_WRITE);
    va = view_of("A", a, FILE_MAP_WRITE);
    c = paged(PAGE_READWRITE, 0x1000);
    vc = view_of("C", c, FILE_MAP_WRITE);
    UnmapViewOfFile(vc);
    out += wsprintfA(out, " C unmapped, handle kept\r\n");
    d = paged(PAGE_READWRITE, 0x1000);
    vd = view_of("D", d, FILE_MAP_WRITE);
    if (vd)
        before(vd);
    vc = view_of("C again", c, FILE_MAP_WRITE);
    UnmapViewOfFile(va);
    UnmapViewOfFile(vb);
    UnmapViewOfFile(vc);
    UnmapViewOfFile(vd);
    CloseHandle(a);
    CloseHandle(b);
    CloseHandle(c);
    CloseHandle(d);
    save();

    out += wsprintfA(out, "kinds:\r\n");
    file = page_file("C:\\MAPV\\RO.DAT", GENERIC_READ);
    a = CreateFileMappingA(file, NULL, PAGE_READONLY, 0, 0, NULL);
    va = view_of("read-only", a, FILE_MAP_READ);
    b = paged(PAGE_READWRITE, 0x4A);
    small = view_of(" small after it", b, FILE_MAP_WRITE);
    if (small)
        before(small);
    UnmapViewOfFile(small);
    CloseHandle(b);
    UnmapViewOfFile(va);
    CloseHandle(a);
    CloseHandle(file);
    file = page_file("C:\\MAPV\\WC.DAT", GENERIC_READ | GENERIC_WRITE);
    a = CreateFileMappingA(file, NULL, PAGE_WRITECOPY, 0, 0, NULL);
    va = view_of("copy-on-write", a, FILE_MAP_COPY);
    b = paged(PAGE_READWRITE, 0x4A);
    small = view_of(" small after it", b, FILE_MAP_WRITE);
    if (small)
        before(small);
    UnmapViewOfFile(small);
    CloseHandle(b);
    UnmapViewOfFile(va);
    CloseHandle(a);
    CloseHandle(file);
    a = paged(PAGE_READWRITE | SEC_RESERVE, 0x1000);
    va = view_of("SEC_RESERVE", a, FILE_MAP_WRITE);
    b = paged(PAGE_READWRITE, 0x4A);
    small = view_of(" small after it", b, FILE_MAP_WRITE);
    if (small)
        before(small);
    UnmapViewOfFile(small);
    CloseHandle(b);
    UnmapViewOfFile(va);
    CloseHandle(a);
    save();

    out += wsprintfA(out, "other process:\r\n");
    kept = paged(PAGE_READWRITE, 0x1000);
    v1 = view_of("parent's view", kept, FILE_MAP_WRITE);
    if (v1) {
        STARTUPINFOA si;
        PROCESS_INFORMATION pi;
        char name[MAX_PATH], cmd[MAX_PATH + 32];
        *(DWORD *)v1 = 0x12345678;
        save();
        GetModuleFileNameA(NULL, name, sizeof name);
        wsprintfA(cmd, "%s child %08lx", name, (DWORD)v1);
        ZeroMemory(&si, sizeof si);
        si.cb = sizeof si;
        if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 60000);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        } else {
            out += wsprintfA(out, " CreateProcessA failed %lu\r\n", GetLastError());
        }
        UnmapViewOfFile(v1);
    }
    CloseHandle(kept);

    out += wsprintfA(out, "after:\r\n");
    UnmapViewOfFile(first);
    CloseHandle(m1);
    query("page before the first view", page);
    out += wsprintfA(out, "  IsBadReadPtr = %d\r\n", IsBadReadPtr((void *)page, 1));
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
