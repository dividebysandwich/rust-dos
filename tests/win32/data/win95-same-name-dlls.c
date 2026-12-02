/* Probe: two DLLs of one file name from two folders (issue 2681).
 *
 * C:\PROBE\A\X.DLL and C:\PROBE\B\X.DLL are this file built with
 * X_DLL and WHICH=1 or 2, both linked at base 0x10000000. PROBE.EXE,
 * this file without X_DLL, loads A by its path, then B by its path,
 * then X.DLL by its bare name, asks GetModuleHandleA for the bare name
 * and both paths, and writes each answer to C:\PROBE\OUT.TXT.
 *
 * Built with OpenWatcom:
 *   wcc386 -bt=nt -bd -DX_DLL -DWHICH=1 win95-same-name-dlls.c
 *   wlink system nt_dll op offset=0x10000000 file win95-same-name-dlls
 *         name A\X.DLL  (and the same with WHICH=2 for B\X.DLL)
 *   wcl386 -bt=nt -l=nt win95-same-name-dlls.c -fe=PROBE.EXE
 * (The run had the DLL's part in a file of its own, and kept the two
 * handles in variables; the calls were these.)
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

#ifdef X_DLL

__declspec(dllexport) int __stdcall Which(void)
{
    return WHICH;
}

BOOL WINAPI DllMain(HINSTANCE h, DWORD reason, LPVOID reserved)
{
    return TRUE;
}

#else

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
        /* OpenWatcom exports Which with its stdcall decoration. */
        f = (WF)GetProcAddress(h, "_Which@0");
    }
    fprintf(o, "%s: handle %08lX file %s Which %d error %lu\n", what,
            (unsigned long)h, path, f ? f() : -1, err);
}

int main(void)
{
    o = fopen("C:\\PROBE\\OUT.TXT", "w");
    fprintf(o, "GetVersion %08lX\n", GetVersion());
    show("LoadLibraryA A", LoadLibraryA("C:\\PROBE\\A\\X.DLL"));
    show("LoadLibraryExA B", LoadLibraryExA("C:\\PROBE\\B\\X.DLL", NULL, 0));
    show("LoadLibraryA bare X.DLL", LoadLibraryA("X.DLL"));
    show("GetModuleHandleA bare X.DLL", GetModuleHandleA("X.DLL"));
    show("GetModuleHandleA path B", GetModuleHandleA("C:\\PROBE\\B\\X.DLL"));
    show("GetModuleHandleA path A", GetModuleHandleA("C:\\PROBE\\A\\X.DLL"));
    fclose(o);
    return 0;
}

#endif
