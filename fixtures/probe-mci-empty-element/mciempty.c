/* MCI_OPEN with an empty element, a missing file, a folder and no element
   at all, for the devices that take files, and what the device it opens
   then does. The log is C:\MCIEMPTY\MCIEMPTY.TXT. */
#include <windows.h>
#include <mmsystem.h>

static HANDLE out;
static HWND frame;
static char line[600];

static void put(const char *text) {
    DWORD n;
    WriteFile(out, text, lstrlenA(text), &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
    FlushFileBuffers(out);
}

/* The MM_MCINOTIFY messages that come within 700 ms. */
static void notices(void) {
    DWORD start = GetTickCount();
    int count = 0;
    MSG msg;
    while (GetTickCount() - start < 700) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message == MM_MCINOTIFY) {
                wsprintfA(line, "    MM_MCINOTIFY %u, %s", msg.wParam,
                          GetTickCount() - start < 300 ? "at once" : "later");
                put(line);
                count++;
            }
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
    if (!count) put("    no MM_MCINOTIFY");
}

static void status(MCIDEVICEID id, DWORD item, const char *name) {
    MCI_STATUS_PARMS p;
    MCIERROR e;
    p.dwCallback = 0;
    p.dwReturn = 0x55555555;
    p.dwItem = item;
    p.dwTrack = 0;
    e = mciSendCommandA(id, MCI_STATUS, MCI_STATUS_ITEM, (DWORD_PTR)&p);
    wsprintfA(line, "    status %s: %lu, %lX", name, e, (DWORD)p.dwReturn);
    put(line);
}

/* What the open device does: the game's own calls and those beside them. */
static void use(MCIDEVICEID id) {
    MCI_PLAY_PARMS play;
    MCI_SEEK_PARMS seek;
    MCI_GENERIC_PARMS any;
    MCIERROR e;
    status(id, MCI_STATUS_MODE, "mode");
    status(id, MCI_STATUS_READY, "ready");
    status(id, MCI_STATUS_MEDIA_PRESENT, "media present");
    status(id, MCI_STATUS_LENGTH, "length");
    status(id, MCI_STATUS_POSITION, "position");
    status(id, MCI_STATUS_TIME_FORMAT, "time format");
    status(id, 0x4003, "4003");
    play.dwCallback = (DWORD_PTR)frame;
    play.dwFrom = play.dwTo = 0;
    e = mciSendCommandA(id, MCI_PLAY, MCI_NOTIFY, (DWORD_PTR)&play);
    wsprintfA(line, "    play notify: %lu", e);
    put(line);
    notices();
    status(id, MCI_STATUS_MODE, "mode");
    seek.dwCallback = 0;
    seek.dwTo = 0;
    e = mciSendCommandA(id, MCI_SEEK, MCI_SEEK_TO_START | MCI_WAIT, (DWORD_PTR)&seek);
    wsprintfA(line, "    seek to start: %lu", e);
    put(line);
    any.dwCallback = (DWORD_PTR)frame;
    e = mciSendCommandA(id, MCI_PAUSE, 0, (DWORD_PTR)&any);
    wsprintfA(line, "    pause: %lu", e);
    put(line);
    e = mciSendCommandA(id, MCI_RESUME, 0, (DWORD_PTR)&any);
    wsprintfA(line, "    resume: %lu", e);
    put(line);
    e = mciSendCommandA(id, MCI_STOP, MCI_NOTIFY, (DWORD_PTR)&any);
    wsprintfA(line, "    stop notify: %lu", e);
    put(line);
    notices();
}

static void open(const char *type, const char *element, DWORD flags) {
    MCI_OPEN_PARMSA p;
    MCIERROR e;
    ZeroMemory(&p, sizeof p);
    p.dwCallback = (DWORD_PTR)frame;
    p.wDeviceID = 0x7777;
    p.lpstrDeviceType = type;
    p.lpstrElementName = element;
    e = mciSendCommandA(0, MCI_OPEN, flags, (DWORD_PTR)&p);
    wsprintfA(line, "  flags %04lX, element %s: %lu, id %lu", flags,
              flags & MCI_OPEN_ELEMENT ? (element ? (*element ? element : "\"\"") : "NULL") : "none",
              e, (DWORD)p.wDeviceID);
    put(line);
    if (e == 0) {
        use(p.wDeviceID);
        e = mciSendCommandA(p.wDeviceID, MCI_CLOSE, 0, 0);
        wsprintfA(line, "    close: %lu", e);
        put(line);
    }
}

static void say(const char *command) {
    char text[200];
    MCIERROR e;
    text[0] = 0;
    e = mciSendStringA(command, text, sizeof text, frame);
    wsprintfA(line, "  %s: %lu, \"%s\"", command, e, text);
    put(line);
}

