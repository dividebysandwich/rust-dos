/* Probe: what Windows 9x's KERNEL32 does for GetHandleInformation and
 * SetHandleInformation (issue 2696): whether it exports them, and what
 * they return for a file, an event, a bad handle and NULL flags.
 *
 * Built with OpenWatcom:
 *   wcl386 -bt=nt -l=nt win95-handle-information.c -fe=HINFO.EXE
 *
 * Windows 95 OSR 2.5 (in 86Box), started from WIN.INI's run= line,
 * wrote:
 *   GetVersion C0000004
 *   GetHandleInformation BFFA4FD4 SetHandleInformation BFFA4FEF
 *   file 00000006 event 00000007
 *   GetHandleInformation(file): 0 error 120 flags CCCCCCCC
 *   GetHandleInformation(event): 0 error 120 flags CCCCCCCC
 *   GetHandleInformation(bad handle): 0 error 120 flags CCCCCCCC
 *   GetHandleInformation(current process): 0 error 120 flags CCCCCCCC
 *   GetHandleInformation(file, NULL flags): 0 error 120 flags CCCCCCCC
 *   SetHandleInformation(file, 1, 1): 0 error 120
 *   SetHandleInformation(event, 2, 0): 0 error 120
 *   SetHandleInformation(bad handle, 1, 0): 0 error 120
 *   GetHandleInformation(file after Set): 0 error 120 flags CCCCCCCC
 *   done
 * Both are exported, and both fail with ERROR_CALL_NOT_IMPLEMENTED for
 * any handle, leaving the flags as they were.
 */
#include <windows.h>
#include <stdio.h>

typedef BOOL(WINAPI *GHI)(HANDLE, DWORD *);
typedef BOOL(WINAPI *SHI)(HANDLE, DWORD, DWORD);
static FILE *o;

static void get(GHI g, HANDLE h, const char *what, int null_flags)
{
    DWORD flags = 0xCCCCCCCC;
    BOOL r;
    SetLastError(0x1234);
    r = g(h, null_flags ? 0 : &flags);
    fprintf(o, "GetHandleInformation(%s): %d error %lu flags %08lX\n", what,
            r, (unsigned long)GetLastError(), (unsigned long)flags);
    fflush(o);
}

static void set(SHI s, HANDLE h, const char *what, DWORD mask, DWORD f)
{
    BOOL r;
    SetLastError(0x1234);
    r = s(h, mask, f);
    fprintf(o, "SetHandleInformation(%s, %lX, %lX): %d error %lu\n", what,
            (unsigned long)mask, (unsigned long)f, r,
            (unsigned long)GetLastError());
    fflush(o);
}

int main(void)
{
    HMODULE k;
    GHI g;
    SHI s;
    HANDLE file, ev;
    o = fopen("C:\\PROBE\\HINFO.TXT", "w");
    fprintf(o, "GetVersion %08lX\n", (unsigned long)GetVersion());
    k = GetModuleHandleA("KERNEL32.DLL");
    g = (GHI)GetProcAddress(k, "GetHandleInformation");
    s = (SHI)GetProcAddress(k, "SetHandleInformation");
    fprintf(o, "GetHandleInformation %08lX SetHandleInformation %08lX\n",
            (unsigned long)g, (unsigned long)s);
    fflush(o);
    file = CreateFileA("C:\\PROBE\\HINFO.EXE", GENERIC_READ, FILE_SHARE_READ,
                       0, OPEN_EXISTING, 0, 0);
    ev = CreateEventA(0, FALSE, FALSE, 0);
    fprintf(o, "file %08lX event %08lX\n", (unsigned long)file,
            (unsigned long)ev);
    if (g) {
        get(g, file, "file", 0);
        get(g, ev, "event", 0);
        get(g, (HANDLE)0x5678, "bad handle", 0);
        get(g, GetCurrentProcess(), "current process", 0);
        get(g, file, "file, NULL flags", 1);
    }
    if (s) {
        set(s, file, "file", HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        set(s, ev, "event", HANDLE_FLAG_PROTECT_FROM_CLOSE, 0);
        set(s, (HANDLE)0x5678, "bad handle", HANDLE_FLAG_INHERIT, 0);
    }
    if (g)
        get(g, file, "file after Set", 0);
    fprintf(o, "done\n");
    fclose(o);
    return 0;
}
