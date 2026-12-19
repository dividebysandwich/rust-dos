// Build and run as for wnetuser.c, with PTR.EXE and PTR.TXT.
// Columns: case, return code, last error, size, first output byte
// (0 empty, 1 untouched, 2 other). Never write account data.
#include <windows.h>
#include <stdio.h>
#include <string.h>

static void check(char *tag, char *resource, char *buf, DWORD *size)
{
    FILE *f;
    DWORD rc, error;
    SetLastError(4242);
    rc = WNetGetUserA(resource, buf, size);
    error = GetLastError();
    f = fopen("C:\\PTR.TXT", "a");
    fprintf(f, "%s %lu %lu %lu %d\n", tag, rc, error, *size,
            !*buf ? 0 : *buf == '#' ? 1 : 2);
    fclose(f);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR cmd, int show)
{
    DWORD old, n = 128;
    DWORD *ro = VirtualAlloc(NULL, 4096, MEM_COMMIT, PAGE_READWRITE);
    char *bad = VirtualAlloc(NULL, 4096, MEM_COMMIT, PAGE_NOACCESS);
    char *edge = VirtualAlloc(NULL, 8192, MEM_COMMIT, PAGE_READWRITE);
    char buf[128];
    FILE *f;
    if (!ro || !bad || !edge) return 1;
    if (!VirtualProtect(edge + 4096, 4096, PAGE_NOACCESS, &old)) return 4;
    *ro = n;
    ro[1] = 2;
    memset(ro + 2, '#', 128);
    if (!VirtualProtect(ro, 4096, PAGE_READONLY, &old)) return 2;
    if (!IsBadWritePtr(ro, 4) || !IsBadReadPtr(bad, 1)) return 3;
    memset(buf, '#', sizeof(buf));
    check("local-ro-size", NULL, buf, ro);
    memset(buf, '#', sizeof(buf));
    check("named-ro-size", "C:", buf, ro);
    check("local-ro-buffer", NULL, (char *)(ro + 2), &n);
    check("named-ro-buffer", "C:", (char *)(ro + 2), &n);
    memset(buf, '#', sizeof(buf));
    check("short-ro-size", NULL, buf, ro + 1);
    memset(buf, '#', sizeof(buf));
    check("unreadable-resource", bad, buf, &n);
    memset(edge + 4088, '#', 8);
    check("local-edge", NULL, edge + 4088, &n);
    memset(edge + 4088, '#', 8);
    check("named-edge", "C:", edge + 4088, &n);
    memset(edge + 4088, '#', 8);
    check("split-buffer", NULL, edge + 4094, &n);
    f = fopen("C:\\PTR.TXT", "a");
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
