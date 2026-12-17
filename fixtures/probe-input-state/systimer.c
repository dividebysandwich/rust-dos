#include <windows.h>
#include <stdio.h>

#define WM_SYSTIMER 0x0118
#ifndef WM_MOUSEHOVER
#define WM_MOUSEHOVER 0x02a1
#endif

typedef struct {
    DWORD size, flags;
    HWND window;
    DWORD hover_ms;
} Tracking;

typedef BOOL (WINAPI *TrackFn)(Tracking *);

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    FILE *out;
    HWND w;
    MSG m;
    TrackFn track;
    Tracking event;
    DWORD status;
    BOOL started = FALSE, peeked = FALSE, removed = FALSE, hover = FALSE;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    w = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP | SS_NOTIFY,
        0, 0, 500, 300, NULL, NULL, inst, NULL);
    SetForegroundWindow(w);
    SetCursorPos(100, 100);
    Sleep(250);
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
    track = (TrackFn)GetProcAddress(GetModuleHandle("USER32"), "TrackMouseEvent");
    if (track) {
        event.size = sizeof(event);
        event.flags = 1;
        event.window = w;
        event.hover_ms = 300;
        started = track(&event);
    }
    Sleep(450);
    status = GetQueueStatus(QS_TIMER | QS_POSTMESSAGE);
    peeked = PeekMessage(&m, w, WM_SYSTIMER, WM_SYSTIMER, PM_NOREMOVE);
    fprintf(out, "hover setup=%d before=%08lx system-peek=%d after=%08lx",
        !!started, status, !!peeked, GetQueueStatus(QS_TIMER | QS_POSTMESSAGE));
    removed = PeekMessage(&m, w, WM_SYSTIMER, WM_SYSTIMER, PM_REMOVE);
    if (removed)
        DispatchMessage(&m);
    hover = PeekMessage(&m, w, WM_MOUSEHOVER, WM_MOUSEHOVER, PM_REMOVE);
    fprintf(out, " system-remove=%d hover=%d\ndone\n", !!removed, !!hover);
    fclose(out);
    return 0;
}
