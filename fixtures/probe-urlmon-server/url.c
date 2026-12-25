/* URLMON.DLL of Windows 98 SE: what its server functions answer, and
 * whether they change the registry's protocol handlers.
 * C:\PRB\URL.EXE writes C:\PRB\URL.TXT. */
#include <windows.h>
#include <stdio.h>

static FILE *out;

static void keys(const char *what)
{
    static const char *names[] = {"PROTOCOLS\\Handler\\http", "PROTOCOLS\\Handler\\file",
        "CLSID\\{79eac9e0-baf9-11ce-8c82-00aa004ba90b}\\InprocServer32"};
    int i;
    for (i = 0; i < 3; i++) {
        char v[260] = "", d[260] = "";
        DWORD n = sizeof v, m = sizeof d;
        HKEY k;
        LONG r = RegOpenKeyA(HKEY_CLASSES_ROOT, names[i], &k);
        if (!r) {
            RegQueryValueExA(k, "CLSID", 0, 0, (BYTE *)v, &n);
            RegQueryValueExA(k, 0, 0, 0, (BYTE *)d, &m);
            RegCloseKey(k);
        }
        fprintf(out, "%s: %s %ld \"%s\" CLSID \"%s\"\r\n", what, names[i], r, d, v);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *calls[] = {"DllCanUnloadNow", "DllRegisterServer", "DllCanUnloadNow",
        "DllUnregisterServer", "DllRegisterServer"};
    HMODULE u;
    int i;
    (void)inst, (void)prev, (void)cmd, (void)show;
    out = fopen("C:\\PRB\\URL.TXT", "wb");
    u = LoadLibraryA("URLMON.DLL");
    fprintf(out, "GetVersion %08lX URLMON %s\r\n", GetVersion(), u ? "loaded" : "not there");
    keys("before");
    for (i = 0; u && i < 5; i++) {
        long (WINAPI *f)(void) = (void *)GetProcAddress(u, calls[i]);
        DWORD e;
        long r;
        if (!f) {
            fprintf(out, "%s not there\r\n", calls[i]);
            continue;
        }
        SetLastError(4242);
        r = f();
        e = GetLastError();
        fprintf(out, "%s %08lX error %lu\r\n", calls[i], r, e);
        keys("after");
        fflush(out);
    }
    fprintf(out, "done\r\n");
    fclose(out);
    return 0;
}
