/* What Windows 98 SE's own DLLs import, and what loading one brings.
   Part 1 reads the import table of each DLL in the system directory
   that rust-dos's src/win32/system_imports.rs has a row for, from the
   file, and lists the DLLs it names in table order. Part 2 starts this
   program again for each way of loading QUARTZ.DLL (LoadLibrary, as
   data, with DONT_RESOLVE_DLL_REFERENCES, through CoCreateInstance of
   the filter graph) and lists the modules the process gained, and for
   LoadLibrary those still there after FreeLibrary; whether MSVCRT.DLL
   loaded with DONT_RESOLVE_DLL_REFERENCES replaces the program's
   unhandled exception filter; what LoadLibrary of QUARTZ.DLL brings
   after a data load of it; and what loading NOTEPAD.EXE brings, with
   and without DONT_RESOLVE_DLL_REFERENCES. Appends to
   C:\IMPTAB\IMPTAB.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <tlhelp32.h>

static const char *const dlls[] = {
    "ADVAPI32.DLL", "ADVPACK.DLL",  "AMSTREAM.DLL", "AVIFIL32.DLL", "COMCTL32.DLL",
    "COMDLG32.DLL", "D3D8.DLL",     "D3D9.DLL",     "D3DRM.DLL",    "D3DXOF.DLL",
    "DCIMAN32.DLL", "DDRAW.DLL",    "DINPUT.DLL",   "DINPUT8.DLL",  "DMBAND.DLL",
    "DMCOMPOS.DLL", "DMIME.DLL",    "DMLOADER.DLL", "DMSTYLE.DLL",  "DMUSIC.DLL",
    "DPLAY.DLL",    "DPLAYX.DLL",   "DPNET.DLL",    "DSOUND.DLL",   "DXDIAGN.DLL",
    "GDI32.DLL",    "GLU32.DLL",    "IMAGEHLP.DLL", "LZ32.DLL",     "MPR.DLL",
    "MSACM32.DLL",  "MSIMG32.DLL",  "MSVCRT.DLL",   "MSVFW32.DLL",  "MSXML.DLL",
    "NETAPI32.DLL", "NTDLL.DLL",    "OLE32.DLL",    "OLEAUT32.DLL", "OLEDLG.DLL",
    "OLEPRO32.DLL", "OLESVR32.DLL", "OPENGL32.DLL", "QUARTZ.DLL",   "RICHED20.DLL",
    "RICHED32.DLL", "RPCRT4.DLL",   "SHELL32.DLL",  "SHFOLDER.DLL", "SHLWAPI.DLL",
    "TAPI32.DLL",   "USER32.DLL",   "VERSION.DLL",  "WININET.DLL",  "WINMM.DLL",
    "WNASPI32.DLL", "WOW32.DLL",    "WS2_32.DLL",   "WSOCK32.DLL",
    "SETUPAPI.DLL", "SHDOCVW.DLL",  "WINTRUST.DLL", "WINSPOOL.DRV",
    "KERNEL32.DLL", "IMM32.DLL",
};

static const GUID clsid_filter_graph = {
    0xE436EBB3, 0x524F, 0x11CE, {0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}};
static const GUID iid_graph_builder = {
    0x56A868A9, 0x0AD4, 0x11CE, {0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}};

static char line[2048];
static char *out = line;

/* Append what `out` holds to the log, and empty it. */
static void flush(void)
{
    DWORD written;
    HANDLE file = CreateFileA("C:\\IMPTAB\\IMPTAB.TXT", GENERIC_WRITE, 0, NULL, OPEN_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        SetFilePointer(file, 0, NULL, FILE_END);
        WriteFile(file, line, (DWORD)(out - line), &written, NULL);
        CloseHandle(file);
    }
    out = line;
}

/* The file offset of the RVA `rva` in the image at `base`, or 0. */
static DWORD offset_of(BYTE *base, IMAGE_NT_HEADERS *nt, DWORD rva)
{
    IMAGE_SECTION_HEADER *s = IMAGE_FIRST_SECTION(nt);
    WORD i;
    (void)base;
    for (i = 0; i < nt->FileHeader.NumberOfSections; i++, s++) {
        DWORD size = s->Misc.VirtualSize ? s->Misc.VirtualSize : s->SizeOfRawData;
        if (rva >= s->VirtualAddress && rva < s->VirtualAddress + size)
            return rva - s->VirtualAddress + s->PointerToRawData;
    }
    return 0;
}

