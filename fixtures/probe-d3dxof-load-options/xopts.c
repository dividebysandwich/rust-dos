/* D3DXOF probe (C2): which bits of IDirectXFile::CreateEnumObject's load
 * options Windows 98 SE's D3DXOF reads. Each source (a file, a resource
 * of this program, memory, an IStream, URLs) is opened with its own
 * option, with the bits above the low 4 set, and with other sources' bits
 * added; then resource names and types that can't be read, and URLs of
 * several forms. A windowed program with no window, no C runtime; its log
 * is C:\XOPTS\XOPTS.TXT, flushed after each line, ending with "done". */
#define COBJMACROS
#include <windows.h>
#include <initguid.h>
#include <dxfile.h>
#include <stdarg.h>
#include <objbase.h>

static HANDLE out;

void *memset(void *d, int c, unsigned n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static void say(const char *text, ...)
{
    char line[512];
    va_list args;
    DWORD n;

    va_start(args, text);
    n = wvsprintfA(line, text, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

static void memcpy_(void *d, const void *s, unsigned n)
{
    char *p = d;
    const char *q = s;
    while (n--)
        *p++ = *q++;
}

/* Logs Windows' version and d3dxof.dll's file version. */
static void versions(void)
{
    OSVERSIONINFOA v;
    char path[MAX_PATH];
    BYTE info[4096];
    VS_FIXEDFILEINFO *fixed;
    UINT size;
    DWORD handle;

    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("Windows %lu.%lu build %lu", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF);
    GetSystemDirectoryA(path, sizeof path);
    lstrcatA(path, "\\d3dxof.dll");
    if (GetFileVersionInfoSizeA(path, &handle) <= sizeof info
        && GetFileVersionInfoA(path, 0, sizeof info, info)
        && VerQueryValueA(info, "\\", (void **)&fixed, &size))
    {
        WORD *translation;
        char key[64], *text;
        say("d3dxof.dll %lu.%lu.%lu.%lu", HIWORD(fixed->dwFileVersionMS),
            LOWORD(fixed->dwFileVersionMS), HIWORD(fixed->dwFileVersionLS),
            LOWORD(fixed->dwFileVersionLS));
        if (VerQueryValueA(info, "\\VarFileInfo\\Translation", (void **)&translation, &size)
            && size >= 4) {
            wsprintfA(key, "\\StringFileInfo\\%04X%04X\\FileVersion", translation[0],
                      translation[1]);
            say("  translation %04X%04X, FileVersion \"%s\"", translation[0], translation[1],
                VerQueryValueA(info, key, (void **)&text, &size) ? text : "(none)");
        }
    } else
        say("d3dxof.dll: no version");
    {
        HKEY key;
        char value[64];
        DWORD size = sizeof value;
        if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Microsoft\\DirectX", 0, KEY_READ, &key)
            == ERROR_SUCCESS) {
            if (RegQueryValueExA(key, "Version", NULL, NULL, (BYTE *)value, &size)
                == ERROR_SUCCESS)
                say("DirectX %s", value);
            RegCloseKey(key);
        }
    }
}

static char templates[] = "xof 0302txt 0064\n"
                          "template ProbeLeaf {\n"
                          "<5B3F7C2E-1D44-4A8B-9E21-6C0D3A5F8B11>\n"
                          "DWORD value;\n"
                          "}\n";
static char model[] = "xof 0302txt 0064\nProbeLeaf FromMemory { 3; }\n";

/* Opens the source with the options and reads its first object's name. */
static void open_with(IDirectXFile *x, const char *what, void *source, DWORD options)
{
    IDirectXFileEnumObject *e = (IDirectXFileEnumObject *)1;
    IDirectXFileData *data = NULL;
    char name[64];
    DWORD size = sizeof name;
    HRESULT hr;

    hr = IDirectXFile_CreateEnumObject(x, source, options, &e);
    if (FAILED(hr)) {
        say("  %s, options %08lX: %08lX, enumerator %s", what, options, hr,
            e == NULL ? "NULL" : e == (void *)1 ? "untouched" : "set");
        return;
    }
    hr = IDirectXFileEnumObject_GetNextDataObject(e, &data);
    name[0] = 0;
    if (SUCCEEDED(hr) && data) {
        IDirectXFileData_GetName(data, name, &size);
        IDirectXFileData_Release(data);
    }
    say("  %s, options %08lX: 0, first object %08lX \"%s\"", what, options, hr, name);
    IDirectXFileEnumObject_Release(e);
}

/* A child's unhandled exception ends it with the exception's code, with
 * no dialog, so the parent can log it. */
static LONG WINAPI ended(EXCEPTION_POINTERS *e)
{
    ExitProcess(e->ExceptionRecord->ExceptionCode);
    return EXCEPTION_EXECUTE_HANDLER;
}

/* A source that may make D3DXOF read memory that can't be read: NULL or
 * reserved memory under each source's bit, and a DXFILELOADMEMORY whose
 * lpMemory is reserved. Each runs in a child process (XOPTS.EXE N),
 * whose exit code is the call's result or the exception's code. */
static const DWORD risky_options[] = {0, 1, 2, 4, 8};

static DWORD risky(IDirectXFile *x, int n)
{
    IDirectXFileEnumObject *e = NULL;
    void *reserved = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_NOACCESS);
    DXFILELOADMEMORY memory;
    void *source;

    if (n < 5)
        source = NULL;
    else if (n < 10)
        source = reserved;
    else {
        memory.lpMemory = reserved;
        memory.dSize = 44;
        source = &memory;
    }
    return IDirectXFile_CreateEnumObject(x, source, n < 10 ? risky_options[n % 5] : 2, &e);
}

static void run_risky(void)
{
    static const char *what[] = {"NULL", "reserved memory", "a DXFILELOADMEMORY with reserved lpMemory"};
    char cmd[MAX_PATH + 8];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD code;
    int n;

    say("Sources that can't be read (a child process each; C0000005 is an access violation):");
    for (n = 0; n < 11; n++) {
        GetModuleFileNameA(NULL, cmd, MAX_PATH);
        wsprintfA(cmd + lstrlenA(cmd), " %d", n);
        memset(&si, 0, sizeof si);
        si.cb = sizeof si;
        if (!CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            say("  case %d: CreateProcess failed %lu", n, GetLastError());
            continue;
        }
        if (WaitForSingleObject(pi.hProcess, 30000) != WAIT_OBJECT_0) {
            TerminateProcess(pi.hProcess, 0);
            say("  %s, options %08lX: still running after 30 s", what[n / 5],
                n < 10 ? risky_options[n % 5] : 2);
        } else {
            GetExitCodeProcess(pi.hProcess, &code);
            say("  %s, options %08lX: %08lX", what[n / 5], n < 10 ? risky_options[n % 5] : 2,
                code);
        }
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
}

/* The argument after the program's name, or -1. */
static int child_case(void)
{
    char *p = GetCommandLineA();
    int n = 0;

    if (*p == '"') {
        for (p++; *p && *p != '"'; p++)
            ;
        if (*p)
            p++;
    } else {
        while (*p && *p != ' ')
            p++;
    }
    while (*p == ' ')
        p++;
    if (*p < '0' || *p > '9')
        return -1;
    while (*p >= '0' && *p <= '9')
        n = n * 10 + *p++ - '0';
    return n;
}

void start(void)
{
    HRESULT(WINAPI * create)(IDirectXFile **);
    IDirectXFile *x = NULL;
    DXFILELOADMEMORY memory;
    DXFILELOADRESOURCE resource;
    HMODULE dll;
    HANDLE f;
    DWORD n;
    static char file_text[] = "xof 0302txt 0064\nProbeLeaf FromFile { 3; }\n";
    static const DWORD high = 0xFFFFFFF0;
    int child = child_case();

    if (child >= 0) {
        SetUnhandledExceptionFilter(ended);
        dll = LoadLibraryA("d3dxof.dll");
        create = dll ? (void *)GetProcAddress(dll, "DirectXFileCreate") : NULL;
        if (!create || FAILED(create(&x)) || !x)
            ExitProcess(1);
        ExitProcess(risky(x, child));
    }
    CreateDirectoryA("C:\\XOPTS", NULL);
    out = CreateFileA("C:\\XOPTS\\XOPTS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    f = CreateFileA("C:\\XOPTS\\PROBE.X", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                    FILE_ATTRIBUTE_NORMAL, NULL);
    WriteFile(f, file_text, sizeof file_text - 1, &n, NULL);
    CloseHandle(f);

    versions();
    dll = LoadLibraryA("d3dxof.dll");
    create = dll ? (void *)GetProcAddress(dll, "DirectXFileCreate") : NULL;
    if (!create || FAILED(create(&x)) || !x) {
        say("no DirectXFileCreate");
        goto end;
    }
    say("RegisterTemplates: %08lX",
        IDirectXFile_RegisterTemplates(x, templates, sizeof templates - 1));
    say("URLs before CoInitialize:");
    open_with(x, "file:///C:/XOPTS/PROBE.X", "file:///C:/XOPTS/PROBE.X", 8);
    open_with(x, "C:\\XOPTS\\PROBE.X", "C:\\XOPTS\\PROBE.X", 8);
    open_with(x, "http://127.0.0.1/PROBE.X", "http://127.0.0.1/PROBE.X", 8);
    CoInitialize(NULL);

    memory.lpMemory = model;
    memory.dSize = sizeof model - 1;
    resource.hModule = GetModuleHandleA(NULL);
    resource.lpName = MAKEINTRESOURCEA(300);
    resource.lpType = (LPCSTR)RT_RCDATA;

    say("From a file (C:\\XOPTS\\PROBE.X):");
    open_with(x, "file", "C:\\XOPTS\\PROBE.X", DXFILELOAD_FROMFILE);
    open_with(x, "file", "C:\\XOPTS\\PROBE.X", high | DXFILELOAD_FROMFILE);
    open_with(x, "file", "C:\\XOPTS\\PROBE.X", 0x10);
    say("From a resource of this program (RCDATA 300):");
    open_with(x, "resource", &resource, DXFILELOAD_FROMRESOURCE);
    open_with(x, "resource", &resource, high | DXFILELOAD_FROMRESOURCE);
    open_with(x, "resource", &resource, 0x10 | DXFILELOAD_FROMRESOURCE);
    open_with(x, "resource", &resource, DXFILELOAD_FROMRESOURCE | DXFILELOAD_FROMMEMORY);
    say("From memory:");
    open_with(x, "memory", &memory, DXFILELOAD_FROMMEMORY);
    open_with(x, "memory", &memory, high | DXFILELOAD_FROMMEMORY);
    open_with(x, "memory", &memory, 0x10 | DXFILELOAD_FROMMEMORY);
    open_with(x, "memory", &memory, DXFILELOAD_FROMMEMORY | DXFILELOAD_FROMRESOURCE);
    open_with(x, "memory", &memory, DXFILELOAD_FROMMEMORY | DXFILELOAD_FROMSTREAM);
    open_with(x, "memory", &memory, 0x7);
    open_with(x, "resource", &resource, 0x5);
    open_with(x, "resource", &resource, 0x7);
    open_with(x, "memory", &memory, 0x5);
    {
        HGLOBAL h = GlobalAlloc(GMEM_MOVEABLE, sizeof model - 1);
        IStream *stream = NULL;
        static const DWORD stream_options[] = {4, 0xFFFFFFF4, 0x14, 0xC, 0x5, 0x6};
        int i;
        memcpy_(GlobalLock(h), model, sizeof model - 1);
        GlobalUnlock(h);
        say("From a stream (CreateStreamOnHGlobal), and memory with the URL's bit:");
        if (FAILED(CreateStreamOnHGlobal(h, FALSE, &stream)) || !stream) {
            say("  no stream");
        } else {
            for (i = 0; i < 6; i++) {
                LARGE_INTEGER zero = {{0, 0}};
                ULARGE_INTEGER at;
                ULONG refs;
                IStream_Seek(stream, zero, STREAM_SEEK_SET, NULL);
                open_with(x, "stream", stream, stream_options[i]);
                IStream_Seek(stream, zero, STREAM_SEEK_CUR, &at);
                IStream_AddRef(stream);
                refs = IStream_Release(stream);
                say("    the stream after it: position %lu, references %lu", at.u.LowPart, refs);
            }
            IStream_Release(stream);
        }
    }
    open_with(x, "memory", &memory, 0xA);
    open_with(x, "memory", &memory, 0xE);
    open_with(x, "resource", &resource, 0x9);
    say("The resource's bit with the URL's and others:");
    open_with(x, "resource", &resource, 0xB);
    open_with(x, "resource", &resource, 0xD);
    open_with(x, "resource", &resource, 0xF);
    open_with(x, "memory", &memory, 0xB);
    open_with(x, "memory", &memory, 0xD);
    open_with(x, "memory", &memory, 0xF);
    say("A resource name that can't be read, and one that isn't there:");
    {
        /* Reserved and not committed, so reading it faults. */
        DXFILELOADRESOURCE bad = resource;
        bad.lpName = VirtualAlloc(NULL, 0x10000, MEM_RESERVE, PAGE_NOACCESS);
        say("  reserved name pointer readable: %s",
            !bad.lpName ? "none reserved" : IsBadReadPtr(bad.lpName, 1) ? "no" : "yes");
        open_with(x, "resource, reserved name pointer", &bad, DXFILELOAD_FROMRESOURCE);
        bad.lpType = bad.lpName;
        bad.lpName = MAKEINTRESOURCEA(300);
        open_with(x, "resource, reserved type pointer", &bad, DXFILELOAD_FROMRESOURCE);
        bad.lpType = (LPCSTR)RT_RCDATA;
        bad.lpName = "NOPE";
        open_with(x, "resource, name \"NOPE\"", &bad, DXFILELOAD_FROMRESOURCE);
    }
    say("URLs of the file C:\\XOPTS\\PROBE.X:");
    {
        static const char *urls[] = {"file:///C:/XOPTS/PROBE.X", "file://C:\\XOPTS\\PROBE.X",
                                     "C:\\XOPTS\\PROBE.X"};
        static const DWORD url_options[] = {8, 0x18, 0xFFFFFFF8};
        int i, j;
        for (i = 0; i < 3; i++)
            for (j = 0; j < 3; j++)
                open_with(x, urls[i], (void *)urls[i], url_options[j]);
        open_with(x, "file:///C:/XOPTS/NONE.X", "file:///C:/XOPTS/NONE.X", 8);
        open_with(x, "C:\\XOPTS\\NONE.X", "C:\\XOPTS\\NONE.X", 8);
        open_with(x, "FILE:///C:/XOPTS/PROBE.X", "FILE:///C:/XOPTS/PROBE.X", 8);
        open_with(x, "file:///C:/XOPTS/PROBE%2EX", "file:///C:/XOPTS/PROBE%2EX", 8);
        open_with(x, "file:C:\\XOPTS\\PROBE.X", "file:C:\\XOPTS\\PROBE.X", 8);
        open_with(x, "\\XOPTS\\PROBE.X", "\\XOPTS\\PROBE.X", 8);
        open_with(x, "http://127.0.0.1/PROBE.X", "http://127.0.0.1/PROBE.X", 8);
    }
    say("More URL forms, with C:\\XOPTS the current folder:");
    say("  SetCurrentDirectory: %d", SetCurrentDirectoryA("C:\\XOPTS"));
    {
        static const char *urls[] = {
            "PROBE.X",
            "C:\\XOPTS\\PROBE%2EX",
            "file:/C:/XOPTS/PROBE.X",
            "file:////C:/XOPTS/PROBE.X",
            "file://localhost/C:/XOPTS/PROBE.X",
            "file:///C|/XOPTS/PROBE.X",
            "file:///C:/XOPTS/PROBE.X?x=1",
            "file:///C:/XOPTS/PROBE.X#x",
            "file:///C:/XOPTS/PROBE%2GX",
            "file:///C:/XOPTS/",
            "https://127.0.0.1/PROBE.X",
            "ftp://127.0.0.1/PROBE.X",
            "gopher://127.0.0.1/PROBE.X",
            "http://probe.invalid/PROBE.X",
            "res://XOPTS.EXE/300",
            "\\\\PROBE\\SHARE\\PROBE.X",
        };
        int i;
        for (i = 0; i < (int)(sizeof urls / sizeof urls[0]); i++)
            open_with(x, urls[i], (void *)urls[i], 8);
    }
    say("Names with # and %%, plain paths and localhost:");
    {
        static const char *names[] = {"C:\\XOPTS\\A#B.X", "C:\\XOPTS\\A%2GB.X"};
        static const char *urls[] = {
            "file:///C:/XOPTS/A#B.X",
            "C:\\XOPTS\\A#B.X",
            "file:///C:/XOPTS/A%2GB.X",
            "C:\\XOPTS\\A%2GB.X",
            "C:\\XOPTS\\PROBE.X?x=1",
            "C|\\XOPTS\\PROBE.X",
            "C:PROBE.X",
            "file:C:PROBE.X",
            "file:localhost/C:/XOPTS/PROBE.X",
            "file:///localhost/C:/XOPTS/PROBE.X",
            "file://LOCALHOST/C:/XOPTS/PROBE.X",
            "localhost/C:/XOPTS/PROBE.X",
            "res://XOPTS.EXE/#10/#300",
            "res://C:\\XOPTS\\XOPTS.EXE/#10/#300",
            "about:blank",
        };
        int i;
        for (i = 0; i < 2; i++) {
            f = CreateFileA(names[i], GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                            FILE_ATTRIBUTE_NORMAL, NULL);
            say("  %s written: %s", names[i], f == INVALID_HANDLE_VALUE ? "no" : "yes");
            WriteFile(f, file_text, sizeof file_text - 1, &n, NULL);
            CloseHandle(f);
        }
        for (i = 0; i < (int)(sizeof urls / sizeof urls[0]); i++)
            open_with(x, urls[i], (void *)urls[i], 8);
    }
    say("localhost, | and escapes:");
    {
        static const char *names[] = {"C:\\XOPTS\\A%G2B.X", "C:\\XOPTS\\B%41.X",
                                      "C:\\XOPTS\\T%", "C:\\XOPTS\\T%4"};
        static const char *urls[] = {
            "file:/localhost/C:/XOPTS/PROBE.X",
            "file:////localhost/C:/XOPTS/PROBE.X",
            "file://localhost\\C:\\XOPTS\\PROBE.X",
            "file:C|\\XOPTS\\PROBE.X",
            "file:/C|/XOPTS/PROBE.X",
            "file://C|/XOPTS/PROBE.X",
            "file://localhost/C|/XOPTS/PROBE.X",
            "file:///C%7C/XOPTS/PROBE.X",
            "C%3A\\XOPTS\\PROBE.X",
            "file:///C%3A/XOPTS/PROBE.X",
            "file:///C:%5CXOPTS%5CPROBE.X",
            "file:///C:/XOPTS/PROBE.X%00x",
            "file:///C:/XOPTS/PROBE.X%3Fx",
            "C:\\XOPTS\\PROBE.X%3Fx",
            "C:\\XOPTS\\A%G2B.X",
            "file:///C:/XOPTS/A%G2B.X",
            "C:\\XOPTS\\B%41.X",
            "file:///C:/XOPTS/B%41.X",
            "C:\\XOPTS\\T%",
            "file:///C:/XOPTS/T%",
            "C:\\XOPTS\\T%4",
            "file:///C:/XOPTS/T%4",
        };
        int i;
        for (i = 0; i < 4; i++) {
            f = CreateFileA(names[i], GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                            FILE_ATTRIBUTE_NORMAL, NULL);
            say("  %s written: %s", names[i], f == INVALID_HANDLE_VALUE ? "no" : "yes");
            WriteFile(f, file_text, sizeof file_text - 1, &n, NULL);
            CloseHandle(f);
        }
        say("  C:\\XOPTS\\BA.X there: %s",
            GetFileAttributesA("C:\\XOPTS\\BA.X") == 0xFFFFFFFF ? "no" : "yes");
        for (i = 0; i < (int)(sizeof urls / sizeof urls[0]); i++)
            open_with(x, urls[i], (void *)urls[i], 8);
        f = CreateFileA("C:\\XOPTS\\BA.X", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                        FILE_ATTRIBUTE_NORMAL, NULL);
        say("  C:\\XOPTS\\BA.X written: %s", f == INVALID_HANDLE_VALUE ? "no" : "yes");
        WriteFile(f, file_text, sizeof file_text - 1, &n, NULL);
        CloseHandle(f);
        open_with(x, "C:\\XOPTS\\B%41.X", "C:\\XOPTS\\B%41.X", 8);
        open_with(x, "file:///C:/XOPTS/B%41.X", "file:///C:/XOPTS/B%41.X", 8);
    }
    say("Bit 4 with a name only a URL reads, and a missing name:");
    {
        static const unsigned opts[] = {0x10, 0xFFFFFFF0};
        int i;
        for (i = 0; i < 2; i++) {
            open_with(x, "file:///C:/XOPTS/PROBE.X", "file:///C:/XOPTS/PROBE.X", opts[i]);
            open_with(x, "C:\\XOPTS\\NOPE.X", "C:\\XOPTS\\NOPE.X", opts[i]);
        }
    }
    say("A URL with the stream's bit:");
    open_with(x, "file:///C:/XOPTS/PROBE.X", "file:///C:/XOPTS/PROBE.X", 0xC);
    open_with(x, "file:///C:/XOPTS/PROBE.X", "file:///C:/XOPTS/PROBE.X", 0x1C);
    open_with(x, "file:///C:/XOPTS/PROBE.X", "file:///C:/XOPTS/PROBE.X", 0xFFFFFFFC);
    run_risky();
    IDirectXFile_Release(x);
end:
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
