/* Whether a thread that waits in Lock, GetDC, Flip or WaitForVerticalBlank
 * has the system's lock meanwhile: a second thread of a higher priority
 * calls a function that takes the lock each millisecond, and the probe
 * counts the calls that began and ended inside the first thread's wait.
 * Writes C:\PRB\FLIPWAIT.TXT. */
#define DIRECTDRAW_VERSION 0x0700
#include <windows.h>
#include <mmsystem.h>
#include <ddraw.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#define ROUNDS 40

static IDirectDraw *dd;
static IDirectDrawSurface *front, *back, *texture;
static LARGE_INTEGER hz, start;
static volatile int call, stop, inside, within, tries;
static volatile long longest;

static void say(const char *form, ...)
{
    char s[400];
    va_list a;
    DWORD n;
    HANDLE f = CreateFileA("C:\\PRB\\FLIPWAIT.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, FILE_FLAG_WRITE_THROUGH, 0);
    va_start(a, form);
    vsprintf(s, form, a);
    va_end(a);
    strcat(s, "\r\n");
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, s, strlen(s), &n, 0);
    CloseHandle(f);
}

static long now(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return (long)((t.QuadPart - start.QuadPart) * 1000000 / hz.QuadPart);
}

static DWORD WINAPI second(LPVOID unused)
{
    POINT p;
    long t;
    int in;
    while (!stop) {
        in = inside;
        t = now();
        switch (call) {
        case 0: GetCursorPos(&p); break;
        case 1: IDirectDraw_AddRef(dd); IDirectDraw_Release(dd); break;
        default: GetTickCount(); break;
        }
        t = now() - t;
        if (in) {
            tries++;
            if (in == inside)
                within++;
            if (t > longest)
                longest = t;
        }
        Sleep(1);
    }
    stop = 0;
    return 0;
}

static HRESULT lock(IDirectDrawSurface *s)
{
    DDSURFACEDESC d;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    return IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
}

static HRESULT wait_in(int which)
{
    HDC dc;
    HRESULT hr;
    switch (which) {
    case 0:
        hr = lock(back);
        inside = 0;
        if (!hr)
            IDirectDrawSurface_Unlock(back, NULL);
        return hr;
    case 1:
        hr = lock(texture);
        inside = 0;
        if (!hr)
            IDirectDrawSurface_Unlock(texture, NULL);
        return hr;
    case 2:
        hr = IDirectDrawSurface_GetDC(back, &dc);
        inside = 0;
        if (!hr)
            IDirectDrawSurface_ReleaseDC(back, dc);
        return hr;
    case 3: return IDirectDrawSurface_Flip(front, NULL, DDFLIP_WAIT);
    case 4: return IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL);
    case 5: return IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKEND, NULL);
    default: Sleep(10); return 0;
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *waits[] = {"Lock of the back buffer", "Lock of a texture", "GetDC of the back buffer", "Flip",
                                  "WaitForVerticalBlank BLOCKBEGIN", "WaitForVerticalBlank BLOCKEND", "Sleep(10)"};
    static const char *calls[] = {"GetCursorPos", "AddRef and Release", "GetTickCount"};
    DDSURFACEDESC d;
    DDSCAPS caps;
    HANDLE t;
    DWORD id;
    HWND w;
    int c, k, i, j, serial = 0;

    QueryPerformanceFrequency(&hz);
    QueryPerformanceCounter(&start);
    timeBeginPeriod(1);
    w = CreateWindowA("STATIC", "flipwait", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, NULL, NULL, inst, NULL);
    DirectDrawCreate(NULL, &dd, NULL);
    IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    say("mode %08lX", (long)IDirectDraw_SetDisplayMode(dd, 640, 480, 16));
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    d.dwBackBufferCount = 1;
    say("chain %08lX", (long)IDirectDraw_CreateSurface(dd, &d, &front, NULL));
    caps.dwCaps = DDSCAPS_BACKBUFFER;
    IDirectDrawSurface_GetAttachedSurface(front, &caps, &back);
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    say("texture %08lX", (long)IDirectDraw_CreateSurface(dd, &d, &texture, NULL));

    for (c = 0; c < 3; c++) {
        call = c;
        stop = 0;
        t = CreateThread(NULL, 0, second, NULL, 0, &id);
        SetThreadPriority(t, THREAD_PRIORITY_HIGHEST);
        say("== the second thread calls %s", calls[c]);
        for (k = 0; k < 7; k++) {
            long sum = 0, most = 0;
            HRESULT hr = 0;
            within = tries = 0;
            longest = 0;
            for (i = 0; i < ROUNDS; i++) {
                long a;
                for (j = 0; j < (k == 3 ? 5 : 2); j++)
                    IDirectDrawSurface_Flip(front, NULL, DDFLIP_WAIT);
                a = now();
                inside = ++serial;
                hr |= wait_in(k);
                inside = 0;
                a = now() - a;
                sum += a;
                if (a > most)
                    most = a;
                Sleep(3);
            }
            say("  %s: %08lX, waited %ld us on average and %ld at most; of %d calls that began in it %d ended in it, the longest took %ld us",
                waits[k], (long)hr, sum / ROUNDS, most, tries, within, longest);
        }
        stop = 1;
        WaitForSingleObject(t, 1000);
    }
    IDirectDraw_RestoreDisplayMode(dd);
    say("done");
    return 0;
}
