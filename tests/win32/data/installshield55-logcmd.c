#include <windows.h>

static void append_line(HANDLE file, const char *prefix, const char *text)
{
    DWORD written;
    SetFilePointer(file, 0, NULL, FILE_END);
    if (prefix && prefix[0])
        WriteFile(file, prefix, lstrlenA(prefix), &written, NULL);
    if (text && text[0])
        WriteFile(file, text, lstrlenA(text), &written, NULL);
    WriteFile(file, "\r\n", 2, &written, NULL);
    FlushFileBuffers(file);
}

static void dump_inis(HANDLE out, const char *dir)
{
    char pattern[MAX_PATH];
    char path[MAX_PATH];
    WIN32_FIND_DATAA fd;
    HANDLE fh;

    lstrcpyA(pattern, dir);
    if (pattern[lstrlenA(pattern) - 1] != '\\')
        lstrcatA(pattern, "\\");
    lstrcatA(pattern, "_INS*.INI");

    fh = FindFirstFileA(pattern, &fd);
    if (fh == INVALID_HANDLE_VALUE)
        return;
    do {
        HANDLE f;
        lstrcpyA(path, dir);
        if (path[lstrlenA(path) - 1] != '\\')
            lstrcatA(path, "\\");
        lstrcatA(path, fd.cFileName);
        f = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                        NULL, OPEN_EXISTING, 0, NULL);
        if (f != INVALID_HANDLE_VALUE) {
            char buf[1024];
            DWORD n = 0;
            if (ReadFile(f, buf, sizeof(buf) - 1, &n, NULL)) {
                buf[n] = '\0';
                append_line(out, "INI_FILE: ", path);
                append_line(out, "INI_BODY: ", buf);
            }
            CloseHandle(f);
        }
    } while (FindNextFileA(fh, &fd));
    FindClose(fh);
}

void start(void)
{
    HANDLE out = CreateFileA("C:\\IS55.TXT", GENERIC_WRITE,
                             FILE_SHARE_READ | FILE_SHARE_WRITE,
                             NULL, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out != INVALID_HANDLE_VALUE) {
        char temp[MAX_PATH];
        char mod[MAX_PATH];
        char *slash;
        append_line(out, "CMD: ", GetCommandLineA());
        GetTempPathA(MAX_PATH, temp);
        dump_inis(out, temp);
        if (GetModuleFileNameA(NULL, mod, MAX_PATH)) {
            slash = mod + lstrlenA(mod);
            while (slash > mod && *slash != '\\')
                --slash;
            if (*slash == '\\') {
                *slash = '\0';
                if (lstrcmpiA(mod, temp) != 0)
                    dump_inis(out, mod);
            }
        }
        CloseHandle(out);
    }
    ExitProcess(0);
}
