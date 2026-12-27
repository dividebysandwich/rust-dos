#include <windows.h>

static HANDLE log_file;
static HWND frame;
static const char marker[] = "Viewer probe paragraph";
static const char document[] =
    "{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}\\f0 Viewer probe paragraph\\par Second line}";

static void record(const char *text)
{
    DWORD written;
    WriteFile(log_file, text, lstrlenA(text), &written, NULL);
}

static BOOL CALLBACK find_frame(HWND hwnd, LPARAM unused)
{
    char title[128];
    (void)unused;
    GetWindowTextA(hwnd, title, sizeof(title));
    if (lstrcmpiA(title, "read me.rtf - WordPad") &&
        lstrcmpiA(title, "read me - WordPad") &&
        lstrcmpiA(title, "read me.wri - WordPad"))
        return TRUE;
    frame = hwnd;
    return FALSE;
}

static BOOL CALLBACK find_text(HWND hwnd, LPARAM found)
{
    char text[128];
    LRESULT length = GetWindowTextA(hwnd, text, sizeof(text));
    if (length == 0)
        length = SendMessageA(hwnd, WM_GETTEXT, sizeof(text), (LPARAM)text);
    if (length < sizeof(marker) - 1 ||
        CompareStringA(LOCALE_SYSTEM_DEFAULT, 0, text, sizeof(marker) - 1,
                      marker, sizeof(marker) - 1) != CSTR_EQUAL)
        return TRUE;
    *(BOOL *)found = TRUE;
    return FALSE;
}

static void check(const char *label, const char *path, const char *command)
{
    DWORD written;
    BOOL found = FALSE;
    HANDLE file = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, NULL);
    record(label);
    if (file == INVALID_HANDLE_VALUE) {
        record(": file creation failed\r\n");
        return;
    }
    WriteFile(file, document, sizeof(document) - 1, &written, NULL);
    CloseHandle(file);
    record(WinExec(command, SW_SHOWNORMAL) > 31 ? ": WinExec=success" : ": WinExec=failed");
    frame = NULL;
    for (int i = 0; i < 50 && !frame; ++i) {
        EnumWindows(find_frame, 0);
        if (!frame)
            Sleep(100);
    }
    if (frame) {
        char title[128], class_name[32];
        GetWindowTextA(frame, title, sizeof(title));
        record(", title=");
        record(title);
        GetClassNameA(frame, class_name, sizeof(class_name));
        record(", class=");
        record(class_name);
        EnumChildWindows(frame, find_text, (LPARAM)&found);
        PostMessageA(frame, WM_CLOSE, 0, 0);
        for (int i = 0; i < 50 && IsWindow(frame); ++i)
            Sleep(100);
    }
    record(found ? ", decoded text=yes\r\n" : ", decoded text=no\r\n");
}

void start(void)
{
    log_file = CreateFileA("C:\\PRB\\WRITE.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                           NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    record(GetFileAttributesA("C:\\WINDOWS\\WRITE.EXE") != INVALID_FILE_ATTRIBUTES
           ? "Windows directory WRITE.EXE=present\r\n"
           : "Windows directory WRITE.EXE=missing\r\n");
    check("Quoted RTF", "C:\\PRB\\read me.rtf",
          "C:\\WINDOWS\\WRITE.EXE \"C:\\PRB\\read me.rtf\"");
    check("Quoted WRI with RTF content", "C:\\PRB\\read me.wri",
          "WRITE.EXE \"C:\\PRB\\read me.wri\"");
    record("done\r\n");
    CloseHandle(log_file);
    ExitProcess(0);
}
