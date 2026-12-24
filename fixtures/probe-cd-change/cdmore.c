/* What cdwin.c leaves out, on Windows 98 SE: a file that is open for its
 * program alone while another disc with a file of that name is in, what
 * GetFileInformationByHandle tells with the wrong disc in and with none,
 * and a read of cached bytes with the drive empty.
 *
 *     cdmore D:
 *
 * Writes C:\CDMORE.TXT. Whoever runs it changes the disc as each line
 * "... goes in" says. The last read waits at Windows' question for the
 * disc, so the log ends before it. */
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

static void try_open(const char *name, DWORD share)
{
    HANDLE h;
    SetLastError(0);
    h = CreateFile(path(name), GENERIC_READ, share, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) {
        say("  %s by name, share %ld: not opened, error %ld\r\n", name, share, GetLastError());
        return;
    }
    say("  %s by name, share %ld: opened\r\n", name, share);
    info(name, h);
    look(name, h, 0);
    CloseHandle(h);
}

static void change(const char *to)
{
    say("%s goes in\r\n", to);
    Sleep(25000);
}

int main(int argc, char **argv)
{
    HANDLE one, both, again;
    if (argc > 1)
        lstrcpyn(drive, argv[1], 3);
    out = CreateFile("C:\\CDMORE.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    say("disc A is in\r\n");
    one = CreateFile(path("ONE.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    both = CreateFile(path("BOTH.DAT"), GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    info("ONE.DAT", one);
    info("BOTH.DAT, open for itself alone", both);
    look("ONE.DAT", one, 0);
    look("BOTH.DAT", both, 0);
    try_open("BOTH.DAT", FILE_SHARE_READ);
    try_open("ONE.DAT", 0);

    change("no disc");
    info("ONE.DAT", one);
    look("ONE.DAT, read before", one, 0);
    try_open("ONE.DAT", FILE_SHARE_READ);

    change("disc A, as before");
    info("ONE.DAT", one);
    look("ONE.DAT, not read before", one, 0x80000);
    try_open("BOTH.DAT", 0);

    change("disc B");
    info("ONE.DAT", one);
    info("BOTH.DAT, open for itself alone", both);
    look("ONE.DAT, read before", one, 0);
    try_open("BOTH.DAT", FILE_SHARE_READ);
    try_open("BOTH.DAT", 0);
    try_open("ONE.DAT", FILE_SHARE_READ);
    SetLastError(0);
    say("  a second handle: %d", DuplicateHandle(GetCurrentProcess(), one, GetCurrentProcess(), &again, 0, FALSE, DUPLICATE_SAME_ACCESS));
    say(", closed: %d error %ld\r\n", CloseHandle(again), GetLastError());
    say("ONE.DAT, not read before, is read next\r\n");
    Sleep(8000);
    look("ONE.DAT, not read before", one, 0x120000);
    CloseHandle(one);
    CloseHandle(both);
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
