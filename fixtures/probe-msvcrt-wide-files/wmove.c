/* WMOVE.EXE: what MoveFileA and MSVCRT's rename do across drives when the
   source can't be deleted or the target written, how _stat takes the names
   of a root, and what _wputenv and _putenv change. Works in
   C:\WMOVEDIR, which it makes. Logs C:\WMOVE.LOG. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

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
        if (GetFileAttributesA(from) == 0xFFFFFFFF && had != 0xFFFFFFFF) {
            if (had & FILE_ATTRIBUTE_DIRECTORY)
                CreateDirectoryA(from, 0);
            else
                make(from, had);
        }
        RemoveDirectoryA(to);
    }
}

static void attributes(const char *name)
{
    DWORD a;
    SetLastError(0);
    a = GetFileAttributesA(name);
    fprintf(out, "GetFileAttributesA '%s': %lX last %lu\n", name, a, GetLastError());
}

static void stat_of(const char *where, const char *name)
{
    int data[16], r;
    SetCurrentDirectoryA(where);
    *err = 0;
    SetLastError(0);
    r = ((call2)GetProcAddress(crt, "_stat"))(name, data);
    fprintf(out, "in %s, _stat '%s': %d errno %d last %lu\n", where, name, r, *err, GetLastError());
}

/* Between two disks: a floppy in A: and the hard disk. */
static void floppy(void)
{
    FILE *f;
    HANDLE h;
    DWORD a, b, c, d;
    char block[512];
    int i;
    make("A:\\PLAIN.TXT", FILE_ATTRIBUTE_NORMAL);
    if (GetFileAttributesA("A:\\PLAIN.TXT") == 0xFFFFFFFF) {
        fprintf(out, "no disk in A:, last %lu\n", GetLastError());
        return;
    }
    move("floppy, plain", "A:\\PLAIN.TXT", "C:\\MOVED.TXT");
    make("A:\\READ.TXT", FILE_ATTRIBUTE_READONLY);
    move("floppy, read-only", "A:\\READ.TXT", "C:\\MOVED.TXT");
    make("A:\\OPEN.TXT", FILE_ATTRIBUTE_NORMAL);
    h = CreateFileA("A:\\OPEN.TXT", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    move("floppy, open", "A:\\OPEN.TXT", "C:\\MOVED.TXT");
    CloseHandle(h);
    CreateDirectoryA("A:\\SUB", 0);
    move("floppy, directory", "A:\\SUB", "C:\\MOVEDSUB");
    CreateDirectoryA("C:\\WMOVEDIR\\NEWSUB", 0);
    move("directory to the floppy", "C:\\WMOVEDIR\\NEWSUB", "A:\\NEWSUB");
    /* All but 10 sectors full, for a file of 40. */
    f = fopen("C:\\WMOVEDIR\\BIG.TXT", "wb");
    memset(block, 'x', sizeof block);
    for (i = 0; i < 40; ++i)
        fwrite(block, 1, sizeof block, f);
    fclose(f);
    GetDiskFreeSpaceA("A:\\", &a, &b, &c, &d);
    f = fopen("A:\\FILL.TXT", "wb");
    for (i = 0; i < (int)(a * c) - 10; ++i)
        fwrite(block, 1, sizeof block, f);
    fclose(f);
    GetDiskFreeSpaceA("A:\\", &a, &b, &c, &d);
    fprintf(out, "%lu sectors free on the floppy\n", a * c);
    move("to a full floppy", "C:\\WMOVEDIR\\BIG.TXT", "A:\\BIG.TXT");
}

/* Between two disks again: a name that is there, a folder that isn't, a
   file that is loaded or shared with nobody, and CopyFileA. */
static void onto(const char *what, const char *from, const char *to)
{
    call2 ren = (call2)GetProcAddress(crt, "rename");
    int i, r;
    for (i = 0; i < 2; ++i) {
        DWORD last;
        *err = 0;
        SetLastError(0);
        r = i ? ren(from, to) : MoveFileA(from, to);
        last = GetLastError();
        fprintf(out, "%s, %s %s to %s: %d last %lu errno %d; attributes: source %lX, target %lX\n",
                what, i ? "rename" : "MoveFileA", from, to, r, last, *err, GetFileAttributesA(from),
                GetFileAttributesA(to));
        fflush(out);
    }
}

static void more(void)
{
    HANDLE h;
    HMODULE m;
    DWORD last;
    int r;
    SetLastError(0);
    r = CopyFileA("C:\\WMOVEDIR\\BIG.TXT", "A:\\BIG.TXT", FALSE);
    last = GetLastError();
    fprintf(out, "CopyFileA to a full floppy: %d last %lu, target %lX\n", r, last,
            GetFileAttributesA("A:\\BIG.TXT"));
    DeleteFileA("A:\\FILL.TXT");
    make("C:\\WMOVEDIR\\A.TXT", FILE_ATTRIBUTE_NORMAL);
    make("A:\\THERE.TXT", FILE_ATTRIBUTE_NORMAL);
    onto("name there", "C:\\WMOVEDIR\\A.TXT", "A:\\THERE.TXT");
    make("A:\\THERE.TXT", FILE_ATTRIBUTE_READONLY);
    onto("read-only name there", "C:\\WMOVEDIR\\A.TXT", "A:\\THERE.TXT");
    onto("folder there", "C:\\WMOVEDIR\\A.TXT", "A:\\SUB");
    onto("no folder", "C:\\WMOVEDIR\\A.TXT", "A:\\NODIR\\A.TXT");
    fprintf(out, "A:\\NODIR: %lX\n", GetFileAttributesA("A:\\NODIR"));
    h = CreateFileA("A:\\OPEN.TXT", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    move("floppy, not shared", "A:\\OPEN.TXT", "C:\\MOVED.TXT");
    CloseHandle(h);
    r = CopyFileA("C:\\WINDOWS\\SYSTEM\\LZ32.DLL", "A:\\LOADED.DLL", FALSE);
    m = LoadLibraryA("A:\\LOADED.DLL");
    fprintf(out, "copied %d, loaded %d\n", r, m != 0);
    move("floppy, loaded", "A:\\LOADED.DLL", "C:\\MOVED.DLL");
    FreeLibrary(m);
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
    FILE *held;
    int r;
    out = fopen("C:\\WMOVE.LOG", "w");
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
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
    if (cd) {
        sprintf(path, "%c:\\NEW.TXT", cd);
        move("to the disc", "C:\\WMOVEDIR\\A.TXT", path);
    }
    floppy();
    more();
    move("wildcard", "C:\\WMOVEDIR\\A.TXT", "C:\\WMOVEDIR\\B*.TXT");
    move("no name", "", "C:\\MOVED.TXT");
    move("to no name", "C:\\WMOVEDIR\\A.TXT", "");
    held = fopen("C:\\WMOVEDIR\\A.TXT", "rb");
    move("open with fopen", "C:\\WMOVEDIR\\A.TXT", "C:\\WMOVEDIR\\B.TXT");
    fclose(held);
    attributes("");
    attributes("*.TXT");
    attributes("C:\\WMOVEDIR\\*.TXT");
    SetLastError(0);
    h = FindFirstFileA("", &found);
    fprintf(out, "FindFirstFileA '': %s last %lu\n", h == INVALID_HANDLE_VALUE ? "none" : "found", GetLastError());
    CreateDirectoryA("C:\\WMOVEDIR\\SUB", 0);
    stat_of("C:\\", "C:\\");
    stat_of("C:\\", "C:\\\\");
    stat_of("C:\\", "\\\\");
    stat_of("C:\\", ".");
    stat_of("C:\\", ".\\");
    stat_of("C:\\", "C:.");
    stat_of("C:\\", "WMOVEDIR\\..");
    stat_of("C:\\", "WMOVEDIR\\..\\");
    stat_of("C:\\", "C:\\WMOVEDIR\\..");
    stat_of("C:\\", "C:\\WMOVEDIR\\..\\");
    stat_of("C:\\WMOVEDIR", "..");
    stat_of("C:\\WMOVEDIR", "..\\");
    stat_of("C:\\WMOVEDIR", "SUB\\..");
    stat_of("C:\\WMOVEDIR", "SUB\\..\\");
    stat_of("C:\\WMOVEDIR", ".");
    CreateDirectoryA("C:\\WMOVEDIR\\SUB\\DEEP", 0);
    stat_of("C:\\WMOVEDIR", ".\\");
    stat_of("C:\\WMOVEDIR\\SUB", "..\\");
    stat_of("C:\\WMOVEDIR\\SUB", "..");
    stat_of("C:\\WMOVEDIR\\SUB", "DEEP\\..\\");
    stat_of("C:\\", "C:\\WMOVEDIR\\SUB\\DEEP\\..\\");
    stat_of("C:\\", "C:\\WMOVEDIR\\SUB\\.\\");
    stat_of("C:\\", "C:\\WMOVEDIR\\SUB\\");
    stat_of("C:\\", "C:\\WMOVEDIR\\SUB\\\\");
    stat_of("C:\\", "C:\\WMOVEDIR\\\\A.TXT");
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
