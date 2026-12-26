/* MCICD: what Windows 98 SE's MCI CD audio device (MCICDA) does with a
 * play that starts in a data track. Test Drive: Off-Road 3 picks its
 * menu song from all the disc's tracks and asks for MCI_PLAY from TMSF
 * track 1 (the data track) to track 2 (#3564).
 *
 * It opens the cdaudio device as the game does, sets TMSF, lists each
 * track's type, start and length, then makes each play below, with a
 * STOP before it, and logs the return code and its text, the mode at
 * once and 1.5 s later, the position and current track then, and the
 * MM_MCINOTIFY code a notification brings within 3 s. The log is
 * C:\MCICD.TXT. Windows shuts down at the end. */
#include <windows.h>
#include <mmsystem.h>
#include <stdarg.h>


static HANDLE out;

/* With no C runtime, for the compiler's zeroing of structures. */
void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}
static HWND win;
static MCIDEVICEID dev;
static UINT notified;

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
        notified = (UINT)w;
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

/* Pump messages for ms milliseconds. */
static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG msg;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static DWORD status(DWORD item, DWORD track, DWORD *ret)
{
    MCI_STATUS_PARMS s;
    DWORD flags = MCI_STATUS_ITEM | MCI_WAIT;
    ZeroMemory(&s, sizeof s);
    s.dwItem = item;
    if (track) {
        s.dwTrack = track;
        flags |= MCI_TRACK;
    }
    DWORD e = mciSendCommandA(dev, MCI_STATUS, flags, (DWORD_PTR)&s);
    *ret = (DWORD)s.dwReturn;
    return e;
}

static void error_text(DWORD e)
{
    char text[128] = "";
    if (e)
        mciGetErrorStringA(e, text, sizeof text);
    say("%lu (%s)", e, text);
}

static void stop(void)
{
    mciSendCommandA(dev, MCI_STOP, MCI_WAIT, 0);
}

static void set_format(DWORD format)
{
    MCI_SET_PARMS p = {0};
    p.dwTimeFormat = format;
    DWORD e = mciSendCommandA(dev, MCI_SET, MCI_SET_TIME_FORMAT | MCI_WAIT, (DWORD_PTR)&p);
    say("SET time format %lu: ", format);
    error_text(e);
    say("\n");
}

static void mode_and_where(const char *when)
{
    DWORD mode = 0, pos = 0, track = 0;
    DWORD e1 = status(MCI_STATUS_MODE, 0, &mode);
    DWORD e2 = status(MCI_STATUS_POSITION, 0, &pos);
    DWORD e3 = status(MCI_STATUS_CURRENT_TRACK, 0, &track);
    say("  %s: mode %lu (e %lu), position %08lX (e %lu), current track %lu (e %lu)\n",
        when, mode, e1, pos, e2, track, e3);
}

/* A seek to `to` in the time format set. */
static void seek(const char *name, DWORD to)
{
    MCI_SEEK_PARMS s = {0};
    DWORD e;
    s.dwTo = to;
    stop();
    e = mciSendCommandA(dev, MCI_SEEK, MCI_TO | MCI_WAIT, (DWORD_PTR)&s);
    say("%s: SEEK to %08lX: ", name, to);
    error_text(e);
    say("\n");
    mode_and_where("after the seek");
}

/* A play: from and to as given, with the flags (MCI_FROM, MCI_TO). */
static void play(const char *name, DWORD flags, DWORD from, DWORD to)
{
    MCI_PLAY_PARMS p = {0};
    p.dwCallback = (DWORD_PTR)win;
    p.dwFrom = from;
    p.dwTo = to;
    stop();
    notified = 0;
    DWORD e = mciSendCommandA(dev, MCI_PLAY, flags | MCI_NOTIFY, (DWORD_PTR)&p);
    say("%s: PLAY flags %08lX from %08lX to %08lX: ", name, flags, from, to);
    error_text(e);
    say("\n");
    mode_and_where("at once");
    pump(1500);
    mode_and_where("after 1.5 s");
    pump(1500);
    say("  notification %u\n", notified);
    stop();
    pump(300);
}

