/* NOTEBIG.EXE: what Notepad does with a file that is too large for it.
   Each case makes C:\PRB\BIG.TXT, starts NOTEPAD.EXE with it by name and
   logs the windows that it and WordPad then have. Where a message box
   asks, the case answers Yes or No and logs the windows after that. The
   log is C:\PRB\NOTEBIG.TXT, with "done" as its last line. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static HANDLE log;
static HWND found;
static PROCESS_INFORMATION notepad;
/* The bytes of a line of the files, its end included; 0 for one line. */
static DWORD line_length = 50;
/* What STARTUPINFO says of the first window; 0 for nothing. */
static WORD show;

static void put(const char *format, ...)
{
    char line[1200];
    DWORD written;
    va_list args;
    int n;
    va_start(args, format);
    n = wvsprintfA(line, format, args);
    va_end(args);
    WriteFile(log, line, n, &written, 0);
    FlushFileBuffers(log);
}

/* The first characters of a window's text, control characters as blanks. */
static void text_of(HWND window, char *text)
{
    DWORD result;
    int i;
    text[0] = 0;
    SendMessageTimeoutA(window, WM_GETTEXT, 120, (LPARAM)text,
                        SMTO_ABORTIFHUNG, 2000, &result);
    text[119] = 0;
    for (i = 0; text[i]; i++)
        if (text[i] < 32)
            text[i] = ' ';
}

/* Which of the system's icons a message box's static control shows. */
static const char *icon_of(HWND box)
{
    static const struct { LPCSTR id; const char *name; } icons[] = {
        {IDI_HAND, "IDI_HAND"},
        {IDI_QUESTION, "IDI_QUESTION"},
        {IDI_EXCLAMATION, "IDI_EXCLAMATION"},
        {IDI_ASTERISK, "IDI_ASTERISK"},
        {IDI_APPLICATION, "IDI_APPLICATION"},
    };
    HWND child = GetWindow(box, GW_CHILD);
    int i;
    for (; child; child = GetWindow(child, GW_HWNDNEXT)) {
        char name[32];
        DWORD icon = 0;
        GetClassNameA(child, name, sizeof name);
        if (lstrcmpiA(name, "Static")
            || (GetWindowLongA(child, GWL_STYLE) & 0x1F) != SS_ICON)
            continue;
        SendMessageTimeoutA(child, STM_GETICON, 0, 0, SMTO_ABORTIFHUNG,
                            2000, &icon);
        for (i = 0; i < 5; i++)
            if (icon && (HICON)icon == LoadIconA(0, icons[i].id))
                return icons[i].name;
        return icon ? "another" : "an icon that can't be read";
    }
    return "none";
}

static BOOL CALLBACK find_box(HWND window, LPARAM unused)
{
    char name[32];
    DWORD process;
    GetClassNameA(window, name, sizeof name);
    GetWindowThreadProcessId(window, &process);
    if (IsWindowVisible(window) && process == notepad.dwProcessId
        && !lstrcmpA(name, "#32770"))
        found = window;
    return TRUE;
}

static BOOL CALLBACK log_child(HWND window, LPARAM unused)
{
    char name[32], text[120];
    GetClassNameA(window, name, sizeof name);
    text_of(window, text);
    if (!lstrcmpA(name, "Edit") || name[0] == 'R')
        put("    %s, %d characters: \"%s\"\r\n", name,
            (int)SendMessageA(window, WM_GETTEXTLENGTH, 0, 0), text);
    return TRUE;
}

static void log_window(const char *class_name)
{
    HWND window = FindWindowA(class_name, 0);
    char text[120];
    if (!window || !IsWindowVisible(window))
        return;
    text_of(window, text);
    put("  %s \"%s\"%s%s\r\n", class_name, text,
        window == GetForegroundWindow() ? ", in front" : "",
        IsZoomed(window) ? ", maximized" : "");
    EnumChildWindows(window, log_child, 0);
}

static void log_windows(void)
{
    DWORD code = 0;
    log_window("Notepad");
    log_window("WordPadClass");
    GetExitCodeProcess(notepad.hProcess, &code);
    if (code == STILL_ACTIVE)
        put("  Notepad runs\r\n");
    else
        put("  Notepad ended with %u\r\n", code);
}

static void make_file(const char *path, DWORD size, BOOL rtf)
{
    static char block[1000];
    const char *start = rtf ? "{\\rtf1\\ansi {\\b Bold} text\\par "
                            : "plain text of mine             ";
    DWORD written, n;
    HANDLE file;
    for (n = 0; n < sizeof block; n++) {
        DWORD left = line_length ? line_length - n % line_length : 0;
        block[n] = left == 2 ? 13 : left == 1 ? 10 : 'a';
    }
    file = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(file, start, 31, &written, 0);
    for (n = 31; n + sizeof block <= size; n += sizeof block)
        WriteFile(file, block, sizeof block, &written, 0);
    if (n < size)
        WriteFile(file, block, size - n, &written, 0);
    if (rtf) {
        SetFilePointer(file, -1, 0, FILE_END);
        WriteFile(file, "}", 1, &written, 0);
    }
    CloseHandle(file);
}

