/* JOYNONE.EXE: what WINMM's joystick calls return on Windows 98 SE
   with no joystick: joyGetNumDevs, then for each id joyGetDevCaps,
   joyGetPos and joyGetPosEx (JOY_RETURNALL), and what joyGetPosEx left
   in the JOYINFOEX it was given, which the probe fills with 5Ah first.
   Jane's F/A-18 Simulator sets its joystick up only when joyGetPos
   finds one. Then joyGetThreshold, joySetThreshold, joySetCapture and
   joyReleaseCapture for each id. Writes C:\PRB\JOYNONE.TXT. Built
   without the C runtime (build.cmd); WINMM is loaded with LoadLibrary. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <mmsystem.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void fill(void *out, unsigned count)
{
    volatile unsigned char *p = out;
    while (count--)
        *p++ = 0x5A;
}

/* The bytes that a call left other than 5Ah, by their place. */
static void changed(const char *name, void *at, unsigned size)
{
    unsigned char *b = at;
    unsigned i, n = 0;
    put("  %s:", name);
    for (i = 0; i < size; i++)
        if (b[i] != 0x5A && n++ < 24)
            put(" %u=%02X", i, b[i]);
    put(n > 24 ? " and %u more\r\n" : "\r\n", n - 24);
}

/* The fields of JOYCAPS with a known meaning, the strings up to their 0,
   and how many of the other bytes the call changed. */
static void changed_caps(JOYCAPSA *caps)
{
    unsigned char *b = (unsigned char *)caps;
    unsigned i, n = 0;
    for (i = 0; i < sizeof *caps; i++)
        n += b[i] != 0x5A;
    if (n == 0) {
        put("  JOYCAPS: as it was\r\n");
        return;
    }
    put("  JOYCAPS: wMid %u, wPid %u", caps->wMid, caps->wPid);
    put(", szPname \"%s\", szRegKey \"%s\"", caps->szPname, caps->szRegKey);
    put(", %u bytes changed in all\r\n", n);
}

typedef UINT(WINAPI *NumDevs)(void);
typedef MMRESULT(WINAPI *DevCaps)(UINT_PTR, LPJOYCAPSA, UINT);
typedef MMRESULT(WINAPI *Pos)(UINT, LPJOYINFO);
typedef MMRESULT(WINAPI *PosEx)(UINT, LPJOYINFOEX);
typedef MMRESULT(WINAPI *GetThreshold)(UINT, LPUINT);
typedef MMRESULT(WINAPI *SetThreshold)(UINT, UINT);
typedef MMRESULT(WINAPI *SetCapture_)(HWND, UINT, UINT, BOOL);
typedef MMRESULT(WINAPI *ReleaseCapture_)(UINT);

