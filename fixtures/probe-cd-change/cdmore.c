/* What cdwin.c leaves out, on Windows 98 SE: sharing and attributes of a
 * CD's files, by name and by handle, and what the open ones tell with no
 * disc and with another disc in.
 *
 *     cdmore D:
 *
 * It starts with c.iso in the drive and writes C:\CDMORE.TXT. Whoever runs
 * it changes the disc as each line "... goes in" says. The last reads can
 * stop at Windows' question for the disc, and the log then ends there. */
#include <windows.h>

static HANDLE out;
static char drive[4] = "D:";

static void say(const char *fmt, ...)
{
    char b[400];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    wvsprintf(b, fmt, a);
    va_end(a);
    WriteFile(out, b, lstrlen(b), &n, NULL);
    FlushFileBuffers(out);
}

static const char *path(const char *name)
{
    static char p[64];
    wsprintf(p, "%s\\%s", drive, name);
    return p;
}

static void look(const char *what, HANDLE h, DWORD at)
{
    char b[16];
    DWORD n = 0, ok, seek, e;
    ZeroMemory(b, sizeof b);
    seek = SetFilePointer(h, at, NULL, FILE_BEGIN);
    SetLastError(0);
    ok = ReadFile(h, b, 14, &n, NULL);
    e = GetLastError();
    say("  %s at %lX: seek %lX, read %ld error %ld, %ld bytes [%s]\r\n", what, at, seek, ok, e, n, b);
}

static void info(const char *what, HANDLE h)
{
    BY_HANDLE_FILE_INFORMATION i;
    DWORD n;
    ZeroMemory(&i, sizeof i);
    SetLastError(0);
    n = GetFileInformationByHandle(h, &i);
    say("  %s: information %ld error %ld, attributes %lX, serial %08lX, index %08lX%08lX, links %ld\r\n",
        what, n, GetLastError(), i.dwFileAttributes, i.dwVolumeSerialNumber, i.nFileIndexHigh,
        i.nFileIndexLow, i.nNumberOfLinks);
}

static void try_open(const char *name, DWORD access, DWORD share)
{
    HANDLE h;
    SetLastError(0);
    h = CreateFile(path(name), access, share, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) {
        say("  %s by name, access %08lX share %ld: not opened, error %ld\r\n", name, access, share, GetLastError());
        return;
    }
    say("  %s by name, access %08lX share %ld: opened\r\n", name, access, share);
    if (access & GENERIC_READ)
        look(name, h, 0);
    CloseHandle(h);
}

/* Each way to open `name`, then the calls that open it themselves. */
static void sharing(const char *name)
{
    static const DWORD access[] = { 0, GENERIC_READ, GENERIC_WRITE, GENERIC_READ | GENERIC_WRITE };
    char from[64];
    DWORD n;
    int i;
    for (i = 0; i < 4; i++) {
        try_open(name, access[i], 0);
        try_open(name, access[i], FILE_SHARE_READ | FILE_SHARE_WRITE);
    }
    lstrcpy(from, path(name));
    SetLastError(0);
    n = CopyFile(from, "C:\\CDCOPY.DAT", FALSE);
    say("  %s: CopyFile %ld error %ld\r\n", name, n, GetLastError());
    SetLastError(0);
    n = MoveFile(from, path("NEW.DAT"));
    say("  %s: MoveFile on the CD %ld error %ld\r\n", name, n, GetLastError());
    SetLastError(0);
    n = DeleteFile(from);
    say("  %s: DeleteFile %ld error %ld\r\n", name, n, GetLastError());
}

static void ini(void)
{
    char b[32] = "";
    DWORD n;
    SetLastError(0);
    n = GetPrivateProfileString("Disc", "Name", "none", b, sizeof b, path("SET.INI"));
    say("  SET.INI: Name %ld error %ld [%s]\r\n", n, GetLastError(), b);
}

/* The attributes that each call gives by name. */
static void by_name(const char *name)
{
    WIN32_FILE_ATTRIBUTE_DATA d;
    WIN32_FIND_DATA f;
    HANDLE h;
    DWORD a, e;
    ZeroMemory(&d, sizeof d);
    ZeroMemory(&f, sizeof f);
    SetLastError(0);
    a = GetFileAttributes(path(name));
    e = GetLastError();
    GetFileAttributesEx(path(name), GetFileExInfoStandard, &d);
    h = FindFirstFile(path(name), &f);
    say("  %s: GetFileAttributes %lX error %ld, Ex %lX, FindFirstFile %lX\r\n", name, a, e, d.dwFileAttributes,
        f.dwFileAttributes);
    if (h != INVALID_HANDLE_VALUE)
        FindClose(h);
}

/* MSVCRT.DLL's _fstat: st_mode is the word at 6. */
typedef int(__cdecl *OPEN)(const char *, int);
typedef int(__cdecl *FSTAT)(int, void *);
static int crt_file;
static FSTAT crt_fstat;
static void mode(void)
{
    WORD st[32];
    int r;
    ZeroMemory(st, sizeof st);
    r = crt_fstat(crt_file, st);
    say("  ONE.DAT, opened with _open: _fstat %d, st_mode %04X\r\n", r, st[3]);
}

static void change(const char *to)
{
    say("%s goes in\r\n", to);
    Sleep(25000);
}

int main(int argc, char **argv)
{
    HANDLE one, both, hid, set, again, crt;
    if (argc > 1)
        lstrcpyn(drive, argv[1], 3);
    out = CreateFile("C:\\CDMORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    say("disc C is in, no file is open\r\n");
    by_name("BOTH.DAT");
    by_name("HID.DAT");
    by_name("SUB");
    sharing("BOTH.DAT");
    ini();
    say("BOTH.DAT and SET.INI are open with no sharing\r\n");
    both = CreateFile(path("BOTH.DAT"), GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    set = CreateFile(path("SET.INI"), GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    sharing("BOTH.DAT");
    ini();
    one = CreateFile(path("ONE.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    hid = CreateFile(path("HID.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    crt = LoadLibrary("MSVCRT.DLL");
    crt_fstat = (FSTAT)GetProcAddress(crt, "_fstat");
    crt_file = ((OPEN)GetProcAddress(crt, "_open"))(path("ONE.DAT"), 0x8000);
    info("ONE.DAT", one);
    info("BOTH.DAT", both);
    info("HID.DAT", hid);
    mode();
    look("ONE.DAT", one, 0);
    look("BOTH.DAT", both, 0);

    change("no disc");
    info("ONE.DAT", one);
    info("HID.DAT", hid);
    mode();
    try_open("ONE.DAT", GENERIC_READ, FILE_SHARE_READ);
    by_name("ONE.DAT");
    look("ONE.DAT, read before", one, 0);

    change("disc B");
    info("ONE.DAT", one);
    info("BOTH.DAT", both);
    info("HID.DAT", hid);
    mode();
    try_open("ONE.DAT", GENERIC_READ, FILE_SHARE_READ);
    sharing("BOTH.DAT");
    SetLastError(0);
    say("  a second handle: %d", DuplicateHandle(GetCurrentProcess(), one, GetCurrentProcess(), &again, 0, FALSE, DUPLICATE_SAME_ACCESS));
    say(", closed: %d error %ld\r\n", CloseHandle(again), GetLastError());
    CloseHandle(set);
    CloseHandle(hid);
    look("ONE.DAT, read before", one, 0);
    look("ONE.DAT, not read before", one, 0x120000);
    CloseHandle(one);
    CloseHandle(both);
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