static void imports_of(const char *name)
{
    char path[MAX_PATH];
    HANDLE file;
    DWORD size, got, dir;
    BYTE *image;
    IMAGE_DOS_HEADER *dos;
    IMAGE_NT_HEADERS *nt;
    IMAGE_IMPORT_DESCRIPTOR *d;
    GetSystemDirectoryA(path, MAX_PATH);
    lstrcatA(path, "\\");
    lstrcatA(path, name);
    out += wsprintfA(out, "%s:", name);
    file = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE) {
        out += wsprintfA(out, " (no file)\r\n");
        flush();
        return;
    }
    size = GetFileSize(file, NULL);
    image = VirtualAlloc(NULL, size, MEM_COMMIT, PAGE_READWRITE);
    if (image == NULL || !ReadFile(file, image, size, &got, NULL) || got != size) {
        out += wsprintfA(out, " (unreadable)\r\n");
        CloseHandle(file);
        flush();
        return;
    }
    CloseHandle(file);
    dos = (IMAGE_DOS_HEADER *)image;
    nt = (IMAGE_NT_HEADERS *)(image + dos->e_lfanew);
    dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress;
    if (dir != 0 && (dir = offset_of(image, nt, dir)) != 0) {
        for (d = (IMAGE_IMPORT_DESCRIPTOR *)(image + dir); d->Name != 0; d++) {
            DWORD at = offset_of(image, nt, d->Name);
            if (out - line > (int)sizeof line - 64)
                flush();
            out += wsprintfA(out, " %s", at ? (char *)(image + at) : "?");
        }
    }
    dir = nt->OptionalHeader.DataDirectory[13].VirtualAddress;
    if (dir != 0)
        out += wsprintfA(out, " (has delay imports)");
    out += wsprintfA(out, "\r\n");
    VirtualFree(image, 0, MEM_RELEASE);
    flush();
}

#define MAX_MODULES 128
static char names[MAX_MODULES][MAX_MODULE_NAME32 + 1];

/* The process's modules' names into `into`; their number. */
static int modules(char (*into)[MAX_MODULE_NAME32 + 1])
{
    MODULEENTRY32 m;
    int n = 0;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
    if (snap == INVALID_HANDLE_VALUE)
        return 0;
    m.dwSize = sizeof m;
    if (Module32First(snap, &m)) {
        do {
            lstrcpynA(into[n++], m.szModule, MAX_MODULE_NAME32 + 1);
        } while (n < MAX_MODULES && Module32Next(snap, &m));
    }
    CloseHandle(snap);
    return n;
}

/* The modules in the process now that weren't in `before`. */
static void gained(const char *what, char (*before)[MAX_MODULE_NAME32 + 1], int count)
{
    static char now[MAX_MODULES][MAX_MODULE_NAME32 + 1];
    int n = modules(now), i, j;
    out += wsprintfA(out, "%s:", what);
    for (i = 0; i < n; i++) {
        for (j = 0; j < count && lstrcmpiA(now[i], before[j]) != 0; j++)
            ;
        if (j == count)
            out += wsprintfA(out, " %s", now[i]);
    }
    out += wsprintfA(out, "\r\n");
    flush();
}

static LONG WINAPI mine(EXCEPTION_POINTERS *e)
{
    (void)e;
    return 0;
}

