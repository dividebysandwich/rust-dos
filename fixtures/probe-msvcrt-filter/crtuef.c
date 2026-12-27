/* What Windows 98 SE's MSVCRT.DLL does with the process's unhandled
   exception filter when it loads after the program has set one: the
   previous filter SetUnhandledExceptionFilter returns after
   LoadLibrary("MSVCRT.DLL"), where MSVCRT.DLL is, and whether MSVCRT's
   filter calls the program's for an exception nothing handles. Writes
   C:\CRTUEF\CRTUEF.TXT, then shuts Windows down. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static char text[4096];
static char *out = text;

static void save(void)
{
    DWORD written;
    HANDLE file;
    CreateDirectoryA("C:\\CRTUEF", NULL);
    file = CreateFileA("C:\\CRTUEF\\CRTUEF.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, (DWORD)(out - text), &written, NULL);
        CloseHandle(file);
    }
}

static LONG WINAPI mine(EXCEPTION_POINTERS *e)
{
    out += wsprintfA(out, "program's filter called: code %08lx\r\ndone\r\n",
                     e->ExceptionRecord->ExceptionCode);
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    return EXCEPTION_EXECUTE_HANDLER;
}

void entry(void)
{
    DWORD before, after, crt;
    HMODULE m;
    out += wsprintfA(out, "GetVersion %08lx\r\n", GetVersion());
    crt = (DWORD)GetModuleHandleA("MSVCRT.DLL");
    before = (DWORD)SetUnhandledExceptionFilter(mine);
    out += wsprintfA(out, "MSVCRT before: %08lx; filter before mine: %08lx; mine %08lx\r\n",
                     crt, before, (DWORD)mine);
    m = LoadLibraryA("MSVCRT.DLL");
    after = (DWORD)SetUnhandledExceptionFilter((LPTOP_LEVEL_EXCEPTION_FILTER)0);
    out += wsprintfA(out, "LoadLibrary(MSVCRT.DLL) = %08lx; filter after it: %08lx\r\n",
                     (DWORD)m, after);
    /* Put MSVCRT's filter (or whatever was there) back, and fault with no
       handler: does MSVCRT's filter call mine? */
    SetUnhandledExceptionFilter((LPTOP_LEVEL_EXCEPTION_FILTER)after);
    out += wsprintfA(out, "faulting\r\n");
    save();
    *(volatile DWORD *)0 = 0;
    out += wsprintfA(out, "after the fault\r\ndone\r\n");
    save();
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
