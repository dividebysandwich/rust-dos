/* A window timer's phase with GetTickCount in steps of 1 ms, the hover
   timer, and the animation control's frames. */
#define _WIN32_WINNT 0x0400
#define WINVER 0x0400
#include <windows.h>
#include <commctrl.h>
#include <mmsystem.h>
#include <stdio.h>

#ifndef TME_HOVER
#define TME_HOVER 1
typedef struct { DWORD cbSize, dwFlags; HWND hwndTrack; DWORD dwHoverTime; } TRACKMOUSEEVENT;
#endif
#ifndef WM_MOUSEHOVER
#define WM_MOUSEHOVER 0x02A1
#endif
typedef BOOL (WINAPI *TRACK)(TRACKMOUSEEVENT *);

static FILE *out;
static LARGE_INTEGER freq;

static double now(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.QuadPart * 1000.0 / freq.QuadPart;
}

static void spin(double ms)
{
    double end = now() + ms;
    while (now() < end)
        ;
}

static double next(UINT id)
{
    MSG m;
    for (;;) {
        GetMessage(&m, 0, 0, 0);
        if (m.message == WM_TIMER && m.wParam == id)
            return now();
        DispatchMessage(&m);
    }
}

static double tick(HWND win)
{
    double t;
    SetTimer(win, 1, 10, 0);
    next(1);
    t = next(1);
    KillTimer(win, 1);
    return t;
}

static void steps(void)
{
    DWORD t, l = GetTickCount();
    int i;
    fprintf(out, "GetTickCount steps:");
    for (i = 0; i < 10; ) {
        t = GetTickCount();
        if (t != l) {
            fprintf(out, " %lu", t - l);
            l = t;
            i++;
        }
    }
    fprintf(out, "\n");
}

static void phases(HWND win, UINT period, int from, int to, int by)
{
    int phase;
    fprintf(out, "period %u:", period);
    for (phase = from; phase <= to; phase += by) {
        double t = tick(win), a;
        spin(phase + 0.5);
        SetTimer(win, 2, period, 0);
        a = next(2);
        KillTimer(win, 2);
        fprintf(out, " +%d.5: %.0f", phase, a - t);
    }
    fprintf(out, "\n");
    fflush(out);
}

static void hover(HWND win, TRACK track, DWORD ms)
{
    int phase;
    RECT r;
    MSG m;
    GetWindowRect(win, &r);
    fprintf(out, "hover %lu:", ms);
    for (phase = 1; phase < 55; phase += 9) {
        TRACKMOUSEEVENT e;
        double t, set, end;
        SetCursorPos(r.left + 60 + phase % 2, r.top + 60);
        end = now() + 150;
        while (now() < end)
            while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessage(&m);
        t = tick(win);
        spin(phase);
        e.cbSize = sizeof e;
        e.dwFlags = TME_HOVER;
        e.hwndTrack = win;
        e.dwHoverTime = ms;
        track(&e);
        set = now();
        for (;;) {
            if (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
                if (m.message == WM_MOUSEHOVER) {
                    fprintf(out, " +%d: %.0f", phase, now() - t);
                    break;
                }
                DispatchMessage(&m);
            }
            if (now() > set + 1500) {
                fprintf(out, " +%d: none", phase);
                break;
            }
        }
    }
    fprintf(out, "\n");
    fflush(out);
}

static DWORD picture(HDC dc, HDC mem, HBITMAP bmp, BYTE *bits, int bytes)
{
    DWORD sum = 0;
    int i;
    BitBlt(mem, 0, 0, 280, 60, dc, 0, 0, SRCCOPY);
    GdiFlush();
    for (i = 0; i < bytes; i += 4)
        sum = sum * 31 + *(DWORD *)(bits + i);
    return sum;
}

/* When the pictures of a clip of SHELL32 change. */
static void animation(HWND win, DWORD style, const char *what)
{
    HMODULE shell = LoadLibrary("SHELL32.DLL");
    int id;
    for (id = 150; id < 170; id++) {
        HWND ani;
        HRSRC res = FindResource(shell, MAKEINTRESOURCE(id), "AVI");
        BITMAPINFO bi;
        HBITMAP bmp;
        BYTE *bits;
        HDC dc, mem;
        DWORD was, is;
        double start, last, end;
        int n = 0;
        MSG m;
        DWORD *avi;
        if (!res)
            continue;
        avi = LockResource(LoadResource(shell, res));
        ani = CreateWindow(ANIMATE_CLASS, "", WS_CHILD | WS_VISIBLE | style, 0, 0, 280,
                           60, win, (HMENU)5, shell, 0);
        if (!ani || !SendMessage(ani, ACM_OPENA, (WPARAM)shell, id)) {
            fprintf(out, "%s: clip %d doesn't open\n", what, id);
            DestroyWindow(ani);
            continue;
        }
        memset(&bi, 0, sizeof bi);
        bi.bmiHeader.biSize = sizeof bi.bmiHeader;
        bi.bmiHeader.biWidth = 280;
        bi.bmiHeader.biHeight = 60;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 16;
        dc = GetDC(ani);
        mem = CreateCompatibleDC(dc);
        bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, (void **)&bits, 0, 0);
        SelectObject(mem, bmp);
        /* avih follows RIFF size AVI LIST size hdrl avih size */
        fprintf(out, "%s: clip %d, %lu us a frame, %lu frames:", what, id, avi[8],
                avi[12]);
        SendMessage(ani, ACM_PLAY, (WPARAM)-1, MAKELONG(0, -1));
        was = picture(dc, mem, bmp, bits, 280 * 60 * 2);
        start = last = now();
        end = start + 4000;
        while (now() < end && n < 24) {
            while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
                DispatchMessage(&m);
            is = picture(dc, mem, bmp, bits, 280 * 60 * 2);
            if (is != was) {
                double t = now();
                fprintf(out, " %.0f", t - last);
                last = t;
                was = is;
                n++;
            }
        }
        fprintf(out, "\n");
        fflush(out);
        SendMessage(ani, ACM_STOP, 0, 0);
        DeleteDC(mem);
        DeleteObject(bmp);
        ReleaseDC(ani, dc);
        DestroyWindow(ani);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS c;
    HWND win;
    MSG m;
    TRACK track;
    out = fopen("C:\\TMMORE.TXT", "w");
    QueryPerformanceFrequency(&freq);
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    c.lpszClassName = "tmmore";
    RegisterClass(&c);
    InitCommonControls();
    win = CreateWindow("tmmore", "tmmore", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 400,
                       250, 0, 0, inst, 0);
    UpdateWindow(win);
    spin(4000);
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    steps();
    phases(win, 1, 40, 54, 1);
    phases(win, 9, 36, 54, 1);
    phases(win, 40, 6, 24, 1);
    timeBeginPeriod(1);
    fprintf(out, "after timeBeginPeriod(1)\n");
    steps();
    phases(win, 1, 40, 54, 1);
    phases(win, 40, 6, 24, 1);
    phases(win, 100, 0, 18, 1);
    timeEndPeriod(1);
    fprintf(out, "after timeEndPeriod(1)\n");
    steps();
    track = (TRACK)GetProcAddress(GetModuleHandle("USER32.DLL"), "TrackMouseEvent");
    if (track) {
        hover(win, track, 100);
        hover(win, track, 150);
    }
    animation(win, 0, "thread");
    animation(win, ACS_TIMER, "ACS_TIMER");
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
