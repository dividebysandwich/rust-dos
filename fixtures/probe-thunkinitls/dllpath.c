/* What LoadLibraryExA does with a full path to a copy of a system DLL
 * (COMDLG32.DLL) in another folder: before the system one is loaded in
 * the process, and while it is. */
#include <windows.h>
#include <stdio.h>

static FILE *out;

static void show(const char *what, HMODULE h)
{
    char name[MAX_PATH];
    name[0] = 0;
    if (h)
        GetModuleFileNameA(h, name, sizeof name);
    fprintf(out, "%s: %s, file %s\n", what, h ? "a module" : "NULL", name);
}

int main(void)
{
    const char *copy = "C:\\PRB\\COPY\\COMDLG32.DLL";
    char sys[MAX_PATH];
    HMODULE a, b, s, m;

    out = fopen("C:\\PRB\\DLLPATH.TXT", "w");
    GetSystemDirectoryA(sys, sizeof sys);
    lstrcatA(sys, "\\COMDLG32.DLL");
    CreateDirectoryA("C:\\PRB\\COPY", NULL);
    fprintf(out, "copy made: %d\n", CopyFileA(sys, copy, FALSE) != 0);

    show("before: GetModuleHandle(COMDLG32.DLL)", GetModuleHandleA("COMDLG32.DLL"));
    a = LoadLibraryExA(copy, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    show("A: copy loaded first", a);
    m = GetModuleHandleA("COMDLG32.DLL");
    show("A: GetModuleHandle(COMDLG32.DLL)", m);
    fprintf(out, "A: same as GetModuleHandle: %d\n", a == m);
    if (a)
        fprintf(out, "A: FreeLibrary: %d\n", FreeLibrary(a) != 0);
    show("after A: GetModuleHandle(COMDLG32.DLL)", GetModuleHandleA("COMDLG32.DLL"));

    s = LoadLibraryA("COMDLG32.DLL");
    show("B: system one by name", s);
    b = LoadLibraryExA(copy, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    show("B: copy while it is loaded", b);
    fprintf(out, "B: same module as the system one: %d\n", b == s);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
