/* How high WinHelp draws the lines of a help file's first topic: the rows
   of its window that have text. README.md says how to run it. */
#include <windows.h>

static HANDLE out;
static HWND topic;
static int topic_area;

static void put(LPCSTR line) {
    DWORD n;
    WriteFile(out, line, lstrlenA(line), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
}

/* The largest child window shows the topic. */
static BOOL CALLBACK child(HWND hwnd, LPARAM lp) {
    RECT r;
    GetClientRect(hwnd, &r);
    if (IsWindowVisible(hwnd) && r.right * r.bottom > topic_area) {
        topic_area = r.right * r.bottom;
        topic = hwnd;
    }
    return TRUE;
}

static void rows(void) {
    char line[100];
    POINT p = {0, 0};
    RECT r;
    HDC dc = GetDC(NULL);
    COLORREF back;
    int x, y, top = -1, left = 0, right = 0;
    GetClientRect(topic, &r);
    ClientToScreen(topic, &p);
    back = GetPixel(dc, p.x + 2, p.y + 2);
    /* Without a scroll bar that lies in the same window. */
    r.right -= 20;
    for (y = 0; y <= r.bottom; y++) {
        int first = -1, last = 0;
        for (x = 0; x < r.right && y < r.bottom; x++)
            if (GetPixel(dc, p.x + x, p.y + y) != back) {
                if (first < 0) first = x;
                last = x;
            }
        if (first >= 0) {
            if (top < 0) top = y, left = first, right = last;
            if (first < left) left = first;
            if (last > right) right = last;
        } else if (top >= 0) {
            wsprintfA(line, "rows %d to %d, %d high, columns %d to %d", top, y - 1, y - top, left, right);
            put(line);
            top = -1;
        }
    }
    ReleaseDC(NULL, dc);
}

/* How high and wide CreateFont's fonts are, by lfHeight. */
static void metrics(void) {
    static const LPCSTR faces[] = {"Arial", "Times New Roman", "MS Sans Serif", "Helv", "Tms Rmn"};
    static const int heights[] = {0, -16, -13, -18, -19};
    char line[200];
    int i, j;
    HDC dc = GetDC(NULL);
    for (i = 0; i < 5; i++)
        for (j = 0; j < 5; j++) {
            HFONT f = CreateFontA(heights[j], 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, faces[i]);
            HFONT old = SelectObject(dc, f);
            TEXTMETRICA tm;
            SIZE size;
            GetTextMetricsA(dc, &tm);
            GetTextExtentPointA(dc, "How To Play", 11, &size);
            wsprintfA(line, "%s, height %d: %d high, \"How To Play\" %d wide", faces[i], heights[j],
                      tm.tmHeight, size.cx);
            put(line);
            SelectObject(dc, old);
            DeleteObject(f);
        }
    ReleaseDC(NULL, dc);
}

void start(void) {
    char line[200], class[60];
    HWND frame;
    HDC dc;
    MSG msg;
    DWORD end;
    out = CreateFileA("C:\\PRB\\HELPFONT.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    dc = GetDC(NULL);
    wsprintfA(line, "%d pixels an inch", GetDeviceCaps(dc, LOGPIXELSY));
    put(line);
    ReleaseDC(NULL, dc);
    SetCursorPos(639, 479);
    WinHelpA(NULL, "C:\\PRB\\ANY.HLP", HELP_CONTENTS, 0);
    end = GetTickCount() + 6000;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
        Sleep(10);
    }
    frame = FindWindowA("MS_WINHELP", NULL);
    EnumChildWindows(frame, child, 0);
    class[0] = 0;
    GetClassNameA(topic, class, sizeof class);
    wsprintfA(line, "frame %d, topic window's class %s", frame != 0, class);
    put(line);
    if (topic) rows();
    metrics();
    put("done");
    CloseHandle(out);
    ExitProcess(0);
}