static void write(const char *name, const void *data, DWORD size) {
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    DWORD n;
    WriteFile(f, data, size, &n, NULL);
    CloseHandle(f);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    static const char *types[5] = {"sequencer", "waveaudio", "avivideo", "mpegvideo",
                                   "cdaudio"};
    /* A song with nothing but its end. */
    static const BYTE song[26] = {'M', 'T', 'h', 'd', 0, 0, 0, 6, 0, 0, 0, 1, 0, 96,
                                  'M', 'T', 'r', 'k', 0, 0, 0, 4, 0, 0xFF, 0x2F, 0};
    /* A WAV file of 400 samples, 8 bits, mono, 11025 Hz. */
    static BYTE wave[444] = {'R', 'I', 'F', 'F', 0xB4, 1, 0, 0, 'W', 'A', 'V', 'E',
                             'f', 'm', 't', ' ', 16, 0, 0, 0, 1, 0, 1, 0, 0x11, 0x2B, 0, 0,
                             0x11, 0x2B, 0, 0, 1, 0, 8, 0, 'd', 'a', 't', 'a', 0x90, 1, 0, 0};
    static const DWORD te = MCI_OPEN_TYPE | MCI_OPEN_ELEMENT;
    int i;
    out = CreateFileA("C:\\MCIEMPTY\\MCIEMPTY.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    frame = CreateWindowA("STATIC", "mciempty", WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, NULL, NULL,
                          inst, NULL);
    wsprintfA(line, "GetVersion %08lX", GetVersion());
    put(line);
    write("C:\\MCIEMPTY\\EMPTY.MID", song, sizeof song);
    write("C:\\MCIEMPTY\\ZERO.MID", song, 0);
    for (i = 44; i < 444; i++) wave[i] = 128;
    write("C:\\MCIEMPTY\\TONE.WAV", wave, sizeof wave);
    write("C:\\MCIEMPTY\\TO!NE.WAV", wave, sizeof wave);
    write("C:\\MCIEMPTY\\TONE.XYZ", wave, sizeof wave);
    wsprintfA(line, "waveOutGetNumDevs %u, midiOutGetNumDevs %u", waveOutGetNumDevs(),
              midiOutGetNumDevs());
    put(line);
    for (i = 0; i < 5; i++) {
        put(types[i]);
        open(types[i], "", te | MCI_WAIT);
        open(types[i], "", te);
        open(types[i], "", te | MCI_NOTIFY);
        notices();
        open(types[i], " ", te | MCI_WAIT);
        open(types[i], "C:\\MCIEMPTY\\NOFILE.MID", te | MCI_WAIT);
        open(types[i], "C:\\MCIEMPTY", te | MCI_WAIT);
        open(types[i], "C:\\MCIEMPTY\\", te | MCI_WAIT);
        open(types[i], "C:\\MCIEMPTY\\ZERO.MID", te | MCI_WAIT);
        open(types[i], NULL, MCI_OPEN_TYPE | MCI_WAIT);
    }
    put("sequencer, a song without notes");
    open("sequencer", "C:\\MCIEMPTY\\EMPTY.MID", te | MCI_WAIT);
    put("waveaudio, a short file");
    open("waveaudio", "C:\\MCIEMPTY\\TONE.WAV", te | MCI_WAIT);
    put("no type");
    open(NULL, "", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "sequencer", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "waveaudio", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "avivideo", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "cdaudio", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "sequencer!", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "waveaudio!", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "avivideo!", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "nodevice!", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "nodevice", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "waveaudio!C:\\MCIEMPTY\\TONE.WAV", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "C:\\MCIEMPTY\\TONE.WAV", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "C:\\MCIEMPTY\\TO!NE.WAV", MCI_OPEN_ELEMENT | MCI_WAIT);
    open(NULL, "C:\\MCIEMPTY\\TONE.XYZ", MCI_OPEN_ELEMENT | MCI_WAIT);
    open("nodevice", "", te | MCI_WAIT);
    put("command strings");
    for (i = 0; i < 5; i++) {
        {
            char command[80];
            wsprintfA(command, "open \"\" type %s alias a wait", types[i]);
            say(command);
        }
        say("status a mode");
        say("play a");
        say("close a");
        {
            char command[80];
            wsprintfA(command, "open new type %s alias a wait", types[i]);
            say(command);
        }
        say("status a mode");
        say("play a");
        say("close a");
        {
            char command[80];
            wsprintfA(command, "open %s alias a wait", types[i]);
            say(command);
        }
        say("status a mode");
        say("play a");
        say("close a");
    }
    say("open waveaudio!C:\\MCIEMPTY\\TONE.WAV alias a wait");
    say("close a");
    say("open C:\\MCIEMPTY\\TO!NE.WAV alias a wait");
    say("close a");
    say("open sequencer! alias a wait");
    say("status a mode");
    say("close a");
    say("open waveaudio! alias a wait");
    say("status a mode");
    say("close a");
    say("open nodevice alias a wait");
    say("open nodevice! alias a wait");
    put("done");
    CloseHandle(out);
    return 0;
}
