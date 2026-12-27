/* WFILE.EXE: what MSVCRT's 64-bit _stat calls and its wide file calls
   answer. Works in C:\WFILEDIR, which it makes. Logs C:\WFILE.LOG. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef int(__cdecl *call1)(void *);
typedef int(__cdecl *call2)(void *, void *);
typedef int(__cdecl *callm)(void *, int);
typedef int(__cdecl *callf)(int, void *);
typedef void *(__cdecl *full)(void *, void *, int);
typedef void *(__cdecl *dcwd)(int, void *, int);
typedef void *(__cdecl *envf)(void *);
typedef int *(__cdecl *addr)(void);
typedef int(__cdecl *openf)(const char *, int, ...);

static FILE *out;
static HMODULE crt;
static int *err;
static unsigned long *doserr;

static FARPROC get(const char *name)
{
    FARPROC f = GetProcAddress(crt, name);
    if (!f)
        fprintf(out, "%s missing\n", name);
    return f;
}

static void clear(void)
{
    *err = 0;
    *doserr = 0;
    SetLastError(0);
}

static void end(void)
{
    DWORD last = GetLastError();
    fprintf(out, " errno %d doserrno %lu last %lu\n", *err, *doserr, last);
}

static WCHAR *wide(const char *s, WCHAR *w)
{
    int i = 0;
    while ((w[i] = (BYTE)s[i]) != 0)
        ++i;
    return w;
}

static void bytes(const BYTE *b, int n)
{
    int i;
    for (i = 0; i < n; ++i)
        fprintf(out, "%s%02X", i % 4 ? "" : " ", b[i]);
}

static void stats(const char *name, int w, int size)
{
    static const char *paths[] = {
        "C:\\WFILEDIR\\A.TXT", "a.txt", "C:\\WFILEDIR\\RO.TXT", "C:\\WFILEDIR\\P.EXE",
        "C:\\WFILEDIR\\long name.text", "C:\\WFILEDIR\\SUB", "C:\\WFILEDIR\\SUB\\", "C:\\", "C:",
        "\\", ".", "", "C:\\WFILEDIR\\NONE", "C:\\NODIR\\X", "C:\\WFILEDIR\\*.TXT",
        "C:/WFILEDIR/A.TXT", "Z:\\X", "NUL"};
    call2 f = (call2)get(name);
    int i, r;
    BYTE b[64];
    WCHAR u[64];
    if (!f)
        return;
    for (i = 0; i < sizeof paths / sizeof *paths; ++i) {
        memset(b, 0xCC, sizeof b);
        clear();
        r = f(w ? (void *)wide(paths[i], u) : (void *)paths[i], b);
        fprintf(out, "%s '%s' = %d", name, paths[i], r);
        end();
        if (r == 0) {
            fprintf(out, "   ");
            bytes(b, size);
            fprintf(out, "\n");
        }
    }
    if (w) {
        WCHAR odd[] = {'C', ':', '\\', 'W', 'F', 'I', 'L', 'E', 'D', 'I', 'R', '\\', 0x3B1, 0};
        clear();
        r = f(odd, b);
        fprintf(out, "%s of a Greek letter = %d", name, r);
        end();
    }
}

static void fstats(const char *name, int size)
{
    callf f = (callf)get(name);
    openf op = (openf)get("_open");
    call1 cl = (call1)get("_close");
    static const char *files[] = {"A.TXT", "RO.TXT", "P.EXE", "NUL"};
    int i, fd, r;
    BYTE b[64];
    if (!f)
        return;
    for (i = 0; i < 6; ++i) {
        fd = i < 4 ? op(files[i], 0x8000) : i == 4 ? 60 : -1;
        memset(b, 0xCC, sizeof b);
        clear();
        r = f(fd, b);
        fprintf(out, "%s of %s = %d", name, i < 4 ? files[i] : i == 4 ? "60" : "-1", r);
        end();
        if (r == 0) {
            fprintf(out, "   ");
            if (i == 3) /* the descriptor's number depends on the program */
                fprintf(out, " dev %s rdev %s,", *(int *)b == fd ? "fd" : "other",
                        *(int *)(b + 16) == fd ? "fd" : "other");
            bytes(b + (i == 3 ? 4 : 0), i == 3 ? 12 : size);
            fprintf(out, "\n");
        }
        if (i < 4)
            cl((void *)fd);
    }
}