/* Start Notepad and wait until it shows its window or asks. */
static BOOL start_notepad(const char *line)
{
    STARTUPINFOA startup;
    char command[300];
    int i;
    for (i = 0; i < (int)sizeof startup; i++)
        ((volatile char *)&startup)[i] = 0;
    startup.cb = sizeof startup;
    if (show) {
        startup.dwFlags = STARTF_USESHOWWINDOW;
        startup.wShowWindow = show;
    }
    lstrcpyA(command, line);
    found = 0;
    CreateProcessA(0, command, 0, 0, 0, 0, 0, 0, &startup, &notepad);
    for (i = 0; i < 60 && !found; i++) {
        HWND window = FindWindowA("Notepad", 0);
        Sleep(250);
        EnumWindows(find_box, 0);
        if (window && IsWindowVisible(window) && i > 8)
            break;
    }
    return found != 0;
}

static void close_all(void)
{
    int i;
    for (i = 0; i < 10; i++) {
        HWND window = FindWindowA("Notepad", 0);
        if (!window)
            window = FindWindowA("WordPadClass", 0);
        if (!window)
            break;
        PostMessageA(window, WM_CLOSE, 0, 0);
        Sleep(1500);
    }
    WaitForSingleObject(notepad.hProcess, 5000);
    CloseHandle(notepad.hProcess);
    CloseHandle(notepad.hThread);
}

static void answer(int id)
{
    PostMessageA(found, WM_COMMAND, id, (LPARAM)GetDlgItem(found, id));
}

static void log_box(void)
{
    char text[120];
    DWORD id = 0;
    SendMessageTimeoutA(found, DM_GETDEFID, 0, 0, SMTO_ABORTIFHUNG, 2000,
                        &id);
    text_of(found, text);
    put("  a message box \"%s\", buttons%s%s%s%s, default %d, icon %s%s\r\n",
        text, GetDlgItem(found, IDOK) ? " OK" : "",
        GetDlgItem(found, IDYES) ? " Yes" : "",
        GetDlgItem(found, IDNO) ? " No" : "",
        GetDlgItem(found, IDCANCEL) ? " Cancel" : "", LOWORD(id),
        icon_of(found),
        GetWindow(found, GW_OWNER) ? ", with an owner" : ", with no owner");
    put("  behind it: %s\r\n",
        FindWindowA("Notepad", 0) == 0 ? "no window of Notepad's"
        : IsWindowVisible(FindWindowA("Notepad", 0))
            ? "Notepad's window"
            : "Notepad's window, hidden");
}

static void one(const char *what, const char *path, const char *line,
                DWORD size, BOOL rtf, int id)
{
    put("%s:\r\n", what);
    make_file(path, size, rtf);
    if (start_notepad(line)) {
        log_box();
        put("  after %s:\r\n", id == IDYES ? "Yes" : "No");
        answer(id);
        Sleep(id == IDYES ? 20000 : 3000);
    }
    log_windows();
    close_all();
}

static const char big[] = "NOTEPAD.EXE C:\\PRB\\BIG.TXT";

static DWORD largest(const char *what)
{
    DWORD low = 20000, high = 65000;
    put("the largest file that opens, %s:", what);
    while (high - low > 1) {
        DWORD middle = (low + high) / 2;
        BOOL asks;
        make_file("C:\\PRB\\BIG.TXT", middle, FALSE);
        asks = start_notepad(big);
        if (asks) {
            answer(IDNO);
            Sleep(1000);
            high = middle;
        } else {
            low = middle;
        }
        close_all();
    }
    put(" %u\r\n", low);
    return low;
}

void start(void)
{
    static const DWORD lengths[] = {2, 4, 8, 10, 20, 25, 100, 200, 500, 0};
    DWORD low;
    int i;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\NOTEBIG.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      0, CREATE_ALWAYS, 0, 0);
    one("70000 bytes", "C:\\PRB\\BIG.TXT", big, 70000, FALSE, IDNO);
    one("70000 bytes", "C:\\PRB\\BIG.TXT", big, 70000, FALSE, IDYES);
    one("1400000 bytes of Rich Text", "C:\\PRB\\BIG.TXT", big, 1400000, TRUE,
        IDYES);
    one("70000 bytes, a name with a blank in quotes", "C:\\PRB\\BIG ONE.TXT",
        "NOTEPAD.EXE \"C:\\PRB\\BIG ONE.TXT\"", 70000, FALSE, IDYES);
    one("70000 bytes, a name with a blank and no quotes",
        "C:\\PRB\\BIG ONE.TXT", "NOTEPAD.EXE C:\\PRB\\BIG ONE.TXT", 70000,
        FALSE, IDYES);
    one("70000 bytes, named without .TXT", "C:\\PRB\\BIG.TXT",
        "NOTEPAD.EXE C:\\PRB\\BIG", 70000, FALSE, IDYES);
    low = largest("of lines of 48 letters");
    one("that many bytes", "C:\\PRB\\BIG.TXT", big, low, FALSE, IDNO);
    for (i = 0; i < (int)(sizeof lengths / sizeof *lengths); i++) {
        char what[60];
        line_length = lengths[i];
        wsprintfA(what, line_length ? "of lines of %u letters" : "of one line",
                  line_length - 2);
        low = largest(what);
        one("a byte more", "C:\\PRB\\BIG.TXT", big, low + 1, FALSE, IDNO);
    }
    line_length = 50;
    show = SW_SHOWMAXIMIZED;
    one("1000 bytes, shown maximized", "C:\\PRB\\BIG.TXT", big, 1000, FALSE,
        IDYES);
    one("70000 bytes, shown maximized", "C:\\PRB\\BIG.TXT", big, 70000, FALSE,
        IDYES);
    show = SW_SHOWMINNOACTIVE;
    one("70000 bytes, shown minimized", "C:\\PRB\\BIG.TXT", big, 70000, FALSE,
        IDYES);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
