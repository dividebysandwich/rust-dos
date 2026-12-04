/* Probe: two DLLs of one file name from two folders (issue 2681).
 *
 * C:\PROBE\A\X.DLL and C:\PROBE\B\X.DLL are win95-same-name-dlls-x.c
 * built with WHICH=1 and WHICH=2, both linked at base 0x10000000.
 * PROBE.EXE, this file, loads A by its path, then B by its path, then
 * X.DLL by its bare name, asks GetModuleHandleA for the bare name and
 * both paths, and writes each answer to C:\PROBE\OUT.TXT.
 *
 * Built with OpenWatcom:
 *   wcl386 -bt=nt -l=nt win95-same-name-dlls.c -fe=PROBE.EXE
 *
 * Windows 95 OSR 2.5 (in 86Box) wrote:
 *   GetVersion C0000004
 *   LoadLibraryA A: handle 10000000 file C:\PROBE\A\X.DLL Which 1
 *   LoadLibraryExA B: handle 00670000 file C:\PROBE\B\X.DLL Which 2
 *   LoadLibraryA bare X.DLL: handle 00670000 file C:\PROBE\B\X.DLL Which 2
 *   GetModuleHandleA bare X.DLL: handle 00670000 file C:\PROBE\B\X.DLL Which 2
 *   GetModuleHandleA path B: handle 00670000 file C:\PROBE\B\X.DLL Which 2
 *   GetModuleHandleA path A: handle 10000000 file C:\PROBE\A\X.DLL Which 1
 * (each line also gave error 0). B is a module of its own, moved from
 * its base; the bare name finds the module loaded last; a path finds
 * the module loaded from that file. The test
 * a_dll_loaded_by_its_path_is_its_own_module_beside_one_of_the_same_name
 * in win32_dll_files_tests.rs checks these answers.
 */
#include <windows.h>
#include <stdio.h>

typedef int(__stdcall *WF)(void);
static FILE *o;

static void show(const char *what, HMODULE h)
{
    char path[MAX_PATH] = "";
    WF f = 0;
    DWORD err = GetLastError();
    if (h) {
        GetModuleFileNameA(h, path, MAX_PATH);
        f = (WF)GetProcAddress(h, "_Which@0");
    }
    fprintf(o, "%s: handle %08lX file %s Which %d error %lu\n", what,
            (unsigned long)h, path, f ? f() : -1, err);
}

int main(void)
{
    HMODULE a, b;
    o = fopen("C:\\PROBE\\OUT.TXT", "w");
    fprintf(o, "GetVersion %08lX\n", GetVersion());
    a = LoadLibraryA("C:\\PROBE\\A\\X.DLL");
    show("LoadLibraryA A", a);
    b = LoadLibraryExA("C:\\PROBE\\B\\X.DLL", NULL, 0);
    show("LoadLibraryExA B", b);
    show("LoadLibraryA bare X.DLL", LoadLibraryA("X.DLL"));
    show("GetModuleHandleA bare X.DLL", GetModuleHandleA("X.DLL"));
    show("GetModuleHandleA path B", GetModuleHandleA("C:\\PROBE\\B\\X.DLL"));
    show("GetModuleHandleA path A", GetModuleHandleA("C:\\PROBE\\A\\X.DLL"));
    fclose(o);
    return 0;
}
