#include <windows.h>

typedef DWORD (WINAPI *Adapters)(void *, DWORD *);
static BYTE buf[8193];

void start(void) {
    HANDLE out = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                             CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    HMODULE h = LoadLibraryA("iphlpapi.dll");
    Adapters get = (Adapters)GetProcAddress(h, "GetAdaptersInfo");
    DWORD sizes[] = {0, 8192, 1, 639, 640, 8192, 0, 800};
    DWORD i, j, n, r, e, wrote;
    char line[512];
    BYTE *base = (BYTE *)h;
    PIMAGE_DOS_HEADER dos = (PIMAGE_DOS_HEADER)base;
    PIMAGE_NT_HEADERS nt = (PIMAGE_NT_HEADERS)(base + dos->e_lfanew);
    DWORD rva = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress;
    PIMAGE_IMPORT_DESCRIPTOR imp = (PIMAGE_IMPORT_DESCRIPTOR)(base + rva);
    for (; imp->Name; ++imp) {
        wsprintfA(line, "imports %s\r\n", base + imp->Name);
        WriteFile(out, line, lstrlenA(line), &wrote, NULL);
    }
    for (i = 0; i < 8; ++i) {
        n = sizes[i];
        for (j = 0; j < sizeof buf; ++j) buf[j] = 0xcc;
        SetLastError(12345);
        r = get(i < 2 ? NULL : buf, i == 6 ? NULL : &n);
        e = GetLastError();
        wsprintfA(line, "case %u result %u length %u last %u ordinal17 %u\r\n",
                  i, r, n, e, (FARPROC)get == GetProcAddress(h, (LPCSTR)17));
        WriteFile(out, line, lstrlenA(line), &wrote, NULL);
        for (j = 0; j < sizeof buf; ++j) {
            if (buf[j] == (r || j >= n ? 0xcc : 0)) continue;
            wsprintfA(line, "offset %u byte %u\r\n", j, buf[j]);
            WriteFile(out, line, lstrlenA(line), &wrote, NULL);
        }
    }
    if (GetFileVersionInfoA("iphlpapi.dll", 0, sizeof buf, buf)) {
        VS_FIXEDFILEINFO *v;
        UINT len;
        char *str;
        if (VerQueryValueA(buf, "\\", (void **)&v, &len)) {
            wsprintfA(line, "file %08x %08x product %08x %08x\r\n",
                      v->dwFileVersionMS, v->dwFileVersionLS,
                      v->dwProductVersionMS, v->dwProductVersionLS);
            WriteFile(out, line, lstrlenA(line), &wrote, NULL);
        }
        for (i = 0; i < 2; ++i) {
            char key[64];
            wsprintfA(key, "\\StringFileInfo\\040904B0\\%sVersion",
                      i ? "Product" : "File");
            if (VerQueryValueA(buf, key, (void **)&str, &len)) {
                wsprintfA(line, "%s %s\r\n", key, str);
                WriteFile(out, line, lstrlenA(line), &wrote, NULL);
            }
        }
    }
    WriteFile(out, "done\r\n", 6, &wrote, NULL);
    CloseHandle(out);
    ExitProcess(0);
}