void WINAPI WinMainCRTStartup(void)
{
    HINSTANCE inst = GetModuleHandleA(0);
    WNDCLASSA wc = {0};
    MCI_OPEN_PARMSA o = {0};
    DWORD e, n = 0, i, v;

    out = CreateFileA("C:\\MCICD.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    say("GetVersion %08lX\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = "mcicd";
    RegisterClassA(&wc);
    win = CreateWindowA("mcicd", "mcicd", WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, 0, 0, inst, 0);

    /* As the game opens it: MCI_OPEN_TYPE | MCI_OPEN_TYPE_ID, CD audio. */
    o.lpstrDeviceType = (LPCSTR)MCI_DEVTYPE_CD_AUDIO;
    e = mciSendCommandA(0, MCI_OPEN, MCI_OPEN_TYPE | MCI_OPEN_TYPE_ID | MCI_WAIT,
                        (DWORD_PTR)&o);
    say("OPEN: ");
    error_text(e);
    say(", device %u\n", o.wDeviceID);
    if (e)
        goto done;
    dev = o.wDeviceID;

    set_format(MCI_FORMAT_TMSF);
    e = status(MCI_STATUS_NUMBER_OF_TRACKS, 0, &n);
    say("tracks %lu (e %lu)\n", n, e);
    for (i = 1; i <= n; i++) {
        DWORD type = 0, start = 0, len = 0;
        DWORD e1 = status(MCI_CDA_STATUS_TYPE_TRACK, i, &type);
        DWORD e2 = status(MCI_STATUS_POSITION, i, &start);
        DWORD e3 = status(MCI_STATUS_LENGTH, i, &len);
        say("track %lu: type %lu (e %lu), start %08lX (e %lu), length %08lX (e %lu)\n",
            i, type, e1, start, e2, len, e3);
    }
    mode_and_where("after open");

    /* The game's play, then the same from an audio track. */
    play("A data to audio start (the game's)", MCI_FROM | MCI_TO, 1, 2);
    play("B audio track 2 to 3", MCI_FROM | MCI_TO, 2, 3);
    play("C data track, no end", MCI_FROM, 1, 0);
    play("D data track 1 to 3", MCI_FROM | MCI_TO, 1, 3);
    play("E last audio track, no end", MCI_FROM, n, 0);

    /* A seek into the data track, then a play from there. */
    {
        MCI_SEEK_PARMS s = {0};
        s.dwTo = 1;
        stop();
        e = mciSendCommandA(dev, MCI_SEEK, MCI_TO | MCI_WAIT, (DWORD_PTR)&s);
        say("SEEK to track 1: ");
        error_text(e);
        say("\n");
        mode_and_where("after seek");
        play("F after the seek, no from", 0, 0, 0);
    }

    /* The same in MSF: in the data track, and at track 2's start. */
    set_format(MCI_FORMAT_MSF);
    for (i = 1; i <= 2; i++) {
        DWORD start = 0;
        status(MCI_STATUS_POSITION, i, &start);
        say("track %lu start in MSF %08lX\n", i, start);
        if (i == 2)
            v = start;
    }
    play("G MSF 00:02:00 to 00:10:00", MCI_FROM | MCI_TO, MCI_MAKE_MSF(0, 2, 0),
         MCI_MAKE_MSF(0, 10, 0));
    play("H MSF 00:02:00 to track 2's start", MCI_FROM | MCI_TO, MCI_MAKE_MSF(0, 2, 0), v);
    play("I MSF 00:00:00 to 00:10:00", MCI_FROM | MCI_TO, MCI_MAKE_MSF(0, 0, 0),
         MCI_MAKE_MSF(0, 10, 0));
    play("O MSF 00:10:00 in data, no end", MCI_FROM, MCI_MAKE_MSF(0, 10, 0), 0);
    seek("L MSF 00:00:00", MCI_MAKE_MSF(0, 0, 0));
    seek("M MSF 00:10:00", MCI_MAKE_MSF(0, 10, 0));

    set_format(MCI_FORMAT_TMSF);
    play("N TMSF track 1 at 0:10:00 to track 3", MCI_FROM | MCI_TO,
         MCI_MAKE_TMSF(1, 0, 10, 0), 3);

    /* Milliseconds. */
    set_format(MCI_FORMAT_MILLISECONDS);
    play("J ms 2000 to 10000", MCI_FROM | MCI_TO, 2000, 10000);
    play("K ms 0 to 10000", MCI_FROM | MCI_TO, 0, 10000);
    play("P ms 2000, no end", MCI_FROM, 2000, 0);
    seek("Q ms 0", 0);

    mciSendCommandA(dev, MCI_CLOSE, MCI_WAIT, 0);
done:
    say("end\n");
    FlushFileBuffers(out);
    CloseHandle(out);
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCE, 0);
    ExitProcess(0);
}
