/* MCIKEY.EXE: which keywords of the digital video command set
   mciSendString takes for an AVI on MCIAVI, and what "open ... nostatic"
   does to the system palette on an 8-bit desktop. Writes C:\PRB\MCIKEY.TXT:
   each command string, its result and the text it gives. C:\PRB\T.AVI is
   make_avi.py's. Built without the C runtime. */
#include <windows.h>
#include <mmsystem.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static MCIERROR mci(const char *command)
{
    char text[256];
    MCIERROR e;
    text[0] = 0;
    e = mciSendStringA(command, text, 256, 0);
    put("'%s' = %lu '%s'\r\n", command, e, text);
    pump();
    return e;
}

static const char *const opens[] = {
    "type avivideo",
    "type avivideo nostatic",
    "type avivideo nostatic wait",
    "type avivideo nostatic style child",
    "type avivideo 16bit",
    "type avivideo 32bit",
    "type avivideo static",
    "type avivideo bogus",
};

/* Commands for the open AVI, "v". */
static const char *const commands[] = {
    "capability v can freeze", "capability v can lock", "capability v can reverse",
    "capability v can stretch", "capability v can stretch input", "capability v can test",
    "capability v has still", "capability v maximum play rate", "capability v minimum play rate",
    "capability v windows", "capability v palettes",
    "configure v test", "cue v input test", "cue v output test", "cue v to 1 test",
    "info v usage", "info v audio algorithm", "info v video quality",
    "set v seek exactly on", "set v seek exactly off", "set v speed 1000", "set v still file format rdib",
    "set v file format avi",
    "setaudio v volume to 500", "setaudio v left volume to 500", "setaudio v bass to 500",
    "setaudio v stream to 1", "setaudio v on",
    "setvideo v brightness to 1000", "setvideo v color to 1000", "setvideo v contrast to 1000",
    "setvideo v tint to 1000", "setvideo v gamma to 1000", "setvideo v stream to 1",
    "setvideo v palette color 1 to 5", "setvideo v palette handle to 0", "setvideo v on",
    "signal v at 1 uservalue 5", "signal v cancel uservalue 5",
    "status v audio", "status v video", "status v volume", "status v left volume", "status v bass",
    "status v brightness", "status v bitsperpel", "status v bitspersample", "status v speed",
    "status v seek exactly", "status v forward", "status v file format", "status v file mode",
    "status v file completion", "status v frame rate", "status v nominal frame rate",
    "status v frames skipped", "status v play speed", "status v audio breaks", "status v monitor",
    "status v pause mode", "status v reference 1", "status v size", "status v smpte",
    "status v unsaved", "status v audio stream", "status v video stream", "status v window visible",
    "status v samplespersec", "status v bogus",
    "play v from 0 to 1 test", "play v repeat test", "play v reverse test", "play v window test",
    "play v fullscreen test", "play v fullscreen by 2 test",
    "put v client at 0 0 40 30", "put v window client at 0 0 40 30", "put v frame at 0 0 32 24",
    "where v client", "where v window max", "where v source max",
    "step v by 1", "step v reverse", "seek v to 0", "stop v hold", "pause v", "resume v",
    "update v paint test", "realize v normal", "realize v background",
    "freeze v", "unfreeze v", "monitor v input", "quality v video", "list v video algorithm count",
    "undo v", "reserve v size 1", "restore v from x", "save v x abort", "copy v", "cut v", "paste v",
    "delete v from 0 to 1 test", "capture v as c:\\x.bmp test", "load v c:\\prb\\t.avi test",
    "record v test", "break v on 65", "window v state show", "window v stretch", "window v fixed",
};

