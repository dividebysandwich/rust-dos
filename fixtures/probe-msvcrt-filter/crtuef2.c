/* More of what Windows 98 SE's runtime DLLs do with the process's
   unhandled exception filter: whether loading CRTDLL.DLL changes it,
   what MSVCRT.DLL's last FreeLibrary leaves in place, with and without
   a filter the program set after the load, and what MSVCRT's filter
   does with exceptions other than an access violation and with what
   the filter before it returns. MSVCRT's filter is called directly,
   with records the program builds. Writes C:\CRTUEF\CRTUEF2.TXT, then
   shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[8192];
static char *out = text;
static LONG a_returns;
static DWORD a_calls, a_code;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\CRTUEF", NULL);
    file = CreateFileA("C:\\CRTUEF\\CRTUEF2.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static LONG WINAPI filter_a(EXCEPTION_POINTERS *e)
{
    a_calls++;
    a_code = e->ExceptionRecord->ExceptionCode;
    return a_returns;
}

static LONG WINAPI filter_b(EXCEPTION_POINTERS *e)
{
    (void)e;
    return 0;
}

/* The filter in place, which stays in place. */
static DWORD current(void)
{
    LPTOP_LEVEL_EXCEPTION_FILTER f = SetUnhandledExceptionFilter(NULL);
    SetUnhandledExceptionFilter(f);
    return (DWORD)f;
}

static void clear(void *p, DWORD n)
{
    volatile BYTE *b = p;
    while (n--)
        *b++ = 0;
}

static void chain(LPTOP_LEVEL_EXCEPTION_FILTER crt, DWORD code, DWORD params,
                  DWORD magic, LONG returns)
{
    EXCEPTION_RECORD record;
    CONTEXT context;
    EXCEPTION_POINTERS pointers;
    LONG r;
    clear(&record, sizeof record);
    clear(&context, sizeof context);
    record.ExceptionCode = code;
    record.NumberParameters = params;
    record.ExceptionInformation[0] = magic;
    pointers.ExceptionRecord = &record;
    pointers.ContextRecord = &context;
    a_calls = 0;
    a_code = 0;
    a_returns = returns;
    r = crt(&pointers);
    out += wsprintfA(out,
                     "code %08lx params %lu magic %08lx, A returns %ld: A called %lu "
                     "times with %08lx; MSVCRT's filter returned %ld\r\n",
                     code, params, magic, returns, a_calls, a_code, r);
    save();
}

void entry(void)
{
    HMODULE m;
    LPTOP_LEVEL_EXCEPTION_FILTER crt;
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    out += wsprintfA(out, "A %08lx B %08lx; MSVCRT at start %08lx; filter at start %08lx\r\n",
                     (DWORD)filter_a, (DWORD)filter_b, (DWORD)GetModuleHandleA("MSVCRT.DLL"),
                     current());

    /* 1. CRTDLL.DLL loaded after the program set A. */
    SetUnhandledExceptionFilter(filter_a);
    m = LoadLibraryA("CRTDLL.DLL");
    out += wsprintfA(out, "1. LoadLibrary(CRTDLL.DLL) = %08lx; MSVCRT %08lx; filter %08lx\r\n",
                     (DWORD)m, (DWORD)GetModuleHandleA("MSVCRT.DLL"), current());
    SetUnhandledExceptionFilter(filter_a);
    FreeLibrary(m);
    out += wsprintfA(out, "1. after FreeLibrary(CRTDLL.DLL), A set before it: filter %08lx\r\n",
                     current());
    save();

    /* 2. A, load MSVCRT.DLL, B, free it. */
    SetUnhandledExceptionFilter(filter_a);
    m = LoadLibraryA("MSVCRT.DLL");
    out += wsprintfA(out, "2. LoadLibrary(MSVCRT.DLL) = %08lx; filter %08lx\r\n", (DWORD)m,
                     current());
    SetUnhandledExceptionFilter(filter_b);
    FreeLibrary(m);
    out += wsprintfA(out, "2. B set, FreeLibrary: MSVCRT %08lx; filter %08lx\r\n",
                     (DWORD)GetModuleHandleA("MSVCRT.DLL"), current());
    save();

    /* 3. A, load MSVCRT.DLL, free it with its filter still in place. */
    SetUnhandledExceptionFilter(filter_a);
    m = LoadLibraryA("MSVCRT.DLL");
    out += wsprintfA(out, "3. LoadLibrary(MSVCRT.DLL) = %08lx; filter %08lx\r\n", (DWORD)m,
                     current());
    FreeLibrary(m);
    out += wsprintfA(out, "3. FreeLibrary: MSVCRT %08lx; filter %08lx\r\n",
                     (DWORD)GetModuleHandleA("MSVCRT.DLL"), current());
    save();

    /* 4. A, load MSVCRT.DLL and keep it; call its filter with records. */
    SetUnhandledExceptionFilter(filter_a);
    m = LoadLibraryA("MSVCRT.DLL");
    crt = SetUnhandledExceptionFilter(NULL);
    SetUnhandledExceptionFilter(crt);
    out += wsprintfA(out, "4. LoadLibrary(MSVCRT.DLL) = %08lx; filter %08lx\r\n", (DWORD)m,
                     (DWORD)crt);
    save();
    if (crt != NULL && crt != filter_a) {
        chain(crt, 0xC0000005, 0, 0, -1);
        chain(crt, 0xC0000005, 0, 0, 1);
        chain(crt, 0xC0000094, 0, 0, 0);
        chain(crt, 0xE0001234, 0, 0, 1);
        chain(crt, 0xE06D7363, 2, 0x19930520, -1);
        chain(crt, 0xE06D7363, 3, 0x12345678, 0);
    }
    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
