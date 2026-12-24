/* PRFSTR.EXE: what WritePrivateProfileStructA and GetPrivateProfileStructA
   do, and that the W ones aren't there. Vampire: The Masquerade -
   Redemption reads its settings with them. The probe works in C:\PRFSTR
   and logs to C:\PRFSTR\OUT.TXT. Built without the C library (build.sh).
   Each line has the call's result and GetLastError, which is set to 777
   before it. The last call ends the program with a page fault, so the log
   has no line that says so. */
#include <windows.h>

static HANDLE out;
static const char ini[] = "C:\\PRFSTR\\T.INI";
static char line[4096];
static BYTE data[1200], got[1200];

/* A call that faults: its exception's code is the result. */
static void *resume[5];
static DWORD fault;

struct frame { struct frame *next; void *handler; };

static int __cdecl faulted(EXCEPTION_RECORD *e, void *f, CONTEXT *c, void *d)
{
    (void)f; (void)c; (void)d;
    fault = e->ExceptionCode;
    __builtin_longjmp(resume, 1);
}

static void guard(struct frame *f)
{
    fault = 0;
    f->handler = (void *)faulted;
    __asm__ volatile("movl %%fs:0, %%eax; movl %%eax, (%0); movl %0, %%fs:0" : : "r"(f) : "eax", "memory");
}

static void unguard(struct frame *f)
{
    __asm__ volatile("movl %0, %%fs:0" : : "r"(f->next) : "memory");
}

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    FlushFileBuffers(out);
}

static void set_file(const char *name, const char *text)
{
    DWORD n;
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, text, lstrlenA(text), &n, NULL);
    CloseHandle(f);
}

/* The calls get copies of the names in memory that can be written. */
static char names[3][64];

static char *copy(int i, const char *s)
{
    return s ? lstrcpyA(names[i], s) : NULL;
}

/* The file's text, with \r and \n written out. */
static void show(const char *name)
{
    static char text[3000];
    char *o = line;
    DWORD n = 0, i;
    HANDLE f;
    /* Windows 98 writes a profile to its file only now. */
    WritePrivateProfileStringA(NULL, NULL, NULL, copy(2, name));
    f = CreateFileA(name, GENERIC_READ, 3, NULL, OPEN_EXISTING, 0, NULL);
    if (f == INVALID_HANDLE_VALUE) {
        wsprintfA(line, "    no file, error %u\r\n", GetLastError());
        put(line);
        return;
    }
    ReadFile(f, text, sizeof text, &n, NULL);
    CloseHandle(f);
    o += wsprintfA(o, "    %u bytes: ", n);
    if (n > 900)
        n = 900;
    for (i = 0; i < n; i++) {
        if (text[i] == '\r' || text[i] == '\n') {
            *o++ = '\\';
            *o++ = text[i] == '\r' ? 'r' : 'n';
        } else {
            *o++ = text[i];
        }
    }
    lstrcpyA(o, "\r\n");
    put(line);
}

static const char *str(const char *s)
{
    return s ? s : "NULL";
}

static void write(const char *section, const char *key, const void *from, UINT size, const char *file)
{
    struct frame f;
    volatile BOOL r = -1;
    DWORD e;
    guard(&f);
    SetLastError(777);
    if (!__builtin_setjmp(resume))
        r = WritePrivateProfileStructA(copy(0, section), copy(1, key), (void *)from, size, copy(2, file));
    unguard(&f);
    e = GetLastError();
    if (fault) {
        wsprintfA(line, "write fault %08X: ", fault);
        put(line);
    }
    wsprintfA(line, "write [%s] %s, %s, %u bytes, %s: %d, error %u\r\n", str(section), str(key),
              from ? "data" : "NULL", size, str(file), r, e);
    put(line);
    if (file)
        show(file);
}

