/* TMPNAM.EXE: what Windows 98 SE's CreateFileA and GetTempFileNameA do
   about a name whose file is there, closed or held open. Writes
   C:\TMPNAM\TMPNAM.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>

#define DIR "C:\\TMPNAM\\T"
#define CALLS 300
#define AHEAD 400

static HANDLE log;
static HANDLE held[CALLS];
static UINT nums[CALLS];
static DWORD errs[CALLS];
static DWORD ticks[CALLS];
static HANDLE ahead[AHEAD];

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* CreateFileA of `name`, logged with its error; the file it opened is
   closed again. */
static void open_as(const char *what, const char *name, DWORD access, DWORD share,
                    DWORD disposition)
{
    HANDLE h;
    DWORD e;
    SetLastError(0xBEEF);
    h = CreateFileA(name, access, share, 0, disposition, 0, 0);
    e = GetLastError();
    put("  %s: %s err %u\r\n", what, h == INVALID_HANDLE_VALUE ? "fails" : "opens", e);
    if (h != INVALID_HANDLE_VALUE)
        CloseHandle(h);
}

/* The calls that find `name` there. CREATE_ALWAYS comes last, as it
   empties the file. */
static void each_open(const char *title, const char *name)
{
    put("%s\r\n", title);
    open_as("CREATE_NEW write, share 0", name, GENERIC_WRITE, 0, CREATE_NEW);
    open_as("CREATE_NEW read, share 0", name, GENERIC_READ, 0, CREATE_NEW);
    open_as("CREATE_NEW no access, share 0", name, 0, 0, CREATE_NEW);
    open_as("CREATE_NEW read-write, share 3", name, GENERIC_READ | GENERIC_WRITE, 3,
            CREATE_NEW);
    open_as("OPEN_EXISTING read, share 0", name, GENERIC_READ, 0, OPEN_EXISTING);
    open_as("OPEN_EXISTING read, share 3", name, GENERIC_READ, 3, OPEN_EXISTING);
    open_as("OPEN_EXISTING no access, share 0", name, 0, 0, OPEN_EXISTING);
    open_as("OPEN_EXISTING no access, share 3", name, 0, 3, OPEN_EXISTING);
    open_as("OPEN_EXISTING write, share 0", name, GENERIC_WRITE, 0, OPEN_EXISTING);
    open_as("OPEN_EXISTING read-write, share 3", name, GENERIC_READ | GENERIC_WRITE, 3,
            OPEN_EXISTING);
    open_as("TRUNCATE_EXISTING write, share 0", name, GENERIC_WRITE, 0, TRUNCATE_EXISTING);
    open_as("OPEN_ALWAYS read, share 0", name, GENERIC_READ, 0, OPEN_ALWAYS);
    open_as("OPEN_ALWAYS write, share 0", name, GENERIC_WRITE, 0, OPEN_ALWAYS);
    open_as("CREATE_ALWAYS read, share 0", name, GENERIC_READ, 0, CREATE_ALWAYS);
    open_as("CREATE_ALWAYS read, share 3", name, GENERIC_READ, 3, CREATE_ALWAYS);
    open_as("CREATE_ALWAYS write, share 0", name, GENERIC_WRITE, 0, CREATE_ALWAYS);
}

/* _lcreat and OpenFile with OF_CREATE of `name`, which empty it. */
static void old_creates(const char *name)
{
    OFSTRUCT of;
    HFILE h;
    DWORD e;
    SetLastError(0xBEEF);
    h = _lcreat(name, 0);
    e = GetLastError();
    put("  _lcreat: %s err %u\r\n", h == HFILE_ERROR ? "fails" : "opens", e);
    if (h != HFILE_ERROR)
        _lclose(h);
    SetLastError(0xBEEF);
    h = OpenFile(name, &of, OF_CREATE | OF_WRITE);
    e = GetLastError();
    put("  OpenFile OF_CREATE: %s err %u\r\n", h == HFILE_ERROR ? "fails" : "opens", e);
    if (h != HFILE_ERROR)
        _lclose(h);
}

