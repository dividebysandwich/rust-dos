/* What Windows 98 SE's VirtualAlloc does with each protection: the result
   and last error of a commit of two pages with it, then VirtualQuery of
   the block, and VirtualProtect's old protection of its first page. Also
   VirtualQuery after VirtualProtect with PAGE_EXECUTE. Writes
   C:\VALLOC\VALLOC.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[8192];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\VALLOC", NULL);
    file = CreateFileA("C:\\VALLOC\\VALLOC.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static void query(const char *what, DWORD at)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD n = VirtualQuery((void *)at, &m, sizeof m);
    out += wsprintfA(out, "%s %08lx: VirtualQuery = %lu, base %08lx, alloc %08lx, "
                     "alloc prot %lx, size %lx, state %lx, prot %lx, type %lx; "
                     "IsBadReadPtr %d\r\n",
                     what, at, n, (DWORD)m.BaseAddress, (DWORD)m.AllocationBase,
                     m.AllocationProtect, m.RegionSize, m.State, m.Protect, m.Type,
                     IsBadReadPtr((void *)at, 1));
    save();
}

void entry(void)
{
    static const DWORD protections[] = {
        PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, PAGE_EXECUTE,
        PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY};
    char name[64];
    DWORD i, old;
    void *p;
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    for (i = 0; i < sizeof protections / sizeof protections[0]; i++) {
        DWORD prot = protections[i];
        SetLastError(0);
        p = VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, prot);
        out += wsprintfA(out, "commit %02lx: %s, error %lu\r\n", prot,
                         p ? "ok" : "failed", GetLastError());
        if (p) {
            wsprintfA(name, "  %02lx", prot);
            query(name, (DWORD)p);
            DWORD r;
            old = 0xDEADBEEF;
            r = (DWORD)VirtualProtect(p, 0x1000, PAGE_READWRITE, &old);
            out += wsprintfA(out, "  VirtualProtect(4) = %lx, old %lx\r\n", r, old);
            query(name, (DWORD)p);
            VirtualFree(p, 0, MEM_RELEASE);
        }
        /* Reserved with it, then committed read-write. */
        SetLastError(0);
        p = VirtualAlloc(NULL, 0x2000, MEM_RESERVE, prot);
        out += wsprintfA(out, "reserve %02lx: %s, error %lu\r\n", prot,
                         p ? "ok" : "failed", GetLastError());
        if (p) {
            VirtualAlloc(p, 0x1000, MEM_COMMIT, PAGE_READWRITE);
            wsprintfA(name, "  %02lx then 04", prot);
            query(name, (DWORD)p);
            VirtualFree(p, 0, MEM_RELEASE);
        }
    }
    p = VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    out += wsprintfA(out, "VirtualProtect(10) = %lx\r\n",
                     (DWORD)VirtualProtect(p, 0x1000, PAGE_EXECUTE, &old));
    query("after PAGE_EXECUTE", (DWORD)p);
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