static void child(const char *mode)
{
    int count = modules(names);
    HMODULE m = NULL;
    if (lstrcmpA(mode, "com") == 0) {
        typedef HRESULT(WINAPI * init_fn)(void *);
        typedef HRESULT(WINAPI * create_fn)(const GUID *, void *, DWORD, const GUID *,
                                            void **);
        void *graph = NULL;
        HRESULT hr = E_FAIL;
        HMODULE ole = LoadLibraryA("OLE32.DLL");
        init_fn init = (init_fn)GetProcAddress(ole, "CoInitialize");
        create_fn create = (create_fn)GetProcAddress(ole, "CoCreateInstance");
        if (init != NULL)
            init(NULL);
        count = modules(names);
        /* CLSCTX_INPROC_SERVER */
        if (create != NULL)
            hr = create(&clsid_filter_graph, NULL, 1, &iid_graph_builder, &graph);
        out += wsprintfA(out, "CoCreateInstance(CLSID_FilterGraph) = %08lx\r\n", hr);
        gained("gained", names, count);
        return;
    }
    if (lstrcmpA(mode, "plain") == 0)
        m = LoadLibraryA("QUARTZ.DLL");
    else if (lstrcmpA(mode, "data") == 0)
        m = LoadLibraryExA("QUARTZ.DLL", NULL, LOAD_LIBRARY_AS_DATAFILE);
    else if (lstrcmpA(mode, "noresolve") == 0)
        m = LoadLibraryExA("QUARTZ.DLL", NULL, DONT_RESOLVE_DLL_REFERENCES);
    else if (lstrcmpA(mode, "dataplain") == 0) {
        HMODULE d = LoadLibraryExA("QUARTZ.DLL", NULL, LOAD_LIBRARY_AS_DATAFILE);
        out += wsprintfA(out, "QUARTZ.DLL loaded as data first: %08lx\r\n", (DWORD)d);
        m = LoadLibraryA("QUARTZ.DLL");
    } else if (lstrcmpA(mode, "exeplain") == 0 || lstrcmpA(mode, "exenoresolve") == 0) {
        DWORD flags = mode[3] == 'n' ? DONT_RESOLVE_DLL_REFERENCES : 0;
        char path[MAX_PATH];
        GetWindowsDirectoryA(path, MAX_PATH);
        lstrcatA(path, "\\NOTEPAD.EXE");
        m = LoadLibraryExA(path, NULL, flags);
        out += wsprintfA(out, "NOTEPAD.EXE loaded %s: %08lx, error %lu\r\n", mode, (DWORD)m,
                         m == NULL ? GetLastError() : 0);
        gained("gained", names, count);
        return;
    }
    else if (lstrcmpA(mode, "dataproc") == 0) {
        HMODULE d = LoadLibraryExA("QUARTZ.DLL", NULL, LOAD_LIBRARY_AS_DATAFILE);
        HMODULE base = (HMODULE)((DWORD)d & ~1UL);
        FARPROC f;
        HRSRC r;
        BOOL freed;
        out += wsprintfA(out, "QUARTZ.DLL loaded as data: %08lx\r\n", (DWORD)d);
        SetLastError(0);
        f = GetProcAddress(d, "DllGetClassObject");
        out += wsprintfA(out, "GetProcAddress(handle) %08lx, error %lu\r\n", (DWORD)f,
                         GetLastError());
        SetLastError(0);
        f = GetProcAddress(base, "DllGetClassObject");
        out += wsprintfA(out, "GetProcAddress(handle & ~1) %08lx, error %lu\r\n", (DWORD)f,
                         GetLastError());
        SetLastError(0);
        r = FindResourceA(d, MAKEINTRESOURCEA(1), MAKEINTRESOURCEA(16));
        out += wsprintfA(out, "FindResource(handle, VS_VERSION_INFO) %08lx, error %lu\r\n",
                         (DWORD)r, GetLastError());
        if (r != NULL)
            out += wsprintfA(out, "SizeofResource %lu, LoadResource %08lx\r\n",
                             SizeofResource(d, r), (DWORD)LoadResource(d, r));
        SetLastError(0);
        freed = FreeLibrary(d);
        out += wsprintfA(out, "FreeLibrary(handle) %d, error %lu\r\n", freed, GetLastError());
        gained("after FreeLibrary, still there", names, count);
        return;
    }
    else if (lstrcmpA(mode, "crtnoresolve") == 0) {
        LPTOP_LEVEL_EXCEPTION_FILTER f;
        SetUnhandledExceptionFilter(mine);
        m = LoadLibraryExA("MSVCRT.DLL", NULL, DONT_RESOLVE_DLL_REFERENCES);
        f = SetUnhandledExceptionFilter(NULL);
        out += wsprintfA(out, "MSVCRT.DLL loaded noresolve: %08lx; GetModuleHandle %08lx; "
                         "mine %08lx, filter after it %08lx\r\n",
                         (DWORD)m, (DWORD)GetModuleHandleA("MSVCRT.DLL"), (DWORD)mine,
                         (DWORD)f);
        gained("gained", names, count);
        return;
    }
    out += wsprintfA(out, "QUARTZ.DLL loaded %s: %08lx; GetModuleHandle %08lx\r\n", mode,
                     (DWORD)m, (DWORD)GetModuleHandleA("QUARTZ.DLL"));
    gained("gained", names, count);
    if (m != NULL) {
        FreeLibrary(m);
        gained("after FreeLibrary, still there", names, count);
    }
}

static void run(const char *mode)
{
    char me[MAX_PATH], cmd[MAX_PATH + 16];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    BYTE *p = (BYTE *)&si;
    unsigned i;
    for (i = 0; i < sizeof si; i++)
        p[i] = 0;
    si.cb = sizeof si;
    GetModuleFileNameA(NULL, me, MAX_PATH);
    wsprintfA(cmd, "\"%s\" %s", me, mode);
    out += wsprintfA(out, "-- %s\r\n", mode);
    flush();
    if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        WaitForSingleObject(pi.hProcess, 60000);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    } else {
        out += wsprintfA(out, "CreateProcess failed: %lu\r\n", GetLastError());
        flush();
    }
}

void entry(void)
{
    char *arg = GetCommandLineA();
    unsigned i;
    /* The argument after the program's name, if any. */
    if (*arg == '"') {
        for (arg++; *arg && *arg != '"'; arg++)
            ;
        if (*arg)
            arg++;
    } else {
        for (; *arg && *arg != ' '; arg++)
            ;
    }
    while (*arg == ' ')
        arg++;
    if (*arg) {
        child(arg);
        ExitProcess(0);
    }
    CreateDirectoryA("C:\\IMPTAB", NULL);
    DeleteFileA("C:\\IMPTAB\\IMPTAB.TXT");
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    flush();
    for (i = 0; i < sizeof dlls / sizeof dlls[0]; i++)
        imports_of(dlls[i]);
    run("plain");
    run("data");
    run("noresolve");
    run("com");
    run("crtnoresolve");
    run("dataplain");
    run("exeplain");
    run("exenoresolve");
    run("dataproc");
    out += wsprintfA(out, "done\r\n");
    flush();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