/* _lopen and OpenFile of `name`, whose sharing modes include one that
   CreateFileA has no name for (0, compatibility). */
static void old_opens(const char *name)
{
    static const struct {
        const char *what;
        int mode;
    } modes[] = {
        {"_lopen read, compatibility", OF_READ},
        {"_lopen read, exclusive", OF_READ | OF_SHARE_EXCLUSIVE},
        {"_lopen read, deny none", OF_READ | OF_SHARE_DENY_NONE},
        {"_lopen write, compatibility", OF_WRITE},
        {"_lopen read-write, deny none", OF_READWRITE | OF_SHARE_DENY_NONE},
    };
    OFSTRUCT of;
    HFILE h;
    DWORD e;
    int i;
    for (i = 0; i < 5; i++) {
        SetLastError(0xBEEF);
        h = _lopen(name, modes[i].mode);
        e = GetLastError();
        put("  %s: %s err %u\r\n", modes[i].what, h == HFILE_ERROR ? "fails" : "opens", e);
        if (h != HFILE_ERROR)
            _lclose(h);
    }
    SetLastError(0xBEEF);
    h = OpenFile(name, &of, OF_READ);
    e = GetLastError();
    put("  OpenFile read, compatibility: %s err %u\r\n", h == HFILE_ERROR ? "fails" : "opens", e);
    if (h != HFILE_ERROR)
        _lclose(h);
}

