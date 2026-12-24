/* VIEWBACK.EXE: which pages of a file's view Windows writes to the file,
   and when: with FlushViewOfFile, UnmapViewOfFile and the end of the
   process, and with several views, one after another too. A page that the view only read, and that WriteFile changed
   since, shows it: it keeps WriteFile's bytes unless the view's page is
   written over them. Works in C:\VIEWBACK and logs to
   C:\VIEWBACK\OUT.TXT. Built without the C library (build.sh). */
#include <windows.h>

#define PAGES 8
#define SIZE (PAGES * 0x1000 - 0x800)

static HANDLE out;
static char text[1024];
static BYTE file[PAGES * 0x1000];

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    FlushFileBuffers(out);
}

/* A file whose page n is the letter 'a' + n throughout. */
static void make(const char *name)
{
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    DWORD i, n;
    for (i = 0; i < SIZE; i++)
        file[i] = 'a' + i / 0x1000;
    WriteFile(f, file, SIZE, &n, NULL);
    CloseHandle(f);
}

/* What differs in the file from what `make` wrote, read with a handle of
   its own. */
static void show(const char *what, const char *name)
{
    HANDLE f = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                           OPEN_EXISTING, 0, NULL);
    DWORD i, n = 0;
    char *o = text;
    ReadFile(f, file, SIZE, &n, NULL);
    CloseHandle(f);
    o += wsprintfA(o, "  %s:", what);
    for (i = 0; i < n; i++)
        if (file[i] != 'a' + i / 0x1000)
            o += wsprintfA(o, " %X=%c", i, file[i]);
    if (n != SIZE)
        o += wsprintfA(o, " (%u bytes read)", n);
    wsprintfA(o, "\r\n");
    put(text);
}

static HANDLE f, m;
static volatile BYTE *view;

static void open_view(const char *name)
{
    volatile BYTE sum = 0;
    DWORD i;
    make(name);
    f = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                    OPEN_EXISTING, 0, NULL);
    m = CreateFileMappingA(f, NULL, PAGE_READWRITE, 0, 0, NULL);
    view = MapViewOfFile(m, FILE_MAP_WRITE, 0, 0, 0);
    for (i = 0; i < PAGES; i++)
        sum += view[i * 0x1000];
}

/* One letter at `at` by WriteFile. */
static void by_file(DWORD at, char c)
{
    DWORD n;
    SetFilePointer(f, at, NULL, FILE_BEGIN);
    WriteFile(f, &c, 1, &n, NULL);
}

/* Page 1 is changed by WriteFile, 3 by the view, 5 by the view and then
   WriteFile, 6 by WriteFile and then the view, 7 (the last, half a page)
   by the view. */
static void change(void)
{
    by_file(0x1010, 'W');
    view[0x3010] = 'V';
    view[0x5010] = 'V';
    by_file(0x5020, 'W');
    by_file(0x6020, 'W');
    view[0x6010] = 'V';
    view[0x7010] = 'V';
    wsprintfA(text, "  the view has %c at 1010, %c at 5020, %c at 6020\r\n", view[0x1010],
              view[0x5020], view[0x6020]);
    put(text);
}

static void done(void)
{
    if (view)
        UnmapViewOfFile((void *)view);
    CloseHandle(m);
    CloseHandle(f);
}

