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
    UINT n, id, limit;
    JOYCAPSA caps;
    JOYINFO info;
    JOYINFOEX ex;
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
    n = num_devs();
    put("joyGetNumDevs: %u\r\n", n);
    limit = n < 16 ? n : 16;
    for (id = 0; id < limit + 1; id++) {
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
    }
    get_threshold = (GetThreshold)GetProcAddress(winmm, "joyGetThreshold");
    set_threshold = (SetThreshold)GetProcAddress(winmm, "joySetThreshold");
    capture = (SetCapture_)GetProcAddress(winmm, "joySetCapture");
    release = (ReleaseCapture_)GetProcAddress(winmm, "joyReleaseCapture");
    window = CreateWindowExA(0, "STATIC", "", WS_POPUP, 0, 0, 10, 10, 0, 0,
                             GetModuleHandleA(0), 0);
    for (id = 0; id < limit + 1; id++) {
        threshold = 0x5A5A5A5A;
        put("id %u: joyGetThreshold %u", id, get_threshold(id, &threshold));
        put(" with %08X", threshold);
        put(", joySetThreshold %u", set_threshold(id, 5));
        put(", joySetCapture %u", capture(window, id, 100, FALSE));
        put(", joyReleaseCapture %u\r\n", release(id));
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