static void access(const char *name, int w)
{
    static const char *paths[] = {"A.TXT", "RO.TXT", "SUB", "C:\\", "NONE", "C:\\NODIR\\X", "", "*.TXT"};
    static const int modes[] = {0, 1, 2, 4, 6, 8};
    callm f = (callm)get(name);
    int i, m, r;
    WCHAR u[64];
    if (!f)
        return;
    for (i = 0; i < sizeof paths / sizeof *paths; ++i)
        for (m = 0; m < sizeof modes / sizeof *modes; ++m) {
            clear();
            r = f(w ? (void *)wide(paths[i], u) : (void *)paths[i], modes[m]);
            fprintf(out, "%s '%s' %d = %d", name, paths[i], modes[m], r);
            end();
        }
}

static void text(const void *p, int w)
{
    if (!p)
        fprintf(out, "0");
    else if (w)
        fprintf(out, "'%ls'", (const WCHAR *)p);
    else
        fprintf(out, "'%s'", (const char *)p);
}

static void fulls(const char *name, int w)
{
    static const char *paths[] = {"A.TXT", "..\\X", "C:\\a\\..\\b\\.\\c", "C:", "", "\\X", "C:Y",
                                  "sub/z", "D:Q", "Z:Q", "C:\\DIR\\", "a. "};
    static const int sizes[] = {260, 16, 15, 14, 3, 1, 0};
    full f = (full)get(name);
    BYTE b[600];
    WCHAR u[64];
    void *r;
    int i;
    if (!f)
        return;
    for (i = 0; i < sizeof paths / sizeof *paths; ++i) {
        clear();
        r = f(b, w ? (void *)wide(paths[i], u) : (void *)paths[i], 260);
        fprintf(out, "%s '%s' %s ", name, paths[i], r == b ? "in place" : "=");
        text(r, w);
        end();
    }
    for (i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        memset(b, 0xCC, sizeof b);
        clear();
        r = f(b, w ? (void *)wide("A.TXT", u) : (void *)"A.TXT", sizes[i]);
        fprintf(out, "%s of 17 characters in %d ", name, sizes[i]);
        text(r, w);
        end();
        clear();
        r = f(0, w ? (void *)wide("A.TXT", u) : (void *)"A.TXT", sizes[i]);
        fprintf(out, "%s without a buffer, %d ", name, sizes[i]);
        text(r, w);
        end();
    }
    clear();
    r = f(b, 0, 260);
    fprintf(out, "%s of no path ", name);
    text(r, w);
    end();
}

static void cwds(const char *name, int w)
{
    static const int drives[] = {0, 3, 4, 26, 27, -1};
    static const int sizes[] = {260, 12, 11, 1, 0};
    dcwd f = (dcwd)get(name);
    BYTE b[600];
    void *r;
    int i;
    if (!f)
        return;
    for (i = 0; i < sizeof drives / sizeof *drives; ++i) {
        clear();
        r = f(drives[i], b, 260);
        fprintf(out, "%s %d %s ", name, drives[i], r == b ? "in place" : "=");
        text(r, w);
        end();
    }
    for (i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        clear();
        r = f(0, b, sizes[i]);
        fprintf(out, "%s of 11 characters in %d ", name, sizes[i]);
        text(r, w);
        end();
        clear();
        r = f(0, 0, sizes[i]);
        fprintf(out, "%s without a buffer, %d ", name, sizes[i]);
        text(r, w);
        end();
    }
}

