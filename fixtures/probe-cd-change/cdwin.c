/* What becomes of files that are open on a CD when the disc is changed.
   Usage: CDWIN D: (the log is C:\CDWIN.TXT). The discs go in in
   the order of main(). */
#include <windows.h>
#include <stdio.h>
#include <stdarg.h>

static HANDLE out;
static char drive[4] = "D:";
static HANDLE one, both, two;
static HFILE old_one;
static DWORD fresh = 0x40000;

static void say(const char *f, ...)
{
    char s[512];
    DWORD n;
    va_list v;
    va_start(v, f);
    n = wvsprintf(s, f, v);
    va_end(v);
    WriteFile(out, s, n, &n, NULL);
    FlushFileBuffers(out);
}

static char *path(const char *name)
{
    static char s[64];
    wsprintf(s, "%s\\%s", drive, name);
    return s;
}

/* The bytes at `at`, as text without the line's end. */
static void look(const char *what, HANDLE h, DWORD at)
{
    char b[17];
    DWORD n = 0, pos, r, e;
    ZeroMemory(b, sizeof b);
    SetLastError(0);
    pos = SetFilePointer(h, at, NULL, FILE_BEGIN);
    e = GetLastError();
    SetLastError(0);
    r = ReadFile(h, b, 14, &n, NULL);
    say("  %s at %lX: seek %lX error %ld, read %ld of %ld bytes error %ld [%s]\r\n",
        what, at, pos, e, r, n, GetLastError(), b);
}

/* What is open: the end, bytes that were read before and, with `more`,
   bytes that weren't. */
static void handles(int more)
{
    char b[17];
    BY_HANDLE_FILE_INFORMATION i;
    LONG n;
    say(" open files\r\n");
    SetLastError(0);
    n = _llseek(old_one, 0, 2);
    say("  ONE.DAT, _lopen: _llseek to the end %lX error %ld\r\n", n, GetLastError());
    n = _llseek(old_one, 0x100, 0);
    ZeroMemory(b, sizeof b);
    SetLastError(0);
    n = _lread(old_one, b, 14);
    say("  ONE.DAT, _lopen: _lread at 100: %ld error %ld [%s]\r\n", n, GetLastError(), b);
    look("ONE.DAT, read before", one, 0);
    if (more)
        look("ONE.DAT, not read before", one, fresh);
    look("BOTH.DAT, read before", both, 0);
    if (more)
        look("BOTH.DAT, not read before", both, fresh);
    fresh += 0x20000;
    if (fresh >= 0x1F0000)
        fresh = 0x48000;
    SetLastError(0);
    n = GetFileInformationByHandle(one, &i);
    say("  ONE.DAT: information %ld error %ld", n, GetLastError());
    if (n)
        say(", serial %08lX, %lX bytes", i.dwVolumeSerialNumber, i.nFileSizeLow);
    SetLastError(0);
    n = GetFileSize(one, NULL);
    say("; GetFileSize %lX error %ld\r\n", n, GetLastError());
}

/* The volume and its files by their names. */
static void paths(void)
{
    static const char *names[] = { "ONE.DAT", "TWO.DAT", "BOTH.DAT" };
    char label[32] = "";
    DWORD serial = 0, r;
    HANDLE h;
    int i;
    say(" by name\r\n");
    SetLastError(0);
    r = GetVolumeInformation(path(""), label, sizeof label, &serial, NULL, NULL, NULL, 0);
    say("  volume %ld error %ld [%s] %08lX\r\n", r, GetLastError(), label, serial);
    for (i = 0; i < 3; i++) {
        SetLastError(0);
        h = CreateFile(path(names[i]), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
        if (h == INVALID_HANDLE_VALUE) {
            say("  %s: not opened, error %ld\r\n", names[i], GetLastError());
            continue;
        }
        look(names[i], h, 0);
        CloseHandle(h);
    }
}

/* Whoever runs the probe reads this line in the log and changes the disc. */
static void change(const char *to)
{
    say("%s goes in\r\n", to);
    Sleep(25000);
}

int main(int argc, char **argv)
{
    OSVERSIONINFO v;
    if (argc > 1)
        lstrcpyn(drive, argv[1], 3);
    out = CreateFile("C:\\CDWIN.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionEx(&v);
    say("Windows %ld.%ld.%ld, drive %s type %ld\r\n", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, drive, GetDriveType(path("")));
    /* No message box for a disc that isn't there. */
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    say("disc A is in\r\n");
    paths();
    one = CreateFile(path("ONE.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    both = CreateFile(path("BOTH.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    old_one = _lopen(path("ONE.DAT"), OF_READ);
    handles(1);

    /* As a setup does: files of B by their names, then A's open file. */
    change("disc B");
    paths();
    two = CreateFile(path("TWO.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    look("TWO.DAT", two, 0);
    CloseHandle(two);
    change("disc A, as before");
    handles(1);
    paths();
    handles(1);

    change("disc A again");
    handles(1);

    change("disc B");
    paths();
    two = CreateFile(path("TWO.DAT"), GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    look("TWO.DAT", two, 0);
    CloseHandle(two);
    change("disc A, as before");
    paths();
    handles(1);

    change("disc A2, with disc A's volume descriptor and names");
    handles(1);
    paths();
    handles(1);

    change("disc A, as before");
    handles(1);

    /* Windows asks for disc A on a full screen here and waits for a key,
       in spite of SEM_FAILCRITICALERRORS. */
    change("disc B");
    look("ONE.DAT, read before, with disc B in", one, 0);
    look("ONE.DAT, not read before, with disc B in", one, fresh);
    say("done\r\n");
    CloseHandle(out);
    return 0;
}
