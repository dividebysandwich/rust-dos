/* GMHPRB.EXE: what Windows 98 SE's GetModuleHandleA leaves in ECX and
   EDX, and what the structure EDX points to holds, described by what it
   equals rather than by its bytes, which are the system's memory.
   Battle Isle: The Andosia War's protection reads [EDX+8], and when it
   is FFFFFFFFh, takes [EDX+4] and subtracts 8400h from the dword at 50h
   there. Writes GMHPRB.TXT next to itself. Built without the C runtime
   (build.cmd). */
#include <windows.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static int same(const BYTE *a, const BYTE *b, int n)
{
    while (n--)
        if (*a++ != *b++)
            return 0;
    return 1;
}

static int same_text(const char *a, const char *b)
{
    if (IsBadReadPtr(a, 1))
        return -1;
    return lstrcmpiA(a, b) == 0;
}

static const char *base_name(const char *path)
{
    const char *p = path, *b = path;
    for (; *p; p++)
        if (*p == '\\')
            b = p + 1;
    return b;
}

static DWORD r_eax, r_ecx, r_edx, r_err;

static void call(const char *name)
{
    __asm {
        mov ecx, 0CCCCCCCCh
        mov edx, 0DDDDDDDDh
        push name
        call dword ptr GetModuleHandleA
        mov r_eax, eax
        mov r_ecx, ecx
        mov r_edx, edx
    }
    r_err = GetLastError();
}

static void probe(const char *name)
{
    char path[MAX_PATH];
    const DWORD *imte;
    const BYTE *base, *nt;
    SetLastError(0x1234);
    call(name);
    put("GetModuleHandleA(%s): eax=%08X error %d ecx %s edx %s\r\n",
        name ? name : "NULL", r_eax, r_err,
        r_ecx & 0x80000000 ? "above 2 GB" : "below 2 GB",
        r_edx & 0x80000000 ? "above 2 GB" : "below 2 GB");
    if (!r_eax || !(r_edx & 0x80000000) || IsBadReadPtr((void *)r_edx, 0x40))
        return;
    imte = (const DWORD *)r_edx;
    base = (const BYTE *)r_eax;
    nt = base + ((IMAGE_DOS_HEADER *)base)->e_lfanew;
    GetModuleFileNameA((HMODULE)base, path, sizeof path);
    put("  +00 %s, +08 %08X\r\n", imte[0] ? "not 0" : "0", imte[2]);
    put("  +04 points at a copy of the NT headers: %s (at %s the image)\r\n",
        IsBadReadPtr((void *)imte[1], 0xF8) ? "unreadable"
        : same((const BYTE *)imte[1], nt, 0xF8) ? "yes" : "no",
        imte[1] == (DWORD)nt ? "" : "not");
    put("  +0C the file's path: %d, +10 its name: %d, "
        "+14 %d (path's length %d), +16 %d (name's %d)\r\n",
        same_text((const char *)imte[3], path),
        same_text((const char *)imte[4], base_name(path)),
        (int)((const WORD *)imte)[10], lstrlenA(path),
        (int)((const WORD *)imte)[11], lstrlenA(base_name(path)));
    put("  +24 %s the module's base\r\n",
        imte[9] == (DWORD)base ? "is" : "isn't");
    /* The same structure again for the same module? */
    {
        DWORD first = r_edx;
        call(name);
        put("  a second call: edx %s\r\n", r_edx == first ? "the same" : "another");
    }
}

void start(void)
{
    char path[MAX_PATH];
    int n = GetModuleFileNameA(0, path, sizeof path);
    while (n > 0 && path[n - 1] != '\\')
        n--;
    lstrcpyA(path + n, "GMHPRB.TXT");
    log = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);

    probe(0);
    probe("KERNEL32");
    probe("KERNEL32.DLL");
    probe("USER32");
    probe("GMHPRB.EXE");
    probe("NOSUCH.DLL");
    LoadLibraryA("WINMM.DLL");
    probe("WINMM");

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