void start(void)
{
    static STARTUPINFOA si;
    static PROCESS_INFORMATION pi;
    static char program[] = "C:\\VIEWBACK\\VIEWBACK.EXE";
    volatile BYTE *second;
    DWORD was;
    BOOL ok;
    int i;
    CreateDirectoryA("C:\\VIEWBACK", NULL);
    if (lstrlenA(GetCommandLineA()) && GetFileAttributesA("C:\\VIEWBACK\\CHILD") != ~0u) {
        /* The second process: ends with its view and handles there. */
        out = CreateFileA("C:\\VIEWBACK\\OUT.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                          NULL, OPEN_EXISTING, 0, NULL);
        SetFilePointer(out, 0, NULL, FILE_END);
        open_view("C:\\VIEWBACK\\END.DAT");
        change();
        if (GetFileAttributesA("C:\\VIEWBACK\\KILL") != ~0u) {
            CreateDirectoryA("C:\\VIEWBACK\\READY", NULL);
            Sleep(60000);
        }
        ExitProcess(0);
    }
    out = CreateFileA("C:\\VIEWBACK\\OUT.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                      NULL, CREATE_ALWAYS, 0, NULL);

    put("-- unmap\r\n");
    open_view("C:\\VIEWBACK\\UNMAP.DAT");
    change();
    show("before", "C:\\VIEWBACK\\UNMAP.DAT");
    UnmapViewOfFile((void *)view);
    view = NULL;
    show("after UnmapViewOfFile", "C:\\VIEWBACK\\UNMAP.DAT");
    done();
    show("after CloseHandle", "C:\\VIEWBACK\\UNMAP.DAT");

    put("-- flush\r\n");
    open_view("C:\\VIEWBACK\\FLUSH.DAT");
    change();
    ok = FlushViewOfFile((void *)view, 0);
    wsprintfA(text, "  FlushViewOfFile: %d\r\n", ok);
    put(text);
    show("after it", "C:\\VIEWBACK\\FLUSH.DAT");
    by_file(0x3020, 'W');
    view[0x7020] = 'V';
    done();
    show("with W at 3020, V at 7020, unmapped", "C:\\VIEWBACK\\FLUSH.DAT");

    put("-- flush of a range\r\n");
    open_view("C:\\VIEWBACK\\RANGE.DAT");
    view[0x1010] = 'V';
    view[0x2010] = 'V';
    view[0x4010] = 'V';
    by_file(0x2020, 'W');
    by_file(0x4020, 'W');
    FlushViewOfFile((void *)(view + 0x2000), 0x1000);
    show("2000h to 3000h", "C:\\VIEWBACK\\RANGE.DAT");
    done();
    show("unmapped", "C:\\VIEWBACK\\RANGE.DAT");

    put("-- flush of ranges that aren't whole pages\r\n");
    open_view("C:\\VIEWBACK\\PARTS.DAT");
    for (i = 1; i < PAGES; i++)
        view[i * 0x1000 + 0x10] = 'V';
    ok = FlushViewOfFile((void *)(view + 0x1800), 0x900);
    wsprintfA(text, "  1800h to 2100h: %d\r\n", ok);
    put(text);
    show("after it", "C:\\VIEWBACK\\PARTS.DAT");
    ok = FlushViewOfFile((void *)(view + 0x5800), 0);
    wsprintfA(text, "  0 bytes from 5800h: %d\r\n", ok);
    put(text);
    show("after it", "C:\\VIEWBACK\\PARTS.DAT");
    ok = FlushViewOfFile((void *)(view + 0x4000), 0x100000);
    wsprintfA(text, "  100000h bytes from 4000h: %d\r\n", ok);
    put(text);
    show("after it", "C:\\VIEWBACK\\PARTS.DAT");
    done();
    show("unmapped", "C:\\VIEWBACK\\PARTS.DAT");

    put("-- two views, the second of 2000h bytes\r\n");
    open_view("C:\\VIEWBACK\\TWO.DAT");
    second = MapViewOfFile(m, FILE_MAP_WRITE, 0, 0, 0x2000);
    put(second == view ? "  at the same address\r\n" : "  at another address\r\n");
    view[0x1010] = 'V';
    view[0x4010] = 'V';
    FlushViewOfFile((void *)second, 0);
    show("0 bytes of the second flushed", "C:\\VIEWBACK\\TWO.DAT");
    view[0x1020] = 'V';
    view[0x5010] = 'V';
    UnmapViewOfFile((void *)second);
    show("one view unmapped", "C:\\VIEWBACK\\TWO.DAT");
    done();
    show("both unmapped", "C:\\VIEWBACK\\TWO.DAT");

    put("-- mapped again with the same handle\r\n");
    open_view("C:\\VIEWBACK\\AGAIN.DAT");
    view[0x3010] = 'V';
    UnmapViewOfFile((void *)view);
    by_file(0x1010, 'W');
    by_file(0x2010, 'W');
    by_file(0x3020, 'W');
    view = MapViewOfFile(m, FILE_MAP_WRITE, 0, 0, 0);
    wsprintfA(text, "  the new view has %c at 1010, %c at 2010, %c at 3020\r\n", view[0x1010],
              view[0x2010], view[0x3020]);
    put(text);
    view[0x1030] = 'V';
    done();
    show("page 1 written, unmapped", "C:\\VIEWBACK\\AGAIN.DAT");

    put("-- protected since\r\n");
    open_view("C:\\VIEWBACK\\PROT.DAT");
    view[0x2010] = 'V';
    view[0x3010] = 'V';
    ok = VirtualProtect((void *)(view + 0x2000), 0x1000, PAGE_READONLY, &was);
    ok = ok << 1 | VirtualProtect((void *)(view + 0x3000), 0x1000, PAGE_NOACCESS, &was);
    wsprintfA(text, "  VirtualProtect: %d\r\n", ok);
    put(text);
    done();
    show("unmapped", "C:\\VIEWBACK\\PROT.DAT");

    put("-- the end of the process\r\n");
    CreateDirectoryA("C:\\VIEWBACK\\CHILD", NULL);
    si.cb = sizeof si;
    CreateProcessA(NULL, program, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
    WaitForSingleObject(pi.hProcess, 30000);
    SetFilePointer(out, 0, NULL, FILE_END);
    show("after ExitProcess", "C:\\VIEWBACK\\END.DAT");

    CreateDirectoryA("C:\\VIEWBACK\\KILL", NULL);
    CreateProcessA(NULL, program, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
    while (GetFileAttributesA("C:\\VIEWBACK\\READY") == ~0u)
        Sleep(100);
    TerminateProcess(pi.hProcess, 0);
    WaitForSingleObject(pi.hProcess, 30000);
    SetFilePointer(out, 0, NULL, FILE_END);
    show("after TerminateProcess", "C:\\VIEWBACK\\END.DAT");
    RemoveDirectoryA("C:\\VIEWBACK\\READY");
    RemoveDirectoryA("C:\\VIEWBACK\\KILL");
    RemoveDirectoryA("C:\\VIEWBACK\\CHILD");
    put("done\r\n");
    ExitProcess(0);
}
