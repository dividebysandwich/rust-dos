/* WMOVE.EXE: what MoveFileA and MSVCRT's rename do across drives when the
   source can't be deleted, and what _wputenv and _putenv change. Works in
   C:\WMOVEDIR, which it makes. Logs C:\WMOVE.LOG. */
#include <windows.h>
#include <stdio.h>

typedef int(__cdecl *call1)(const void *);
typedef int(__cdecl *call2)(const void *, const void *);
typedef void *(__cdecl *envf)(const void *);
typedef int *(__cdecl *addr)(void);

static FILE *out;
static HMODULE crt;
static int *err;

static int crt1(const char *name, const void *arg)
{
    return ((call1)GetProcAddress(crt, name))(arg);
}

static void make(const char *name, DWORD attributes)
{
    FILE *f;
    SetFileAttributesA(name, FILE_ATTRIBUTE_NORMAL);
    f = fopen(name, "wb");
    if (f) {
        fputs("text", f);
        fclose(f);
    }
    SetFileAttributesA(name, attributes);
}

static void move(const char *what, const char *from, const char *to)
{
    call2 ren = (call2)GetProcAddress(crt, "rename");
    DWORD had = GetFileAttributesA(from), last;
    int i, r;
    for (i = 0; i < 2; ++i) {
        SetFileAttributesA(to, FILE_ATTRIBUTE_NORMAL);
        DeleteFileA(to);
        *err = 0;
        SetLastError(0);
        r = i ? ren(from, to) : MoveFileA(from, to);
        last = GetLastError();
        fprintf(out, "%s, %s %s to %s: %d", what, i ? "rename" : "MoveFileA", from, to, r);
        fprintf(out, " last %lu errno %d", last, *err);
        fprintf(out, "; attributes: source %lX, target %lX\n", GetFileAttributesA(from),
                GetFileAttributesA(to));
        fflush(out);
        if (GetFileAttributesA(from) == 0xFFFFFFFF)
            make(from, had);
    }
}

static void environment(const char *what)
{
    char a[64];
    const char *p;
    const WCHAR *w;
    lstrcpyA(a, "none");
    GetEnvironmentVariableA("WMV", a, 64);
    p = ((envf)GetProcAddress(crt, "getenv"))("WMV");
    fprintf(out, "%s: GetEnvironmentVariableA %s, getenv %s", what, a, p ? p : "none");
    w = ((envf)GetProcAddress(crt, "_wgetenv"))(L"WMV");
    fprintf(out, ", _wgetenv%s", w ? "" : " none");
    while (w && *w)
        fprintf(out, " %04X", *w++);
    fprintf(out, "\n");
    fflush(out);
}

static void wput(const char *what, const WCHAR *text)
{
    int r;
    *err = 0;
    SetLastError(0);
    r = crt1("_wputenv", text);
    fprintf(out, "_wputenv %d errno %d last %lu\n", r, *err, GetLastError());
    environment(what);
}

int main(void)
{
    char drive[] = "A:\\", cd = 0, path[MAX_PATH];
    WIN32_FIND_DATAA found;
    HANDLE h;
    int r;
    out = fopen("C:\\WMOVE.LOG", "w");
    crt = LoadLibraryA("MSVCRT.DLL");
    err = ((addr)GetProcAddress(crt, "_errno"))();
    for (; *drive <= 'Z'; ++*drive) {
        UINT type = GetDriveTypeA(drive);
        if (type > 1)
            fprintf(out, "drive %s type %u\n", drive, type);
        if (type == DRIVE_CDROM && !cd)
            cd = *drive;
    }
    CreateDirectoryA("C:\\WMOVEDIR", 0);
    r = DefineDosDeviceA(0, "S:", "C:\\WMOVEDIR");
    fprintf(out, "DefineDosDevice: %d last %lu\n", r, GetLastError());
    if (GetDriveTypeA("S:\\") <= 1)
        crt1("system", "subst S: C:\\WMOVEDIR");
    fprintf(out, "S: type %u\n", GetDriveTypeA("S:\\"));
    make("S:\\PLAIN.TXT", FILE_ATTRIBUTE_NORMAL);
    move("plain", "S:\\PLAIN.TXT", "C:\\MOVED.TXT");
    make("S:\\READ.TXT", FILE_ATTRIBUTE_READONLY);
    move("read-only", "S:\\READ.TXT", "C:\\MOVED.TXT");
    make("S:\\OPEN.TXT", FILE_ATTRIBUTE_NORMAL);
    h = CreateFileA("S:\\OPEN.TXT", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    move("open", "S:\\OPEN.TXT", "C:\\MOVED.TXT");
    CloseHandle(h);
    CreateDirectoryA("C:\\WMOVEDIR\\SUB", 0);
    move("directory", "S:\\SUB", "C:\\MOVEDSUB");
    CreateDirectoryA("C:\\WMOVEDIR\\SUB", 0);
    move("directory, no drive", "C:\\WMOVEDIR\\SUB", "Q:\\SUB");
    make("C:\\WMOVEDIR\\A.TXT", FILE_ATTRIBUTE_NORMAL);
    move("file, no drive", "C:\\WMOVEDIR\\A.TXT", "Q:\\A.TXT");
    if (cd) {
        sprintf(path, "%c:\\*.*", cd);
        h = FindFirstFileA(path, &found);
        if (h == INVALID_HANDLE_VALUE)
            fprintf(out, "no disc in %c:, last %lu\n", cd, GetLastError());
        else
            do {
                if (!(found.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) {
                    sprintf(path, "%c:\\%s", cd, found.cFileName);
                    move("disc", path, "C:\\MOVED.TXT");
                    break;
                }
            } while (FindNextFileA(h, &found));
    }
    environment("before");
    crt1("_putenv", "WMV=narrow");
    environment("_putenv");
    wput("_wputenv", L"WMV=wide");
    wput("_wputenv of U+0416, x", L"WMV=\x0416x");
    wput("_wputenv of nothing", L"WMV=");
    crt1("_putenv", "WMV=again");
    environment("_putenv after it");
    crt1("_putenv", "WMV=");
    wput("_wputenv of a new one", L"WMV=new");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
