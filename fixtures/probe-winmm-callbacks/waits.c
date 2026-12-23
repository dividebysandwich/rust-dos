/* Functions of CALLBACK_FUNCTION that wait, are busy or write blocks
 * themselves, against waveOutReset and the other calls. See README.md. */
#include <windows.h>
#include <mmsystem.h>
#include <stdarg.h>
#include <stdio.h>

static char events[4000];
static CRITICAL_SECTION busy;
static volatile LONG inside, steps;
static volatile int how;
static HANDLE go;
static HWAVEOUT out;
static WAVEHDR w[6];
static short samples[6][22050];
static MIDIHDR m;
static char sysex[6] = "\xF0\x7E\x7F\x09\x01\xF7";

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
    f = CreateFileA("C:\\PRB\\WAITS.TXT", GENERIC_WRITE, 0, 0, OPEN_ALWAYS, 0, 0);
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

enum { QUICK, SPINS, SLEEPS, WAITS, REFILLS, RESETS, CLOSES, STAYS };

static void spin(DWORD ms)
{
    DWORD t = GetTickCount();
    while (GetTickCount() - t < ms)
        ;
}

static void busy_for(DWORD ms)
{
    if (how == SPINS)
        spin(ms);
    if (how == SLEEPS)
        Sleep(ms);
    if (how == WAITS)
        note(WaitForSingleObject(go, 500) ? "timeout" : "got");
}

static void CALLBACK called(HANDLE h, UINT msg, DWORD inst, DWORD p1, DWORD p2)
{
    inside = 1;
    note(" %03X", msg);
    if (msg == MM_WOM_DONE)
        note("(%d)", (int)((WAVEHDR *)p1 - w));
    if (how == REFILLS && msg == MM_WOM_DONE)
        note("wrote%u", waveOutWrite(out, (WAVEHDR *)p1, sizeof(WAVEHDR)));
    if (how == RESETS && msg == MM_WOM_DONE) {
        how = QUICK;
        note("reset%u", waveOutReset(out));
    }
    if (how == CLOSES && msg == MM_WOM_DONE) {
        how = QUICK;
        note("close%u", waveOutClose(out));
    }
    while (how == STAYS)
        Sleep(100);
    busy_for(60);
    note("/end");
    inside = 0;
}

static void CALLBACK timer(UINT id, UINT msg, DWORD inst, DWORD a, DWORD b)
{
    inside = 1;
    note(" timer");
    if (inst)
        Sleep(200);
    else
        spin(200);
    note("/timer");
    inside = 0;
}

static void after(const char *what, DWORD r)
{
    note(" |ret");
    SetEvent(go);
    Sleep(900);
    ResetEvent(go);
    put("%s: %lu:%s", what, r, events);
    events[0] = 0;
    steps++;
}

/* Ends a probe that hangs. */
static DWORD WINAPI watch(void *p)
{
    LONG last = -1;
    int still = 0;
    for (;;) {
        Sleep(1000);
        still = steps == last ? still + 1 : 0;
        last = steps;
        if (still == 12) {
            put("hangs:%s", events);
            put("done");
            TerminateProcess(GetCurrentProcess(), 1);
        }
    }
    return 0;
}

static void blocks(int n)
{
    int i;
    for (i = 0; i < n; i++)
        waveOutWrite(out, &w[i], sizeof w[i]);
}

/* Wait for the function to be inside a call. */
static void until_inside(void)
{
    DWORD t = GetTickCount();
    while (!inside && GetTickCount() - t < 6000)
        Sleep(1);
    note(" |in%ld", inside);
}

