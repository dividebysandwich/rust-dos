/* The 32-bit program: common.h's commands, then the 16-bit program's, and
   a thread that logs each message box that comes up and presses OK. */
#include <windows.h>
#include "common.h"

static HWND frame;

/* A child of the box: a button, the icon or the text. */
static BOOL CALLBACK part(HWND hwnd, LPARAM lp) {
    static char name[20], text[300], line[400];
    name[0] = text[0] = 0;
    GetClassNameA(hwnd, name, sizeof name);
    /* The text of another program's control. */
    SendMessageA(hwnd, WM_GETTEXT, sizeof text, (LPARAM)text);
    wsprintfA(line, "    %s, id %d: \"%s\"", name, GetDlgCtrlID(hwnd), text);
    put(line);
    return TRUE;
}

static DWORD WINAPI watch(LPVOID unused) {
    static char caption[100], line[300];
    for (;;) {
        HWND box = FindWindowA("#32770", NULL);
        if (box && IsWindowVisible(box)) {
            Sleep(300);
            GetWindowTextA(box, caption, sizeof caption);
            wsprintfA(line, "  box: caption \"%s\", style %08lX, extended %08lX, %s owner", caption,
                      GetWindowLongA(box, GWL_STYLE), GetWindowLongA(box, GWL_EXSTYLE),
                      GetWindow(box, GW_OWNER) ? "an" : "no");
            put(line);
            if (frame && !IsWindowEnabled(frame)) put("    the program's window is disabled");
            EnumChildWindows(box, part, 0);
            PostMessageA(box, WM_COMMAND, IDOK, (LPARAM)GetDlgItem(box, IDOK));
            PostMessageA(box, WM_COMMAND, IDCANCEL, (LPARAM)GetDlgItem(box, IDCANCEL));
            while (IsWindow(box)) Sleep(20);
        }
        Sleep(20);
    }
}

void start(void) {
    DWORD id, end;
    HFILE over;
    _lclose(_lcreat(LOG, 0));
    DeleteFileA(OVER);
    CreateThread(NULL, 0, watch, NULL, 0, &id);
    frame = CreateWindowA("STATIC", "A window", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 200, 100, NULL,
                          NULL, NULL, NULL);
    all("WINMM.DLL");
    DestroyWindow(frame);
    frame = NULL;
    texts("WINMM.DLL", "mciGetErrorStringA");
    device_texts("WINMM.DLL", "waveOutGetErrorTextA");
    device_texts("WINMM.DLL", "waveInGetErrorTextA");
    device_texts("WINMM.DLL", "midiOutGetErrorTextA");
    device_texts("WINMM.DLL", "midiInGetErrorTextA");
    WinExec("C:\\PRB\\MCIEXE16.EXE", SW_SHOWNORMAL);
    end = GetTickCount() + 60000;
    while ((LONG)(end - GetTickCount()) > 0) {
        over = _lopen(OVER, OF_READ);
        if (over != HFILE_ERROR) break;
        Sleep(100);
    }
    put("done");
    ExitProcess(0);
}