static void read(const char *section, const char *key, void *to, UINT size, const char *file)
{
    struct frame f;
    volatile BOOL r = -1;
    DWORD e;
    UINT i, touched = 0, last = 0;
    char *o = line;
    for (i = 0; i < sizeof got; i++)
        got[i] = 0xEE;
    guard(&f);
    SetLastError(777);
    if (!__builtin_setjmp(resume))
        r = GetPrivateProfileStructA(copy(0, section), copy(1, key), to, size, copy(2, file));
    unguard(&f);
    e = GetLastError();
    if (fault) {
        wsprintfA(line, "read fault %08X: ", fault);
        put(line);
    }
    for (i = 0; i < sizeof got; i++)
        if (got[i] != 0xEE) {
            touched++;
            last = i + 1;
        }
    o += wsprintfA(o, "read [%s] %s, %s, %u bytes, %s: %d, error %u, %u bytes changed, to %u:",
                   str(section), str(key), to ? "buffer" : "NULL", size, str(file), r, e, touched, last);
    for (i = 0; i < 12 && i < last + 1; i++)
        o += wsprintfA(o, " %02X", got[i]);
    lstrcpyA(o, "\r\n");
    put(line);
}

/* Values that no write makes, each read as three and as two bytes. */
static const char *const values[] = {
    "01020306", "0102ab" "ae", "0102ABAE", "01020307", "010203", "0102030606", "01020306 ",
    "\"01020306\"", "'01020306'", "0102030G", "01G20306", "01 020306", "0x01020306", "0102G306",
    "01020306;x", "", "00", "01", "0", "-1020306", "FFFFFFFD", "ffffFFfd", "G1020306", "01020306x",
    "010203:6", "0102@306", "01:20306", "0102`306", "/1020306",
    "1G020306", "1:020306", "1@020306", "1-020306", "\xE1" "1020306", "1\xE1" "020306",
};

/* A file with this text, which the profile calls haven't seen. */
static void fresh(const char *text)
{
    WritePrivateProfileStringA(NULL, NULL, NULL, copy(2, ini));
    DeleteFileA(ini);
    if (text)
        set_file(ini, text);
}

