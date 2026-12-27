/* What Windows 98 SE's runtime DLLs do with the process's unhandled
   exception filter, in the cases crtuef2.c leaves out: CRTDLL.DLL
   loaded and its export looked up with no filter set, a filter the
   program sets while CRTDLL.DLL is loaded, MSVCRT.DLL loaded after
   CRTDLL.DLL, MSVCRT20.DLL and MSVCRT40.DLL loaded after the program
   set a filter, and MSVCRT.DLL loaded as data. Writes
   C:\CRTUEF\CRTUEF3.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[8192];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\CRTUEF", NULL);
    file = CreateFileA("C:\\CRTUEF\\CRTUEF3.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static LONG WINAPI filter_a(EXCEPTION_POINTERS *e)
{
    (void)e;
    return 0;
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

static DWORD crt(void)
{
    return (DWORD)GetModuleHandleA("MSVCRT.DLL");
}

/* Load `name` after setting A, and say what is in place. */
static void after_a(const char *step, const char *name)
{
    HMODULE m;
    SetUnhandledExceptionFilter(filter_a);
    m = LoadLibraryA(name);
    out += wsprintfA(out, "%s LoadLibrary(%s) = %08lx; MSVCRT %08lx; filter %08lx\r\n", step,
                     name, (DWORD)m, crt(), current());
    if (m != NULL) {
        FreeLibrary(m);
        out += wsprintfA(out, "%s after FreeLibrary: MSVCRT %08lx; filter %08lx\r\n", step,
                         crt(), current());
    }
    SetUnhandledExceptionFilter(NULL);
    save();
}

void entry(void)
{
    HMODULE m, c;
    FARPROC f;
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    out += wsprintfA(out, "A %08lx B %08lx; MSVCRT at start %08lx; filter at start %08lx\r\n",
                     (DWORD)filter_a, (DWORD)filter_b, crt(), current());

    /* 5. No filter: load CRTDLL.DLL, look up and call one of its
       exports, set B while it is loaded, free it. */
    m = LoadLibraryA("CRTDLL.DLL");
    f = m != NULL ? GetProcAddress(m, "malloc") : NULL;
    out += wsprintfA(out, "5. LoadLibrary(CRTDLL.DLL) = %08lx, malloc %08lx; MSVCRT %08lx; "
                     "filter %08lx\r\n",
                     (DWORD)m, (DWORD)f, crt(), current());
    SetUnhandledExceptionFilter(filter_b);
    if (m != NULL)
        FreeLibrary(m);
    out += wsprintfA(out, "5. B set, FreeLibrary(CRTDLL.DLL): filter %08lx\r\n", current());
    SetUnhandledExceptionFilter(NULL);
    save();

    /* 6. A, load CRTDLL.DLL and look up an export, then MSVCRT.DLL. */
    SetUnhandledExceptionFilter(filter_a);
    c = LoadLibraryA("CRTDLL.DLL");
    f = c != NULL ? GetProcAddress(c, "malloc") : NULL;
    out += wsprintfA(out, "6. LoadLibrary(CRTDLL.DLL) = %08lx, malloc %08lx; filter %08lx\r\n",
                     (DWORD)c, (DWORD)f, current());
    m = LoadLibraryA("MSVCRT.DLL");
    out += wsprintfA(out, "6. then LoadLibrary(MSVCRT.DLL) = %08lx; filter %08lx\r\n",
                     (DWORD)m, current());
    if (m != NULL)
        FreeLibrary(m);
    if (c != NULL)
        FreeLibrary(c);
    out += wsprintfA(out, "6. both freed: MSVCRT %08lx; filter %08lx\r\n", crt(), current());
    SetUnhandledExceptionFilter(NULL);
    save();

    /* 7 and 8. The older runtimes' names. */
    after_a("7.", "MSVCRT20.DLL");
    after_a("8.", "MSVCRT40.DLL");

    /* 9. A, MSVCRT.DLL loaded as data. */
    SetUnhandledExceptionFilter(filter_a);
    m = LoadLibraryExA("MSVCRT.DLL", NULL, LOAD_LIBRARY_AS_DATAFILE);
    out += wsprintfA(out, "9. LoadLibraryEx(MSVCRT.DLL, as data) = %08lx; MSVCRT %08lx; "
                     "filter %08lx\r\n",
                     (DWORD)m, crt(), current());
    if (m != NULL)
        FreeLibrary(m);
    SetUnhandledExceptionFilter(NULL);

    out += wsprintfA(out, "done\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
