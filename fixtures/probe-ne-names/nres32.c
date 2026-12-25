/* The Win32 calls that read a Win16 file's names: ExtractIconA,
 * ExtractIconExA and CreateProcessA on what cut.py made. nresprb.c runs
 * this and takes its lines over. It links no C runtime. */
#include <windows.h>
#include <shellapi.h>

#define FOLDER "C:\\PRB\\"

static HANDLE out;

static void put(const char *text) {
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

static void icons(HINSTANCE instance, const char *file) {
    char path[60], line[200];
    HICON one, big = NULL, little = NULL;
    UINT count, got;
    wsprintfA(path, FOLDER "%s", file);
    one = ExtractIconA(instance, path, 0);
    count = (UINT)ExtractIconExA(path, -1, NULL, NULL, 0);
    got = (UINT)ExtractIconExA(path, 0, &big, &little, 1);
    wsprintfA(line, "Win32, %s: ExtractIcon counts %u, the first %s; ExtractIconEx counts %u, "
              "gives %u, large %s, small %s", file,
              (UINT)ExtractIconA(instance, path, (UINT)-1),
              (UINT)one > 1 ? "is there" : "isn't there", count, got,
              big ? "yes" : "no", little ? "yes" : "no");
    put(line);
}

static void start(const char *file) {
    char path[60], line[200], text[120];
    static STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HANDLE in;
    DWORD n = 0, error;
    BOOL made;
    wsprintfA(path, FOLDER "%s", file);
    DeleteFileA(FOLDER "NRESIMP.TXT");
    si.cb = sizeof si;
    SetLastError(0);
    made = CreateProcessA(NULL, path, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
    error = GetLastError();
    Sleep(4000);
    in = CreateFileA(FOLDER "NRESIMP.TXT", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0,
                     NULL);
    if (in != INVALID_HANDLE_VALUE) {
        ReadFile(in, text, sizeof text - 1, &n, NULL);
        CloseHandle(in);
    }
    text[n] = 0;
    if (made)
        wsprintfA(line, "Win32, %s: CreateProcess gives %d; %s", file, made,
                  n ? text : "writes nothing");
    else
        wsprintfA(line, "Win32, %s: CreateProcess fails with error %lu", file, error);
    put(line);
}

void start32(void) {
    static const char *const files[] = {"IMPORD.EXE", "IMPCUT.EXE", "IMPPAST.EXE", "IMPOFF.EXE",
                                        "WHOLE.DLL", "FULL32.DLL", "PASTEND.DLL", "OFFEND.DLL"};
    HINSTANCE instance = GetModuleHandleA(NULL);
    int n;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    out = CreateFileA(FOLDER "NRES32.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    for (n = 0; n < 8; n++) icons(instance, files[n]);
    for (n = 0; n < 4; n++) start(files[n]);
    CloseHandle(out);
    ExitProcess(0);
}