static void envs(const char *name, int w)
{
    static const char *names[] = {"WFILE", "wfile", "NOSUCH", "", "WFILE=1", "WFIL"};
    envf f = (envf)get(name);
    call1 put = (call1)get("_putenv"), wput = (call1)get("_wputenv");
    WCHAR u[64];
    int i, pass;
    if (!f)
        return;
    for (pass = 0; pass < 3; ++pass) {
        if (pass == 1 && put)
            fprintf(out, "_putenv %d\n", put("WFILE=second"));
        if (pass == 2 && wput)
            fprintf(out, "_wputenv %d\n", wput(wide("WFILE=third", u)));
        for (i = 0; i < sizeof names / sizeof *names; ++i) {
            clear();
            fprintf(out, "%s '%s' ", name, names[i]);
            text(f(w ? (void *)wide(names[i], u) : (void *)names[i]), w);
            end();
        }
    }
}

static void renames(const char *name, int w)
{
    static const char *pairs[][2] = {
        {"R1.TXT", "R2.TXT"}, {"R1.TXT", "R3.TXT"}, {"R2.TXT", "A.TXT"}, {"R2.TXT", "r2.txt"},
        {"R2.TXT", "C:\\NODIR\\X"}, {"SUB", "SUB2"}, {"SUB2\\", "SUB\\"}, {"R2.TXT", "R1.TXT"},
        {"", "X"}, {"A.TXT", ""}, {"A.TXT", "Z:\\A"}, {"A*.TXT", "B.TXT"}};
    call2 f = (call2)get(name);
    WCHAR u[64], v[64];
    int i, r;
    if (!f)
        return;
    for (i = 0; i < sizeof pairs / sizeof *pairs; ++i) {
        clear();
        r = f(w ? (void *)wide(pairs[i][0], u) : (void *)pairs[i][0],
              w ? (void *)wide(pairs[i][1], v) : (void *)pairs[i][1]);
        fprintf(out, "%s '%s' '%s' = %d", name, pairs[i][0], pairs[i][1], r);
        end();
    }
}

static void make(const char *name, const char *data, DWORD attributes)
{
    SYSTEMTIME st = {1999, 5, 0, 17, 10, 20, 30, 0};
    FILETIME ft;
    DWORD n;
    HANDLE h = CreateFile(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(h, data, strlen(data), &n, 0);
    SystemTimeToFileTime(&st, &ft);
    SetFileTime(h, &ft, &ft, &ft);
    CloseHandle(h);
    if (attributes)
        SetFileAttributes(name, attributes);
}

int main(void)
{
    out = fopen("C:\\WFILE.LOG", "w");
    CreateDirectory("C:\\WFILEDIR", 0);
    SetCurrentDirectory("C:\\WFILEDIR");
    CreateDirectory("SUB", 0);
    make("A.TXT", "hello", 0);
    make("RO.TXT", "read only", FILE_ATTRIBUTE_READONLY);
    make("P.EXE", "MZ", 0);
    make("long name.text", "long", 0);
    make("R1.TXT", "one", 0);
    SetEnvironmentVariable("WFILE", "first");
    crt = LoadLibrary("MSVCRT.DLL");
    err = ((addr)get("_errno"))();
    doserr = (unsigned long *)((addr)get("__doserrno"))();
    stats("_stat", 0, 36);
    stats("_wstat", 1, 36);
    stats("_stati64", 0, 48);
    stats("_wstati64", 1, 48);
    fstats("_fstat", 36);
    fstats("_fstati64", 48);
    access("_access", 0);
    access("_waccess", 1);
    fulls("_fullpath", 0);
    fulls("_wfullpath", 1);
    cwds("_getdcwd", 0);
    cwds("_wgetdcwd", 1);
    envs("getenv", 0);
    envs("_wgetenv", 1);
    renames("rename", 0);
    renames("_wrename", 1);
    SetFileAttributes("RO.TXT", 0);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