static void create_files(void)
{
    static const struct {
        const char *title;
        DWORD access, share;
    } holds[] = {
        {"held open for writing, share 0", GENERIC_WRITE, 0},
        {"held open for writing, share read", GENERIC_WRITE, 1},
        {"held open for reading, share read and write", GENERIC_READ, 3},
    };
    char self[MAX_PATH];
    HANDLE h;
    HMODULE dll;
    int i;

    SetLastError(0xBEEF);
    h = CreateFileA(DIR "\\A.TMP", GENERIC_WRITE, 0, 0, CREATE_NEW, 0, 0);
    put("A.TMP made %d err %u\r\n", h != INVALID_HANDLE_VALUE, GetLastError());
    CloseHandle(h);
    each_open("closed", DIR "\\A.TMP");
    for (i = 0; i < 3; i++) {
        h = CreateFileA(DIR "\\A.TMP", holds[i].access, holds[i].share, 0, OPEN_EXISTING, 0, 0);
        put("A.TMP opened %d\r\n", h != INVALID_HANDLE_VALUE);
        each_open(holds[i].title, DIR "\\A.TMP");
        old_opens(DIR "\\A.TMP");
        old_creates(DIR "\\A.TMP");
        CloseHandle(h);
    }
    SetFileAttributesA(DIR "\\A.TMP", FILE_ATTRIBUTE_READONLY);
    each_open("closed, read-only", DIR "\\A.TMP");
    h = CreateFileA(DIR "\\A.TMP", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    put("A.TMP opened %d\r\n", h != INVALID_HANDLE_VALUE);
    each_open("read-only, held open for reading, share 0", DIR "\\A.TMP");
    old_opens(DIR "\\A.TMP");
    old_creates(DIR "\\A.TMP");
    CloseHandle(h);
    SetFileAttributesA(DIR "\\A.TMP", FILE_ATTRIBUTE_NORMAL);
    CreateDirectoryA(DIR "\\D.TMP", 0);
    each_open("a directory", DIR "\\D.TMP");
    GetModuleFileNameA(0, self, sizeof self);
    each_open("this program's own file", self);
    old_opens(self);
    dll = LoadLibraryA("C:\\TMPNAM\\D.DLL");
    put("D.DLL loaded %d\r\n", dll != 0);
    each_open("a loaded DLL's file", "C:\\TMPNAM\\D.DLL");
    old_opens("C:\\TMPNAM\\D.DLL");
}

/* A loaded DLL's file that is read-only, and SetFileAttributesA of a file
   that is open. */
static void read_only_module(void)
{
    static const char name[] = "C:\\TMPNAM\\D2.DLL";
    HANDLE h;
    HMODULE dll;
    BOOL ok;

    /* D.DLL has the same address and can't move. */
    FreeLibrary(GetModuleHandleA("D.DLL"));
    SetFileAttributesA(name, FILE_ATTRIBUTE_READONLY);
    SetLastError(0xBEEF);
    dll = LoadLibraryA(name);
    put("D2.DLL, read-only, loaded %d err %u\r\n", dll != 0, GetLastError());
    each_open("a loaded DLL's file, read-only", name);
    old_opens(name);
    old_creates(name);
    SetLastError(0xBEEF);
    ok = CopyFileA("C:\\TMPNAM\\D.DLL", name, FALSE);
    put("  CopyFileA onto it: %s err %u\r\n", ok ? "copies" : "fails", GetLastError());
    h = CreateFileA(DIR "\\C.TMP", GENERIC_WRITE, 0, 0, CREATE_NEW, 0, 0);
    SetLastError(0xBEEF);
    ok = SetFileAttributesA(DIR "\\C.TMP", FILE_ATTRIBUTE_READONLY);
    put("SetFileAttributesA of a file held open for writing, share 0: %d err %u\r\n", ok,
        GetLastError());
    CloseHandle(h);
}

/* CopyFileA onto B.TMP, logged with its error. */
static void copy_onto(const char *what)
{
    BOOL ok;
    DWORD e;
    SetLastError(0xBEEF);
    ok = CopyFileA(DIR "\\S.TMP", DIR "\\B.TMP", FALSE);
    e = GetLastError();
    put("CopyFileA onto a file %s: %s err %u\r\n", what, ok ? "copies" : "fails", e);
}

/* What shares the rules above: a DLL loaded as data alone, and
   CopyFileA's opening of its target. */
static void others(void)
{
    HANDLE h;
    HMODULE dll;
    DWORD w;

    /* Windows 98 doesn't load D.DLL as data, so a DLL of its own is used
       as well. */
    SetLastError(0xBEEF);
    dll = LoadLibraryExA("C:\\TMPNAM\\D2.DLL", 0, LOAD_LIBRARY_AS_DATAFILE);
    put("a copy of D.DLL loaded as data %d err %u\r\n", dll != 0, GetLastError());
    put("VERSION.DLL copied %d\r\n",
        CopyFileA("C:\\WINDOWS\\SYSTEM\\VERSION.DLL", "C:\\TMPNAM\\E.DLL", FALSE));
    SetLastError(0xBEEF);
    dll = LoadLibraryExA("C:\\TMPNAM\\E.DLL", 0, LOAD_LIBRARY_AS_DATAFILE);
    put("E.DLL loaded as data %d err %u\r\n", dll != 0, GetLastError());
    each_open("the file of a DLL loaded as data", "C:\\TMPNAM\\E.DLL");
    h = CreateFileA(DIR "\\S.TMP", GENERIC_WRITE, 0, 0, CREATE_NEW, 0, 0);
    WriteFile(h, "some data", 9, &w, 0);
    CloseHandle(h);
    CloseHandle(CreateFileA(DIR "\\B.TMP", GENERIC_WRITE, 0, 0, CREATE_NEW, 0, 0));
    copy_onto("that is closed");
    DeleteFileA(DIR "\\B.TMP");
    copy_onto("that isn't there");
    h = CreateFileA(DIR "\\B.TMP", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    copy_onto("held open for reading, share 0");
    CloseHandle(h);
    SetFileAttributesA(DIR "\\B.TMP", FILE_ATTRIBUTE_READONLY);
    copy_onto("that is closed, read-only");
    h = CreateFileA(DIR "\\B.TMP", GENERIC_READ, 0, 0, OPEN_EXISTING, 0, 0);
    put("B.TMP opened %d\r\n", h != INVALID_HANDLE_VALUE);
    copy_onto("read-only, held open for reading, share 0");
    CloseHandle(h);
}

/* GetTempFileNameA with 0 CALLS times in a row, with each file held open
   (no sharing) before the next call when `hold`, then what came of it. */
static void names(const char *prefix, int hold)
{
    char name[MAX_PATH], text[16];
    int i, j, failed = 0, twice = 0, next = 0, next_same_tick = 0, unheld = 0;

    for (i = 0; i < CALLS; i++) {
        SetLastError(0xBEEF);
        ticks[i] = GetTickCount();
        nums[i] = GetTempFileNameA(DIR, prefix, 0, name);
        errs[i] = GetLastError();
        held[i] = INVALID_HANDLE_VALUE;
        if (nums[i] && hold) {
            held[i] = CreateFileA(name, GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
            if (held[i] == INVALID_HANDLE_VALUE)
                unheld++;
        }
    }
    for (i = 0; i < CALLS; i++) {
        if (!nums[i])
            failed++;
        for (j = 0; j < i; j++)
            if (nums[i] && nums[i] == nums[j])
                twice++;
        if (i && nums[i] == nums[i - 1] + 1) {
            next++;
            if (ticks[i] == ticks[i - 1])
                next_same_tick++;
        }
        if (held[i] != INVALID_HANDLE_VALUE)
            CloseHandle(held[i]);
    }
    put("%d calls, files %s: failed %d, a number twice %d, not opened %d\r\n", CALLS,
        hold ? "held open" : "closed", failed, twice, unheld);
    put("  the number before plus 1: %d, of them in one tick %d\r\n", next, next_same_tick);
    for (i = 0; i < 24; i++) {
        wsprintfA(text, "%04X", nums[i]);
        put("  call %d: %s err %u, ms since the first %u\r\n", i, text, errs[i],
            ticks[i] - ticks[0]);
    }
}

/* Files for the AHEAD numbers after the one a call gives, held open or
   not, then a call: one that starts from a number in that range has to
   go past the whole of it. */
static void past(const char *prefix, int hold)
{
    char name[MAX_PATH];
    UINT first, n, off;
    DWORD e;
    int i, round, made = 0;

    first = GetTempFileNameA(DIR, prefix, 0, name);
    for (i = 0; i < AHEAD; i++) {
        wsprintfA(name, "%s\\%s%X.TMP", DIR, prefix, (first + 1 + i) & 0xFFFF);
        ahead[i] = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_NEW, 0, 0);
        if (ahead[i] != INVALID_HANDLE_VALUE) {
            made++;
            if (!hold)
                CloseHandle(ahead[i]);
        }
    }
    put("%d of the %d files after the first number made, %s\r\n", made, AHEAD,
        hold ? "held open" : "closed");
    for (round = 0; round < 4; round++) {
        SetLastError(0xBEEF);
        n = GetTempFileNameA(DIR, prefix, 0, name);
        e = GetLastError();
        off = (n - first) & 0xFFFF;
        put("  call %d: %s, %s the made files, first plus %u, err %u\r\n", round,
            n ? "a number" : "0", n && off > AHEAD ? "past" : "not past", off, e);
    }
    for (i = 0; hold && i < AHEAD; i++)
        if (ahead[i] != INVALID_HANDLE_VALUE)
            CloseHandle(ahead[i]);
}

/* With a number of its own, the call looks at no file. */
static void given(void)
{
    char name[MAX_PATH];
    HANDLE h;
    UINT n;
    h = CreateFileA(DIR "\\GIV1234.TMP", GENERIC_WRITE, 0, 0, CREATE_NEW, 0, 0);
    SetLastError(0xBEEF);
    n = GetTempFileNameA(DIR, "GIV", 0x1234, name);
    put("given 1234h, whose file is held open: %04X %s err %u\r\n", n, name, GetLastError());
    CloseHandle(h);
    name[0] = 0;
    SetLastError(0xBEEF);
    n = GetTempFileNameA("C:\\TMPNAM\\NONE", "NON", 0, name);
    put("no such directory: %04X err %u\r\n", n, GetLastError());
}

void WINAPI start(void)
{
    log = CreateFileA("C:\\TMPNAM\\TMPNAM.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("version %08X\r\n", GetVersion());
    CreateDirectoryA(DIR, 0);
    create_files();
    others();
    read_only_module();
    given();
    names("HLD", 1);
    names("CLO", 0);
    past("AHC", 0);
    past("AHH", 1);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