void start(void)
{
    HMODULE winmm;
    NumDevs num_devs;
    DevCaps dev_caps;
    Pos pos;
    PosEx pos_ex;
    static const UINT ids[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 0xFFFE, 0xFFFF,
                               0x10000, 0x1000F, 0x1FFFF, 0xFFFFFFFF};
    UINT id, i;
    JOYCAPSA caps;
    JOYINFO info;
    JOYINFOEX ex;
    static union {
        JOYINFOEX ex;
        char room[104];
    } big;
    DWORD *words;
    unsigned k;
    GetThreshold get_threshold;
    SetThreshold set_threshold;
    SetCapture_ capture;
    ReleaseCapture_ release;
    UINT threshold;
    HWND window;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\JOYNONE.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    winmm = LoadLibraryA("WINMM.DLL");
    num_devs = (NumDevs)GetProcAddress(winmm, "joyGetNumDevs");
    dev_caps = (DevCaps)GetProcAddress(winmm, "joyGetDevCapsA");
    pos = (Pos)GetProcAddress(winmm, "joyGetPos");
    pos_ex = (PosEx)GetProcAddress(winmm, "joyGetPosEx");
    put("joyGetNumDevs: %u\r\n", num_devs());
    for (i = 0; i < sizeof ids / sizeof *ids; i++) {
        id = ids[i];
        fill(&caps, sizeof caps);
        put("id %u: joyGetDevCaps %u", id, dev_caps(id, &caps, sizeof caps));
        fill(&info, sizeof info);
        put(", joyGetPos %u", pos(id, &info));
        fill(&ex, sizeof ex);
        ex.dwSize = sizeof ex;
        ex.dwFlags = JOY_RETURNALL;
        put(", joyGetPosEx %u, JOYINFOEX after:", pos_ex(id, &ex));
        words = (DWORD *)&ex;
        for (k = 0; k < sizeof ex / 4; k++)
            put(" %08X", words[k]);
        put("\r\n");
        changed_caps(&caps);
        changed("JOYINFO", &info, sizeof info);
    }
    /* Other sizes and flags of JOYINFOEX. */
    for (i = 0; i < 16; i++) {
        /* More than the structure is there, for the larger sizes. */
        static const DWORD size[] = {52, 52, 40, 0, 51, 53, 56, 104, 52, 52, 52, 52, 52, 52, 52, 52},
                           flags[] = {0, JOY_RETURNX, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x100, 0x200, 0x400, 0x800,
                                      0x10000, 0x20000, 0x40000, 0xFFFFFFFF};
        fill(&big, sizeof big);
        big.ex.dwSize = size[i];
        big.ex.dwFlags = flags[i];
        put("joyGetPosEx with size %u and flags %X: %u\r\n", size[i], flags[i], pos_ex(0, &big.ex));
        changed("past the flags", big.room + 8, sizeof big - 8);
    }
    /* Which of a wrong size and a wrong id counts. */
    for (i = 0; i < 12; i++) {
        static const DWORD size[] = {40, 51, 56};
        static const UINT some[] = {15, 16, 0xFFFF, 0xFFFFFFFF};
        fill(&big, sizeof big);
        big.ex.dwSize = size[i % 3];
        big.ex.dwFlags = JOY_RETURNALL;
        put("id %u: joyGetPosEx with size %u: %u\r\n", some[i / 3], size[i % 3], pos_ex(some[i / 3], &big.ex));
    }
    get_threshold = (GetThreshold)GetProcAddress(winmm, "joyGetThreshold");
    set_threshold = (SetThreshold)GetProcAddress(winmm, "joySetThreshold");
    capture = (SetCapture_)GetProcAddress(winmm, "joySetCapture");
    release = (ReleaseCapture_)GetProcAddress(winmm, "joyReleaseCapture");
    window = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 10, 10, 0, 0,
                             GetModuleHandleA(0), 0);
    for (i = 0; i < sizeof ids / sizeof *ids; i++) {
        id = ids[i];
        threshold = 0x5A5A5A5A;
        put("id %u: joyGetThreshold %u", id, get_threshold(id, &threshold));
        put(" with %08X", threshold);
        put(", joySetThreshold %u", set_threshold(id, 5));
        threshold = 0x5A5A5A5A;
        put(", then joyGetThreshold %u", get_threshold(id, &threshold));
        put(" with %08X", threshold);
        put(", joySetCapture %u", capture(window, id, 100, FALSE));
        put(", joyReleaseCapture %u\r\n", release(id));
    }
    /* Null pointers and a window that isn't there. */
    for (i = 0; i < 5; i++) {
        static const UINT some[] = {0, 15, 16, 0xFFFF, 0xFFFFFFFF};
        id = some[i];
        put("id %u: null joyGetDevCaps %u, joyGetPos %u, joyGetPosEx %u, joyGetThreshold %u", id,
            dev_caps(id, 0, sizeof caps), pos(id, 0), pos_ex(id, 0), get_threshold(id, 0));
        put(", joySetCapture without a window %u", capture(0, id, 100, FALSE));
        put(" and with a bad one %u\r\n", capture((HWND)0x1234, id, 100, FALSE));
        put("  joyGetDevCaps with size 0 %u", dev_caps(id, &caps, 0));
        put(" and 4 %u", dev_caps(id, &caps, 4));
        put(", null with size 0 %u\r\n", dev_caps(id, 0, 0));
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