static void all(const char *at)
{
    static const char *names[] = {"quick", "spins", "sleeps", "waits"};
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 22050, 44100, 2, 16, 0};
    HMIDIOUT o;
    char what[80];
    DWORD r;
    int i;
    put("== %s", at);
    for (i = SPINS; i <= WAITS; i++) {
        how = i;
        r = waveOutOpen(&out, WAVE_MAPPER, &f, (DWORD)called, 0, CALLBACK_FUNCTION);
        wsprintfA(what, "%s, waveOutOpen", names[i]);
        after(what, r);
        how = QUICK;
        for (r = 0; r < 6; r++) {
            memset(&w[r], 0, sizeof w[r]);
            w[r].lpData = (char *)samples[r];
            w[r].dwBufferLength = sizeof samples[r];
            waveOutPrepareHeader(out, &w[r], sizeof w[r]);
        }
        blocks(3);
        Sleep(100);
        how = i;
        r = waveOutReset(out);
        wsprintfA(what, "%s, waveOutReset, 3 blocks", names[i]);
        after(what, r);
        /* A block that ends by itself, and a reset while its call runs. */
        w[0].dwBufferLength = 4410;
        blocks(1);
        until_inside();
        r = waveOutReset(out);
        wsprintfA(what, "%s, waveOutReset in the call", names[i]);
        after(what, r);
        blocks(3);
        until_inside();
        r = waveOutReset(out);
        wsprintfA(what, "%s, waveOutReset in the call, 2 more blocks", names[i]);
        after(what, r);
        r = waveOutClose(out);
        wsprintfA(what, "%s, waveOutClose", names[i]);
        after(what, r);
    }
    how = QUICK;
    waveOutOpen(&out, WAVE_MAPPER, &f, (DWORD)called, 0, CALLBACK_FUNCTION);
    w[0].dwBufferLength = sizeof samples[0];
    for (i = 0; i < 2; i++) {
        blocks(3);
        Sleep(100);
        timeSetEvent(20, 1, timer, i, TIME_ONESHOT);
        until_inside();
        r = waveOutReset(out);
        after(i ? "a timer's function sleeps, waveOutReset, 3 blocks"
                : "a timer's function spins, waveOutReset, 3 blocks", r);
    }
    waveOutClose(out);
    Sleep(200);
    events[0] = 0;
    for (i = SPINS; i <= WAITS; i++) {
        how = QUICK;
        midiOutOpen(&o, MIDI_MAPPER, (DWORD)called, 0, CALLBACK_FUNCTION);
        memset(&m, 0, sizeof m);
        m.lpData = sysex;
        m.dwBufferLength = m.dwBytesRecorded = 6;
        midiOutPrepareHeader(o, &m, sizeof m);
        Sleep(100);
        events[0] = 0;
        how = i;
        r = midiOutLongMsg(o, &m, sizeof m);
        wsprintfA(what, "%s, midiOutLongMsg", names[i]);
        after(what, r);
        midiOutUnprepareHeader(o, &m, sizeof m);
        r = midiOutClose(o);
        wsprintfA(what, "%s, midiOutClose", names[i]);
        after(what, r);
    }
}

static void refill(void)
{
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 22050, 44100, 2, 16, 0};
    DWORD r;
    put("== the function writes the block again");
    how = QUICK;
    waveOutOpen(&out, WAVE_MAPPER, &f, (DWORD)called, 0, CALLBACK_FUNCTION);
    events[0] = 0;
    blocks(2);
    Sleep(100);
    how = REFILLS;
    r = waveOutReset(out);
    note(" |ret");
    after("waveOutReset, then waveOutClose", waveOutClose(out) + 100 * r);
    how = QUICK;
    after("waveOutReset", waveOutReset(out));
    after("waveOutClose", waveOutClose(out));
}

/* Blocks that end by themselves, then calls that wait meanwhile. */
static void natural(void)
{
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 22050, 44100, 2, 16, 0};
    MMTIME at;
    DWORD r, t;
    int i;
    put("== blocks that end by themselves");
    for (i = QUICK; i <= STAYS; i++) {
        if (i == REFILLS)
            continue;
        how = QUICK;
        waveOutOpen(&out, WAVE_MAPPER, &f, (DWORD)called, 0, CALLBACK_FUNCTION);
        for (r = 0; r < 6; r++) {
            memset(&w[r], 0, sizeof w[r]);
            w[r].lpData = (char *)samples[r];
            w[r].dwBufferLength = r ? sizeof samples[r] : 8820;
            waveOutPrepareHeader(out, &w[r], sizeof w[r]);
        }
        Sleep(200);
        events[0] = 0;
        inside = 0;
        how = i;
        t = GetTickCount();
        blocks(3);
        until_inside();
        at.wType = TIME_BYTES;
        waveOutGetPosition(out, &at, sizeof at);
        put("%d: after %lu ms, position %lu", i, GetTickCount() - t, at.u.cb);
        r = waveOutReset(out);
        after("waveOutReset", r);
        how = QUICK;
        after("waveOutClose", waveOutClose(out));
    }
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR line, int show)
{
    DWORD id;
    InitializeCriticalSection(&busy);
    go = CreateEventA(0, TRUE, FALSE, 0);
    DeleteFileA("C:\\PRB\\WAITS.TXT");
    CreateThread(0, 0, watch, 0, 0, &id);
    all("normal priority");
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    all("time critical");
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
    refill();
    natural();
    put("done");
    return 0;
}