/* The opens of other devices, and which error comes first. */
static const char *const others[] = {
    "open new type waveaudio alias w parent 5", "open new type waveaudio nostatic", "open new alias w nostatic",
    "open C:\\PRB\\NONE.WAV alias w nostatic", "open C:\\PRB\\NONE.XYZ alias w nostatic",
    "open C:\\PRB\\NONE.WAV alias w nostatic style", "open waveaudio alias w nostatic",
    "open waveaudio alias w style child", "open waveaudio alias w style popup",
    "open new type waveaudio alias w nostatic nostatic", "open x type nodevice alias w nostatic",
    "open sequencer alias w", "open sequencer alias w nostatic", "open sequencer alias w style child",
    "open cdaudio alias w", "open cdaudio alias w nostatic", "open cdaudio alias w style child",
    "open C:\\PRB\\T.AVI type mpegvideo alias w", "open C:\\PRB\\T.AVI type mpegvideo alias w nostatic",
    "open C:\\PRB\\T.AVI type mpegvideo alias w style child", "open C:\\PRB\\T.AVI type mpegvideo alias w bogus",
    "open C:\\PRB\\T.AVI alias w style child", "open C:\\PRB\\T.AVI alias w nostatic nostatic",
    "open C:\\PRB\\T.AVI nostatic", "open avivideo alias w nostatic",
};

static void palette(const char *when)
{
    PALETTEENTRY e[256];
    HDC dc = GetDC(0);
    int k, j, own = 0, n = 0;
    char front[64];
    GetSystemPaletteEntries(dc, 0, 256, e);
    /* A static color that the picture's own took the place of. */
    for (k = 0; k < 20; k++) {
        PALETTEENTRY s;
        GetPaletteEntries(GetStockObject(DEFAULT_PALETTE), k, 1, &s);
        if (*(DWORD *)&s << 8 != *(DWORD *)&e[k < 10 ? k : 236 + k] << 8)
            n++;
    }
    /* The file's colors that are there (make_avi.py). */
    for (k = 0; k < 256; k++)
        for (j = 0; j < 256; j++)
            if (e[j].peRed == 255 - k && e[j].peGreen == (BYTE)(k * 7) && e[j].peBlue == k) {
                own++;
                break;
            }
    front[0] = 0;
    GetClassNameA(GetForegroundWindow(), front, sizeof front);
    put("  %s: GetSystemPaletteUse %u, static colors gone %d, the file's colors there %d, in front %s\r\n", when,
        GetSystemPaletteUse(dc), n, own, front);
    ReleaseDC(0, dc);
}

static void movie(const char *flag, const char *play)
{
    char command[128], text[64];
    HWND window = 0;
    int k;
    wsprintfA(command, "open avivideo!C:\\PRB\\T.AVI %s alias v", flag);
    if (mci(command))
        return;
    palette("open");
    text[0] = 0;
    mciSendStringA("status v window handle", text, sizeof text, 0);
    for (k = 0; text[k]; k++)
        window = (HWND)((DWORD)window * 10 + text[k] - '0');
    mci(play);
    SetForegroundWindow(window);
    for (k = 0; k < 10; k++) {
        Sleep(50);
        pump();
    }
    palette("playing");
    mci("stop v");
    palette("stopped");
    mci("close v");
    pump();
    palette("closed");
}

void start(void)
{
    char command[128];
    DEVMODEA mode;
    int k;
    LONG depth;
    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\MCIKEY.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    for (k = 0; k < sizeof opens / sizeof *opens; k++) {
        wsprintfA(command, "open C:\\PRB\\T.AVI alias v %s", opens[k]);
        if (!mci(command))
            mci("close v");
    }
    mci("open new type waveaudio alias w nostatic");
    mci("close w");
    mci("open new type waveaudio alias w style child");
    mci("close w");
    for (k = 0; k < sizeof others / sizeof *others; k++)
        if (!mci(others[k]))
            mci(k == 23 ? "close C:\\PRB\\T.AVI" : "close w");
    mci("open C:\\PRB\\T.AVI alias v type avivideo");
    for (k = 0; k < sizeof commands / sizeof *commands; k++)
        mci(commands[k]);
    mci("close v");
    for (k = 0; k < sizeof mode; k++)
        ((volatile char *)&mode)[k] = 0;
    mode.dmSize = sizeof mode;
    mode.dmBitsPerPel = 8;
    mode.dmPelsWidth = 640;
    mode.dmPelsHeight = 480;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    depth = ChangeDisplaySettingsA(&mode, 0);
    put("8 bits: %ld\r\n", depth);
    pump();
    Sleep(500);
    palette("before");
    movie("", "play v from 0 repeat");
    movie("nostatic", "play v from 0 repeat");
    movie("", "play v fullscreen from 0 repeat");
    movie("nostatic", "play v fullscreen from 0 repeat");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
