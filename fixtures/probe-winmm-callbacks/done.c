/* When WINMM calls the functions of CALLBACK_FUNCTION, against the calls
 * that cause them. See README.md. */
#include <windows.h>
#include <mmsystem.h>
#include <stdarg.h>
#include <stdio.h>

static char events[4000];
static CRITICAL_SECTION busy;
static DWORD main_thread;
static volatile LONG inside;
static volatile BOOL slow;
static WAVEHDR w[6];
static short samples[6][22050];
static MIDIHDR m[3];
static DWORD song[3][64];

static void put(const char *form, ...)
{
    char line[4400];
    DWORD n;
    HANDLE f;
    va_list a;
    va_start(a, form);
    n = vsprintf(line, form, a);
    va_end(a);
    line[n++] = '\r';
    line[n++] = '\n';
    f = CreateFileA("C:\\PRB\\DONE.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &n, 0);
    CloseHandle(f);
}

static void note(const char *form, ...)
{
    int at;
    va_list a;
    EnterCriticalSection(&busy);
    at = lstrlenA(events);
    if (at < (int)sizeof events - 100) {
        va_start(a, form);
        vsprintf(events + at, form, a);
        va_end(a);
    }
    LeaveCriticalSection(&busy);
}

static int nth(DWORD p)
{
    int i;
    for (i = 0; i < 6; i++)
        if (p == (DWORD)&w[i])
            return i;
    for (i = 0; i < 3; i++)
        if (p == (DWORD)&m[i])
            return i;
    return -1;
}

static void CALLBACK called(HANDLE h, UINT msg, DWORD inst, DWORD p1, DWORD p2)
{
    note(" %03X", msg);
    if (msg == MM_WOM_DONE)
        note("(%d flags %lX)", nth(p1), ((WAVEHDR *)p1)->dwFlags);
    if (msg == MM_MOM_DONE)
        note("(%d flags %lX)", nth(p1), ((MIDIHDR *)p1)->dwFlags);
    note(GetCurrentThreadId() == main_thread ? "own" : "other");
    if (slow) {
        DWORD t = GetTickCount();
        while (GetTickCount() - t < 30)
            ;
        note("/end");
    }
}

/* What was called up to the return, and in the time after it. */
static void after(const char *what, DWORD r)
{
    note(" |ret");
    Sleep(300);
    put("%s: %lu:%s", what, r, events);
    events[0] = 0;
}

static void wave(const char *how)
{
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 22050, 44100, 2, 16, 0};
    HWAVEOUT h;
    DWORD r;
    int i, k;
    put("== waveOut, %s", how);
    r = waveOutOpen(&h, WAVE_MAPPER, &f, (DWORD)called, 7, CALLBACK_FUNCTION);
    after("waveOutOpen", r);
    if (r)
        return;
    after("waveOutReset, nothing written", waveOutReset(h));
    for (i = 0; i < 6; i++) {
        memset(&w[i], 0, sizeof w[i]);
        w[i].lpData = (char *)samples[i];
        w[i].dwBufferLength = sizeof samples[i];
        waveOutPrepareHeader(h, &w[i], sizeof w[i]);
    }
    for (k = 0; k < 3; k++) {
        for (i = 0; i < 4; i++)
            waveOutWrite(h, &w[i], sizeof w[i]);
        Sleep(100);
        after("waveOutReset, 4 blocks", waveOutReset(h));
    }
    waveOutPause(h);
    for (i = 0; i < 2; i++)
        waveOutWrite(h, &w[i], sizeof w[i]);
    after("waveOutPause, 2 blocks", 0);
    after("waveOutReset, paused", waveOutReset(h));
    waveOutRestart(h);
    /* As Math Quest does: a write right after the reset. */
    for (i = 0; i < 3; i++)
        waveOutWrite(h, &w[i], sizeof w[i]);
    Sleep(100);
    r = waveOutReset(h);
    note(" |ret");
    waveOutWrite(h, &w[3], sizeof w[3]);
    note(" |written");
    Sleep(100);
    after("reset and write, then waveOutReset", waveOutReset(h) + 100 * r);
    slow = TRUE;
    for (i = 0; i < 3; i++)
        waveOutWrite(h, &w[i], sizeof w[i]);
    Sleep(100);
    after("waveOutReset, slow function", waveOutReset(h));
    slow = FALSE;
    for (i = 0; i < 6; i++)
        waveOutUnprepareHeader(h, &w[i], sizeof w[i]);
    after("waveOutClose", waveOutClose(h));
}

static void midi(const char *how)
{
    HMIDISTRM h;
    HMIDIOUT o;
    UINT id = MIDI_MAPPER;
    DWORD r;
    int i, k;
    put("== midiStream, %s", how);
    r = midiStreamOpen(&h, &id, 1, (DWORD)called, 7, CALLBACK_FUNCTION);
    after("midiStreamOpen", r);
    if (r == 0) {
        for (i = 0; i < 3; i++) {
            memset(&m[i], 0, sizeof m[i]);
            for (k = 0; k < 16; k++) {
                song[i][k * 3] = 24;
                song[i][k * 3 + 1] = 0;
                song[i][k * 3 + 2] = k & 1 ? 0x00003C90 : 0x00403C90;
            }
            m[i].lpData = (char *)song[i];
            m[i].dwBufferLength = m[i].dwBytesRecorded = 16 * 12;
            midiOutPrepareHeader((HMIDIOUT)h, &m[i], sizeof m[i]);
        }
        for (k = 0; k < 3; k++) {
            for (i = 0; i < 3; i++)
                midiStreamOut(h, &m[i], sizeof m[i]);
            midiStreamRestart(h);
            Sleep(100);
            if (k == 0)
                after("midiOutReset, 3 buffers", midiOutReset((HMIDIOUT)h));
            else if (k == 1)
                after("midiStreamStop, 3 buffers", midiStreamStop(h));
            else {
                slow = TRUE;
                after("midiOutReset, slow function", midiOutReset((HMIDIOUT)h));
                slow = FALSE;
            }
        }
        for (i = 0; i < 3; i++)
            midiStreamOut(h, &m[i], sizeof m[i]);
        midiStreamRestart(h);
        Sleep(100);
        after("midiStreamClose, 3 buffers", midiStreamClose(h));
    }
    put("== midiOut, %s", how);
    r = midiOutOpen(&o, MIDI_MAPPER, (DWORD)called, 7, CALLBACK_FUNCTION);
    after("midiOutOpen", r);
    if (r)
        return;
    memset(&m[0], 0, sizeof m[0]);
    memcpy(song[0], "\xF0\x7E\x7F\x09\x01\xF7", 6);
    m[0].lpData = (char *)song[0];
    m[0].dwBufferLength = m[0].dwBytesRecorded = 6;
    midiOutPrepareHeader(o, &m[0], sizeof m[0]);
    after("midiOutLongMsg", midiOutLongMsg(o, &m[0], sizeof m[0]));
    after("midiOutReset", midiOutReset(o));
    midiOutUnprepareHeader(o, &m[0], sizeof m[0]);
    after("midiOutClose", midiOutClose(o));
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int show)
{
    InitializeCriticalSection(&busy);
    main_thread = GetCurrentThreadId();
    DeleteFileA("C:\\PRB\\DONE.TXT");
    put("waveOutGetNumDevs %u midiOutGetNumDevs %u", waveOutGetNumDevs(),
        midiOutGetNumDevs());
    wave("normal priority");
    midi("normal priority");
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    wave("time critical");
    midi("time critical");
    put("done");
    return 0;
}
