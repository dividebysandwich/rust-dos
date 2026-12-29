/* Whether a waveOut device plays after waveOutPause, waveOutReset and
 * waveOutRestart in different orders. One source for a 16-bit and a 32-bit
 * program. See README.md. */
#include <windows.h>
#include <mmsystem.h>

#ifdef _WIN32
#define LOG "C:\\PRB\\WAVRES32.TXT"
#else
#define LOG "C:\\PRB\\WAVRES16.TXT"
#endif
#define BLOCK 22050U
#define BLOCKS 3

static HFILE out;
static HWAVEOUT wave;
static HGLOBAL memory[BLOCKS];
static WAVEHDR FAR *block[BLOCKS];
static char line[300];

static void put(LPCSTR s)
{
    _lwrite(out, s, lstrlen(s));
    _lwrite(out, "\r\n", 2);
}

static void pass(DWORD ms)
{
    DWORD t = GetTickCount();
    MSG m;
    while (GetTickCount() - t < ms)
        if (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
}

static DWORD at(void)
{
    MMTIME t;
    t.wType = TIME_BYTES;
    if (waveOutGetPosition(wave, &t, sizeof t) || t.wType != TIME_BYTES)
        return 0xFFFFFFFF;
    return t.u.cb;
}

/* The position now, and 100, 200 and 400 ms later; the blocks' flags. */
static void look(LPSTR to)
{
    DWORD p[4];
    int i;
    p[0] = at();
    pass(100);
    p[1] = at();
    pass(100);
    p[2] = at();
    pass(200);
    p[3] = at();
    wsprintf(to, " | at %lu, then %lu, %lu, %lu | flags", p[0], p[1], p[2], p[3]);
    for (i = 0; i < BLOCKS; i++)
        wsprintf(to + lstrlen(to), " %lX", block[i]->dwFlags);
}

#ifdef _WIN32
static BOOL writes;
static DWORD in_call;

/* Writes the second block at the first one's WOM_DONE. */
static void CALLBACK called(HWAVEOUT h, UINT msg, DWORD inst, DWORD p1, DWORD p2)
{
    if (msg == WOM_DONE && writes) {
        writes = FALSE;
        in_call = ((WAVEHDR *)p1)->dwFlags;
        waveOutWrite(h, block[1], sizeof(WAVEHDR));
    }
}
#endif

/* P, R, S and W call waveOutPause, waveOutReset, waveOutRestart and
 * waveOutWrite, and - lets 150 ms pass. C calls waveOutClose, and with a w
 * at the start the device has a function that writes. */
static void run(UINT device, LPCSTR steps)
{
    PCMWAVEFORMAT f;
    LPCSTR s;
    int n = 0, i;
    UINT r;
    f.wf.wFormatTag = WAVE_FORMAT_PCM;
    f.wf.nChannels = 1;
    f.wf.nSamplesPerSec = 22050;
    f.wf.nAvgBytesPerSec = 22050;
    f.wf.nBlockAlign = 1;
    f.wBitsPerSample = 8;
    wsprintf(line, "%s:", steps);
#ifdef _WIN32
    writes = *steps == 'w';
    r = waveOutOpen(&wave, device, (void FAR *)&f, writes ? (DWORD)called : 0, 0,
                    writes ? CALLBACK_FUNCTION : 0);
#else
    r = waveOutOpen(&wave, device, (void FAR *)&f, 0, 0, 0);
#endif
    if (r) {
        wsprintf(line + lstrlen(line), " waveOutOpen gave %u", r);
        put(line);
        return;
    }
    for (i = 0; i < BLOCKS; i++) {
        block[i]->lpData = (LPSTR)(block[i] + 1);
        block[i]->dwBufferLength = BLOCK;
        block[i]->dwFlags = 0;
        block[i]->dwLoops = 0;
        waveOutPrepareHeader(wave, block[i], sizeof(WAVEHDR));
    }
    for (s = steps; *s; s++) {
        r = 0;
        if (*s == 'P')
            r = waveOutPause(wave);
        else if (*s == 'R')
            r = waveOutReset(wave);
        else if (*s == 'S')
            r = waveOutRestart(wave);
        else if (*s == 'C')
            r = waveOutClose(wave);
        else if (*s == 'W')
            r = waveOutWrite(wave, block[n++], sizeof(WAVEHDR));
        else
            pass(150);
        if (*s != '-' && *s != 'w')
            wsprintf(line + lstrlen(line), " %u", r);
    }
    look(line + lstrlen(line));
#ifdef _WIN32
    if (*steps == 'w')
        wsprintf(line + lstrlen(line), " | in the function %lX", in_call);
#endif
    waveOutReset(wave);
    for (i = 0; i < BLOCKS; i++)
        waveOutUnprepareHeader(wave, block[i], sizeof(WAVEHDR));
    wsprintf(line + lstrlen(line), " | closed %u", waveOutClose(wave));
    put(line);
}

static LPCSTR cases[] = {
    "W",     "PW",    "PWS",   "SW",    "RW",    "PRW",   "PRWS",
    "PRSW",  "RPW",   "PPRW",  "PRPW",  "PR",    "PWR",   "PWRW",
    "PWRSW", "W-P",   "W-PS",  "W-R",   "W-RW",  "W-PR",  "W-PRW",
    "W-PRPW", "W-PRPWS", "WC",  "PWC",   "PWCS",
#ifdef _WIN32
    "wWR",   "wPWR",  "wPWRP", "wPWRS",
#endif
    0};

static void probe(void)
{
    int i;
    unsigned k;
    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    out = _lcreat(LOG, 0);
    for (i = 0; i < BLOCKS; i++) {
        memory[i] = GlobalAlloc(GMEM_MOVEABLE | GMEM_SHARE, sizeof(WAVEHDR) + BLOCK);
        block[i] = (WAVEHDR FAR *)GlobalLock(memory[i]);
        for (k = 0; k < BLOCK; k++)
            ((BYTE FAR *)(block[i] + 1))[k] = (BYTE)(k & 32 ? 0x90 : 0x70);
    }
    wsprintf(line, "devices %u", waveOutGetNumDevs());
    put(line);
    put("== the wave mapper");
    for (i = 0; cases[i]; i++)
        run((UINT)WAVE_MAPPER, cases[i]);
    put("== device 0");
    for (i = 0; cases[i]; i++)
        run(0, cases[i]);
    put("done");
    _lclose(out);
}

#ifdef _WIN32
void start(void)
{
    probe();
    ExitProcess(0);
}
#else
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int show)
{
    (void)inst, (void)prev, (void)args, (void)show;
    probe();
    return 0;
}
#endif