void start(void)
{
    static char text[4096];
    WCHAR wide[8] = { 's', 0 };
    int i, at;
    int count = sizeof values / sizeof values[0];
    BOOL r;

    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    CreateDirectoryA("C:\\PRFSTR", NULL);
    out = CreateFileA("C:\\PRFSTR\\OUT.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    for (i = 0; i < (int)sizeof data; i++)
        data[i] = (BYTE)(i * 7 + 0xA5);

    put("-- written\r\n");
    fresh(NULL);
    write("s", "k", data, 4, ini);
    write("s", "k", data, 4, ini);
    write("s", "k", data, 3, ini);
    write("s", "zero", data, 0, ini);
    write("s", "one", data, 1, ini);
    write("other", " spaced ", data, 2, ini);
    write("S", "K", data, 5, ini);
    write("s", "", data, 2, ini);
    write("", "k", data, 2, ini);
    write("s", "k", NULL, 4, ini);
    write("s", "none", NULL, 0, ini);
    write("s", "k", NULL, 0, ini);
    write("other", NULL, data, 4, ini);
    write("other", NULL, NULL, 0, ini);
    write(NULL, "k", data, 4, ini);
    write(NULL, NULL, NULL, 0, ini);
    write("s", "k", data, 4, NULL);
    write("s", "k", data, 4, "");
    write("s", "k", data, 4, "C:\\PRFSTR\\NODIR\\T.INI");
    write(NULL, NULL, NULL, 0, NULL);

    put("-- read back\r\n");
    fresh(NULL);
    write("s", "k", data, 4, ini);
    write("s", "zero", data, 0, ini);
    read("s", "k", got, 4, ini);
    read("S", "K", got, 4, ini);
    read(" s", "k", got, 4, ini);
    read("s ", "k", got, 4, ini);
    read("s", " k", got, 4, ini);
    read("s", "k ", got, 4, ini);
    read("s", "k", got, 3, ini);
    read("s", "k", got, 5, ini);
    read("s", "k", got, 0, ini);
    read("s", "zero", got, 0, ini);
    read("s", "zero", got, 1, ini);
    read("s", "gone", got, 4, ini);
    read("s", "gone", got, 0, ini);
    read("gone", "k", got, 4, ini);
    read("s", "", got, 4, ini);
    read("s", NULL, got, 4, ini);
    read(NULL, "k", got, 4, ini);
    read(NULL, NULL, got, 4, ini);
    read("s", "k", got, 4, "C:\\PRFSTR\\GONE.INI");
    read("s", "k", got, 4, "C:\\PRFSTR\\NODIR\\T.INI");
    read("s", "k", got, 4, "");
    read("s", "k", got, 4, NULL);

    put("-- values\r\n");
    at = wsprintfA(text, "[s]\r\n");
    for (i = 0; i < count; i++)
        at += wsprintfA(text + at, "k%d=%s\r\n", i, values[i]);
    fresh(text);
    for (i = 0; i < count; i++) {
        char key[8];
        wsprintfA(key, "k%d", i);
        wsprintfA(line, "<%s>\r\n", values[i]);
        put(line);
        read("s", key, got, 3, ini);
        read("s", key, got, 2, ini);
        read("s", key, got, 0, ini);
    }

    put("-- sizes\r\n");
    fresh(NULL);
    for (i = 0; i < 7; i++) {
        static const UINT sizes[] = { 100, 127, 128, 200, 255, 256, 1024 };
        SetLastError(777);
        r = WritePrivateProfileStructA("s", "k", data, sizes[i], ini);
        wsprintfA(line, "write %u bytes: %d, error %u\r\n", sizes[i], r, GetLastError());
        put(line);
        read("s", "k", got, sizes[i], ini);
        wsprintfA(line, "    %s\r\n", CompareStringA(0x409, 0, (char *)got, 1, (char *)data, 1) == 2
                  && got[sizes[i] - 1] == data[sizes[i] - 1] ? "the first and last byte are right" : "other bytes");
        put(line);
    }

    /* No structure, with a size. */
    put("-- no structure\r\n");
    for (i = 0; i < 12; i++) {
        static const UINT sizes[] = { 4, 4, 4, 1, 2, 3, 16, 100, 300, 4, 4, 4 };
        fresh(i & 1 ? "[s]\r\nk=00\r\nl=01\r\n" : NULL);
        if (!(i & 1))
            WritePrivateProfileStructA(copy(0, "s"), copy(1, "k"), data, 2, copy(2, ini));
        write("s", "k", NULL, sizes[i], ini);
        write("s", NULL, NULL, sizes[i], ini);
    }

    put("-- the rest of the file\r\n");
    fresh("\r\n; first\r\n\r\n[a]\r\nk=1\r\n\r\n\r\n[b]\r\n; second\r\nk = 2 \r\n\r\nl=3\r\n\r\n");
    write("b", "k", data, 1, ini);
    write("a", "m", data, 1, ini);
    write("b", "m", data, 1, ini);
    write("c", "m", data, 1, ini);
    write("a", NULL, NULL, 0, ini);
    fresh("[a]\r\nk=1\r\n[b]\r\nk=2");
    write("a", "k", data, 1, ini);
    write("b", "l", data, 1, ini);

    put("-- wide\r\n");
    SetLastError(777);
    r = WritePrivateProfileStructW(wide, wide, data, 4, wide);
    wsprintfA(line, "WritePrivateProfileStructW: %d, error %u\r\n", r, GetLastError());
    put(line);
    SetLastError(777);
    r = GetPrivateProfileStructW(wide, wide, got, 4, wide);
    wsprintfA(line, "GetPrivateProfileStructW: %d, error %u\r\n", r, GetLastError());
    put(line);
    /* This one ends the program with a page fault. */
    put("-- no buffer\r\n");
    fresh(NULL);
    write("s", "k", data, 4, ini);
    write("s", "zero", data, 0, ini);
    read("s", "gone", NULL, 4, ini);
    read("s", "k", NULL, 3, ini);
    read("s", "zero", NULL, 0, ini);
    read("s", "k", NULL, 4, ini);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
