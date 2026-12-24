/* The commands, for the 16-bit and the 32-bit program. README.md says how
   to run them. */
#define LOG "C:\\PRB\\MCIEXEC.TXT"
#define OVER "C:\\PRB\\OVER.TXT"

/* No header declares it: Visual Basic programs look it up, as here. */
typedef BOOL(WINAPI *MCIEXECUTE)(LPCSTR);
typedef BOOL(WINAPI *ERRORSTRING)(DWORD, LPSTR, UINT);
typedef UINT(WINAPI *ERRORTEXT)(UINT, LPSTR, UINT);

/* Both programs write the log, and each line closes it. */
static void put(LPCSTR line) {
    HFILE out = _lopen(LOG, OF_WRITE | OF_SHARE_DENY_NONE);
    _llseek(out, 0, 2);
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
    _lclose(out);
}

static void run(MCIEXECUTE execute, LPCSTR command) {
    static char line[200];
    unsigned r;
    wsprintf(line, "\"%s\"", command);
    put(line);
    r = (unsigned)execute(command);
    wsprintf(line, "  returned %u", r);
    put(line);
}

/* What mciGetErrorString (mciGetErrorStringA) gives for each error it has
   a text for, and for a buffer of 12 and 0 bytes. */
static void texts(LPCSTR library, LPCSTR name) {
    static char text[300], line[400];
    ERRORSTRING error_string = (ERRORSTRING)GetProcAddress(LoadLibrary(library), name);
    unsigned e, r;
    put(name);
    for (e = 0; e < 514; e++) {
        lstrcpy(text, "untouched");
        r = (unsigned)error_string(e, text, sizeof text);
        if (!r && !text[0]) continue;
        wsprintf(line, "%u: %u \"%s\"", e, r, (LPSTR)text);
        put(line);
    }
    r = (unsigned)error_string(275, text, 12);
    wsprintf(line, "275 in 12 bytes: %u \"%s\"", r, (LPSTR)text);
    put(line);
    lstrcpy(text, "untouched");
    r = (unsigned)error_string(275, text, 0);
    wsprintf(line, "275 in 0 bytes: %u \"%s\"", r, (LPSTR)text);
    put(line);
    {
        static const DWORD more[5] = {9999, 0x10113, 0x20203, 0x10003, 0x10000};
        for (e = 0; e < 5; e++) {
            lstrcpy(text, "untouched");
            r = (unsigned)error_string(more[e], text, sizeof text);
            wsprintf(line, "%lX: %u \"%s\"", more[e], r, (LPSTR)text);
            put(line);
        }
    }
}

/* What waveOutGetErrorText and the three like it give. */
static void device_texts(LPCSTR library, LPCSTR name) {
    static char text[300], line[400];
    ERRORTEXT error_text = (ERRORTEXT)GetProcAddress(LoadLibrary(library), name);
    unsigned e, r;
    put(name);
    for (e = 0; e < 200; e++) {
        lstrcpy(text, "untouched");
        r = error_text(e, text, sizeof text);
        if (r && !text[0]) continue;
        wsprintf(line, "%u: %u \"%s\"", e, r, (LPSTR)text);
        put(line);
    }
    r = error_text(9999, text, sizeof text);
    wsprintf(line, "9999: %u", r);
    put(line);
}

static void all(LPCSTR library) {
    MCIEXECUTE execute = (MCIEXECUTE)GetProcAddress(LoadLibrary(library), "mciExecute");
    put(library);
    if (!execute) {
        put("  has no mciExecute");
        return;
    }
    run(execute, "open C:\\PRB\\NONE.MID type sequencer alias music");
    run(execute, "play music");
    run(execute, "play music from 5 wait");
    run(execute, "open waveaudio");
    run(execute, "status waveaudio mode");
    run(execute, "status waveaudio nothing");
    run(execute, "frobnicate waveaudio");
    run(execute, "close waveaudio");
    run(execute, "close waveaudio");
    run(execute, "play \"C:\\PRB\\NO NE.MID\"");
    run(execute, "play \"C:\\PRB\\NO NE.MID wait");
    run(execute, "play waveaudio!C:\\PRB\\NONE.WAV");
    run(execute, "  STOP   Music  wait");
    run(execute, "play music from \"1");
    run(execute, "open new type waveaudio");
    run(execute, "nonsense");
    run(execute, "");
    run(execute, "close all");
}
