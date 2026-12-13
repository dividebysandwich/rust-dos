/* What Windows 98 SE's VirtualProtect returns in EAX, and what it writes
   to *lpflOldProtect, for pages of VirtualAlloc and of the program's own
   image. Writes C:\VPROT\VPROT.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[8192];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\VPROT", NULL);
    file = CreateFileA("C:\\VPROT\\VPROT.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static void one(const char *what, void *p, DWORD size, DWORD prot)
{
    DWORD old = 0xDEADBEEF;
    BOOL r;
    SetLastError(0);
    r = VirtualProtect(p, size, prot, &old);
    out += wsprintfA(out, "%s: VirtualProtect(%08lx, %lx, %lx) = %lx, old %lx, error %lu\r\n",
                     what, (DWORD)p, size, prot, (DWORD)r, old, GetLastError());
    save();
}

static void code(void) {}

static void query(const char *what, void *p)
{
    MEMORY_BASIC_INFORMATION m;
    DWORD n;
    n = VirtualQuery(p, &m, sizeof m);
    out += wsprintfA(out, "%s: VirtualQuery(%08lx) = %lu, base %08lx, alloc %08lx, "
                     "alloc prot %lx, size %lx, state %lx, prot %lx, type %lx\r\n",
                     what, (DWORD)p, n, (DWORD)m.BaseAddress, (DWORD)m.AllocationBase,
                     m.AllocationProtect, m.RegionSize, m.State, m.Protect, m.Type);
    save();
}

void entry(void)
{
    BYTE *v = VirtualAlloc(NULL, 0x3000, MEM_COMMIT, PAGE_READWRITE);
    BYTE *img = (BYTE *)GetModuleHandleA(NULL);
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    one("alloc", v, 0x40, PAGE_READWRITE);
    one("alloc", v, 0x40, PAGE_READONLY);
    one("alloc", v, 0x40, PAGE_EXECUTE_READWRITE);
    one("alloc", v, 0x40, PAGE_EXECUTE_READ);
    one("alloc", v, 0x40, PAGE_NOACCESS);
    one("alloc", v, 0x2000, PAGE_READWRITE);
    one("alloc", v + 0x10, 0x10, PAGE_EXECUTE_READWRITE);
    one("code", (void *)code, 0x40, PAGE_EXECUTE_READWRITE);
    one("code", (void *)code, 0x40, PAGE_READWRITE);
    one("code", (void *)code, 0x40, PAGE_EXECUTE_READ);
    one("header", img, 0x40, PAGE_READWRITE);
    one("header", img, 0x40, PAGE_READONLY);
    one("alloc", v, 0x40, PAGE_EXECUTE);
    one("alloc", v, 0x40, PAGE_WRITECOPY);
    one("alloc", v, 0x40, PAGE_EXECUTE_WRITECOPY);
    one("alloc", v, 0x40, PAGE_READWRITE | PAGE_GUARD);
    one("alloc", v, 0x40, PAGE_READWRITE | PAGE_NOCACHE);
    one("alloc", v, 0x40, PAGE_EXECUTE_READWRITE);
    query("alloc", v);
    one("alloc", v, 0x40, PAGE_EXECUTE_READ);
    query("alloc", v);
    one("alloc", v, 0x40, PAGE_READWRITE);
    query("alloc", v);
    query("code", (void *)code);
    one("code", (void *)code, 0x40, PAGE_EXECUTE_READWRITE);
    query("code", (void *)code);
    query("header", img);
    one("bad", (void *)0x7FFF0000, 0x40, PAGE_READWRITE);
    one("badflag", v, 0x40, 0x12345);
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
