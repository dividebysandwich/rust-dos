/* LOAD16.EXE and LOAD32.EXE: LoadBitmap's time against the calls it
   might make. The probe's own resources (genbmp.py) are a 416x158 RLE8
   picture and a 416x158 8-bit one. For each, half a second each of:
   LoadBitmap and DeleteObject; finding, loading and locking the
   resource; CreateDIBitmap(CBM_INIT) of its bits on the screen's DC;
   and CreateCompatibleBitmap with SetDIBits. Logs C:\LOAD.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#define TARGET_MS 500
#define SETTLE_MS 30000L

static HFILE log_file;
static HINSTANCE self;

enum step { LOAD, RESOURCE, INIT, SET };
static const char *names[] = {"load_bitmap", "resource", "create_init", "compatible_set"};

static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
}

static void pump(void)
{
    MSG m;
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&m);
        DispatchMessage(&m);
    }
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProc(w, m, wp, lp);
}

static void one(enum step s, HDC screen, const char *name)
{
    HRSRC found;
    HGLOBAL res;
    BITMAPINFOHEADER FAR *info;
    const BYTE FAR *bits;
    HBITMAP image;
    if (s == LOAD) {
        DeleteObject(LoadBitmap(self, name));
        return;
    }
    found = FindResource(self, name, RT_BITMAP);
    res = LoadResource(self, found);
    info = (BITMAPINFOHEADER FAR *)LockResource(res);
    bits = (const BYTE FAR *)info + info->biSize + 256 * sizeof(RGBQUAD);
    if (s == INIT) {
        image = CreateDIBitmap(screen, info, CBM_INIT, bits, (BITMAPINFO FAR *)info,
                               DIB_RGB_COLORS);
        DeleteObject(image);
    } else if (s == SET) {
        image = CreateCompatibleBitmap(screen, (int)info->biWidth, (int)info->biHeight);
        SetDIBits(screen, image, 0, (UINT)info->biHeight, bits, (BITMAPINFO FAR *)info,
                  DIB_RGB_COLORS);
        DeleteObject(image);
    }
#ifndef _WIN32
    GlobalUnlock(res);
#endif
    FreeResource(res);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const char *pictures[] = {"RLE8", "RGB8"};
    WNDCLASS wc;
    HWND window;
    HDC screen;
    char line[160];
    DWORD start, elapsed;
    unsigned long calls;
    unsigned p, s;
    (void)previous;
    (void)cmd;
    (void)show;

    self = instance;
    log_file = _lcreat("C:\\LOAD.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "LoadProbe";
    RegisterClass(&wc);
    window = CreateWindow("LoadProbe", "load", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
                          instance, 0);
    UpdateWindow(window);
    start = timeGetTime();
    while (timeGetTime() - start < SETTLE_MS)
        pump();
    timeBeginPeriod(1);

    screen = GetDC(NULL);
#ifdef _WIN32
    say("interface=win32\r\n");
#else
    say("interface=win16\r\n");
#endif
    sprintf(line, "desktop=%ux%u bpp=%u\r\n", GetDeviceCaps(screen, HORZRES),
            GetDeviceCaps(screen, VERTRES),
            GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES));
    say(line);
    for (p = 0; p < 2; ++p) {
        for (s = LOAD; s <= SET; ++s) {
            unsigned rep;
            for (rep = 0; rep < 2; ++rep) {
                one((enum step)s, screen, pictures[p]);
                pump();
                calls = 0;
                start = timeGetTime();
                do {
                    one((enum step)s, screen, pictures[p]);
                    ++calls;
                    elapsed = timeGetTime() - start;
                } while (elapsed < TARGET_MS && calls < 20000L);
                sprintf(line, "%s_%s rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                        names[s], pictures[p], rep, calls, elapsed,
                        (unsigned long)((double)elapsed * 1e6 / calls));
                say(line);
            }
        }
    }
    say("done\r\n");
    ReleaseDC(NULL, screen);
    _lclose(log_file);
    return 0;
}
