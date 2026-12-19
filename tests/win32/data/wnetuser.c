// Open Watcom wcl386 -bt=nt -l=nt_win wnetuser.c mpr.lib
// Windows 98 SE without networking in 86Box. Use tools/guest_probe.py
// --kind windows --put wnetuser.exe=C:\USR.EXE --run C:\USR.EXE
// --log C:\USR.TXT --done done --out wnetuser.txt with --image.
// Inputs are the resource, capacity and null flags (1 buffer, 2 size).
// Outputs are the return value, last error, size, bytes touched, empty
// string and whether the result is a terminated prefix of GetUserNameA.
// The reference Mprexe faults for a named resource with no size pointer,
// so test that invalid pointer only on local lookups.
#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static char user[256];
static void check(char *resource, DWORD size, int flags)
{
    unsigned char buf[256];
    DWORD n = size, rc, err;
    int i, changed = 0;
    memset(buf, 0xcc, sizeof(buf));
    SetLastError(4242);
    rc = WNetGetUserA(resource, flags & 1 ? NULL : (char *)buf,
                      flags & 2 ? NULL : &n);
    err = GetLastError();
    for (i = 0; i < sizeof(buf); ++i)
        if (buf[i] != 0xcc) changed = i + 1;
    out = fopen("C:\\USR.TXT", "a");
    fprintf(out, "%s %lu %d: %lu %lu %lu %d %d %d\n",
            !resource ? "(null)" : *resource ? resource : "(empty)",
            size, flags, rc, err, n,
            changed, buf[0] == 0, changed && !buf[changed - 1] &&
            !memcmp(user, buf, changed - 1));
    fclose(out);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR cmd, int show)
{
    DWORD n = sizeof(user);
    char *names[] = { NULL, "", "C:", "X:", "LPT1", "abc", "\\\\srv\\share" };
    int i;
    out = fopen("C:\\USR.TXT", "w");
    fclose(out);
    GetUserNameA(user, &n);
    for (i = 0; i < 7; ++i) {
        check(names[i], 128, 0);
        check(names[i], strlen(user) + 1, 0);
        check(names[i], strlen(user), 0);
        check(names[i], 2, 0);
        check(names[i], 1, 0);
        check(names[i], 0, 0);
    }
    for (i = 0; i < 7; ++i) {
        check(names[i], 0, 1);
        check(names[i], 128, 1);
        if (i < 2) check(names[i], 128, 2);
    }
    out = fopen("C:\\USR.TXT", "a");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
