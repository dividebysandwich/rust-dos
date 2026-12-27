/* FIRST32.EXE: when a bitmap's first write takes longer. Each case is
   timed half a second, twice, with 8-bit bits of 416x158: on a new
   bitmap made and deleted for each call ("new_", against "new_empty",
   which only makes and deletes it), or on one bitmap kept ("used_").
   The calls on it: SetDIBits of all lines, of half, of 1 and of 0,
   PatBlt over all of it, PatBlt then SetDIBits, SetDIBits twice, of one
   half and then the other, of the same half twice, of 0 lines and then
   all, and of half and then all.
   "display" bitmaps are CreateCompatibleBitmap's, "mono" ones
   CreateBitmap's of 1 bit. Logs C:\FIRST.LOG. */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#define TARGET_MS 500
#define SETTLE_MS 30000L
#define W 416
#define H 158

static HFILE log_file;
static HDC memory;
static BYTE bits[W * H];
static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;

enum call {
    EMPTY, SET, HALF, ONE, NONE, PAT, PAT_SET, SET_SET, HALVES, HALF_HALF, NONE_SET, HALF_SET,
    CALLS
};
static const char *names[] = {"empty",  "set",        "half",    "one_line",
                              "0_lines", "patblt",    "patblt_set", "set_set",
                              "both_halves", "same_half_twice", "0_lines_set", "half_set"};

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

static void set_from(HDC screen, HBITMAP image, unsigned start, unsigned lines)
{
    SetDIBits(screen, image, start, lines, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
}

static void set(HDC screen, HBITMAP image, unsigned lines)
{
    set_from(screen, image, 0, lines);
}

static void fill(HBITMAP image)
{
    HGDIOBJ old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, W, H, WHITENESS);
    GdiFlush();
    SelectObject(memory, old);
}

static HBITMAP make(HDC screen, int mono)
{
    return mono ? CreateBitmap(W, H, 1, 1, NULL) : CreateCompatibleBitmap(screen, W, H);
}

static void one(enum call c, HDC screen, HBITMAP image)
{
    switch (c) {
    case SET:
        set(screen, image, H);
        break;
    case HALF:
        set(screen, image, H / 2);
        break;
    case ONE:
        set(screen, image, 1);
        break;
    case NONE:
        set(screen, image, 0);
        break;
    case PAT:
        fill(image);
        break;
    case PAT_SET:
        fill(image);
        set(screen, image, H);
        break;
    case SET_SET:
        set(screen, image, H);
        set(screen, image, H);
        break;
    case HALVES:
        set(screen, image, H / 2);
        set_from(screen, image, H / 2, H / 2);
        break;
    case HALF_HALF:
        set(screen, image, H / 2);
        set(screen, image, H / 2);
        break;
    case NONE_SET:
        set(screen, image, 0);
        set(screen, image, H);
        break;
    case HALF_SET:
        set(screen, image, H / 2);
        set(screen, image, H);
        break;
    default:
        break;
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND window;
    HDC screen;
    char line[160];
    DWORD start, elapsed;
    unsigned long calls;
    unsigned i, mono, c, used;
    (void)previous;
    (void)cmd;
    (void)show;

    for (i = 0; i < sizeof(bits); ++i)
        bits[i] = (BYTE)(i % W * 7 + i / W);
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = W;
    dib.header.biHeight = H;
    dib.header.biPlanes = 1;
    dib.header.biBitCount = 8;
    for (i = 0; i < 256; ++i) {
        dib.colors[i].rgbRed = (BYTE)i;
        dib.colors[i].rgbGreen = (BYTE)(255 - i);
        dib.colors[i].rgbBlue = (BYTE)(i * 3);
    }
    log_file = _lcreat("C:\\FIRST.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "FirstProbe";
    RegisterClass(&wc);
    window = CreateWindow("FirstProbe", "first", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0,
                          instance, 0);
    UpdateWindow(window);
    start = timeGetTime();
    while (timeGetTime() - start < SETTLE_MS)
        pump();
    timeBeginPeriod(1);

    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    sprintf(line, "desktop=%ux%u bpp=%u\r\n", GetDeviceCaps(screen, HORZRES),
            GetDeviceCaps(screen, VERTRES),
            GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES));
    say(line);
    for (mono = 0; mono < 2; ++mono) {
        for (used = 0; used < 2; ++used) {
            HBITMAP kept = make(screen, mono);
            set(screen, kept, H);
            for (c = used ? SET : EMPTY; c < CALLS; ++c) {
                unsigned rep;
                for (rep = 0; rep < 2; ++rep) {
                    pump();
                    calls = 0;
                    start = timeGetTime();
                    do {
                        HBITMAP image = used ? kept : make(screen, mono);
                        one((enum call)c, screen, image);
                        if (!used)
                            DeleteObject(image);
                        ++calls;
                        elapsed = timeGetTime() - start;
                    } while (elapsed < TARGET_MS && calls < 200000L);
                    sprintf(line, "%s_%s_%s rep=%u calls=%lu ms=%lu ns_per_call=%lu\r\n",
                            mono ? "mono" : "display", used ? "used" : "new", names[c], rep,
                            calls, elapsed, (unsigned long)((double)elapsed * 1e6 / calls));
                    say(line);
                }
            }
            DeleteObject(kept);
        }
    }
    DeleteDC(memory);
    say("done\r\n");
    ReleaseDC(NULL, screen);
    _lclose(log_file);
    return 0;
}
