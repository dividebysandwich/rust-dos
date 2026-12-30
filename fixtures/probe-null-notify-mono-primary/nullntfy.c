/* NULLNTFY: two things Messiah (Shiny, 2000) does with sound, asked of
 * Windows 98 SE.
 *
 * A: the game opens the cdaudio device before it has a window, and gives
 * MCI_PLAY with MCI_NOTIFY the callback window 0 from then on. Which
 * message comes at the track's end? Each play is a TMSF play from track 1
 * to track 2 with the game's flags (MCI_NOTIFY | MCI_FROM | MCI_TO), once
 * with this program's window and once with 0. Every MM_MCINOTIFY that the
 * thread's queue holds is logged with its window, and every one that
 * reaches the window procedure.
 *
 * B: the game sets its DirectSound primary buffer to 22050 Hz, 16 bits,
 * one channel, at DSSCL_PRIORITY. Which format does the primary buffer,
 * the card's output, have then, and does the card mix any buffers itself?
 * The same with two channels.
 *
 * The log is C:\PRB\PRB.TXT. No C runtime. */
#define COBJMACROS
#include <windows.h>
#include <mmsystem.h>
#include <dsound.h>
#include <stdarg.h>

static HANDLE out;
static HWND win;
static int at_window;

void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static void say(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    n = (DWORD)wvsprintfA(line, fmt, a);
    va_end(a);
    WriteFile(out, line, n, &n, 0);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == MM_MCINOTIFY) {
        at_window++;
        say("    window procedure: MM_MCINOTIFY status %u\r\n", (UINT)w);
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG msg;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
            if (msg.message == MM_MCINOTIFY)
                say("    queue: MM_MCINOTIFY status %u for %s\r\n", (UINT)msg.wParam,
                    msg.hwnd == win ? "the window" : msg.hwnd ? "another window" : "no window");
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static DWORD status(MCIDEVICEID dev, DWORD item)
{
    MCI_STATUS_PARMS s;
    memset(&s, 0, sizeof s);
    s.dwItem = item;
    if (mciSendCommandA(dev, MCI_STATUS, MCI_STATUS_ITEM, (DWORD_PTR)&s))
        return 0xFFFFFFFF;
    return (DWORD)s.dwReturn;
}

static void play(MCIDEVICEID dev, const char *what, HWND callback)
{
    MCI_PLAY_PARMS p;
    DWORD start, ended = 0;
    MCIERROR e;
    memset(&p, 0, sizeof p);
    p.dwCallback = (DWORD_PTR)callback;
    p.dwFrom = MCI_MAKE_TMSF(1, 0, 0, 0);
    p.dwTo = MCI_MAKE_TMSF(2, 0, 0, 0);
    at_window = 0;
    say("  play with %s\r\n", what);
    e = mciSendCommandA(dev, MCI_PLAY, MCI_NOTIFY | MCI_FROM | MCI_TO, (DWORD_PTR)&p);
    say("    returned %lu\r\n", e);
    start = GetTickCount();
    pump(1000);
    say("    after 1 s: %s\r\n",
        status(dev, MCI_STATUS_MODE) == MCI_MODE_PLAY ? "playing" : "not playing");
    while (GetTickCount() - start < 40000) {
        pump(200);
        if (status(dev, MCI_STATUS_MODE) != MCI_MODE_PLAY) {
            ended = 1;
            break;
        }
    }
    say("    the play %s\r\n", ended ? "ended" : "didn't end in 40 s");
    pump(5000);
    say("    messages at the window procedure: %d\r\n", at_window);
}

static void cd(void)
{
    MCI_OPEN_PARMSA o;
    MCI_SET_PARMS s;
    MCIERROR e;
    memset(&o, 0, sizeof o);
    o.lpstrDeviceType = "cdaudio";
    e = mciSendCommandA(0, MCI_OPEN, MCI_OPEN_TYPE, (DWORD_PTR)&o);
    say("A: open cdaudio: %lu\r\n", e);
    if (e)
        return;
    memset(&s, 0, sizeof s);
    s.dwTimeFormat = MCI_FORMAT_TMSF;
    mciSendCommandA(o.wDeviceID, MCI_SET, MCI_SET_TIME_FORMAT, (DWORD_PTR)&s);
    say("  tracks: %lu\r\n", status(o.wDeviceID, MCI_STATUS_NUMBER_OF_TRACKS));
    play(o.wDeviceID, "its window", win);
    play(o.wDeviceID, "window 0", 0);
    play(o.wDeviceID, "its window again", win);
    mciSendCommandA(o.wDeviceID, MCI_CLOSE, 0, 0);
}

static void format(IDirectSoundBuffer *b, const char *when)
{
    WAVEFORMATEX f;
    HRESULT r;
    memset(&f, 0, sizeof f);
    r = IDirectSoundBuffer_GetFormat(b, &f, sizeof f, 0);
    say("  %s: GetFormat %08lx, %u channel(s), %lu Hz, %u bits, block %u\r\n", when, r,
        f.nChannels, f.nSamplesPerSec, f.wBitsPerSample, f.nBlockAlign);
}

static void set(IDirectSoundBuffer *b, WORD channels, const char *when)
{
    WAVEFORMATEX f;
    HRESULT r;
    memset(&f, 0, sizeof f);
    f.wFormatTag = WAVE_FORMAT_PCM;
    f.nChannels = channels;
    f.nSamplesPerSec = 22050;
    f.wBitsPerSample = 16;
    f.nBlockAlign = (WORD)(2 * channels);
    f.nAvgBytesPerSec = 22050 * f.nBlockAlign;
    r = IDirectSoundBuffer_SetFormat(b, &f);
    say("  SetFormat 22050 Hz, 16 bits, %u channel(s): %08lx\r\n", channels, r);
    format(b, when);
}

static void sound(void)
{
    IDirectSound *ds = 0;
    IDirectSoundBuffer *b = 0;
    DSBUFFERDESC d;
    DSCAPS c;
    HRESULT r;
    int tries = 0;
    /* Windows' own start-up sound can hold the device. */
    while ((r = DirectSoundCreate(0, &ds, 0)) == DSERR_ALLOCATED && ++tries < 60)
        pump(1000);
    say("B: DirectSoundCreate %08lx\r\n", r);
    if (r)
        return;
    r = IDirectSound_SetCooperativeLevel(ds, win, DSSCL_PRIORITY);
    say("  SetCooperativeLevel(DSSCL_PRIORITY) %08lx\r\n", r);
    memset(&c, 0, sizeof c);
    c.dwSize = sizeof c;
    r = IDirectSound_GetCaps(ds, &c);
    say("  GetCaps %08lx: flags %08lx, hardware mixing buffers %lu, emulated driver %s\r\n", r,
        c.dwFlags, c.dwMaxHwMixingAllBuffers, c.dwFlags & DSCAPS_EMULDRIVER ? "yes" : "no");
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DSBCAPS_PRIMARYBUFFER | DSBCAPS_CTRL3D;
    r = IDirectSound_CreateSoundBuffer(ds, &d, &b, 0);
    say("  primary buffer %08lx\r\n", r);
    if (r)
        return;
    format(b, "at first");
    set(b, 1, "after one channel");
    set(b, 2, "after two channels");
    IDirectSoundBuffer_Release(b);
    IDirectSound_Release(ds);
}

void WINAPI WinMainCRTStartup(void)
{
    WNDCLASSA wc;
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(0);
    wc.lpszClassName = "nullntfy";
    RegisterClassA(&wc);
    win = CreateWindowExA(0, "nullntfy", "nullntfy", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 200,
                          100, 0, 0, wc.hInstance, 0);
    SetForegroundWindow(win);
    pump(500);
    cd();
    sound();
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
