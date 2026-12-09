/* WAVLAT.EXE: how long after waveOutWrite Windows 98 SE marks a block
   WHDR_DONE, on a device that was idle and on one that is playing
   (#3619: Miles Sound System's latency test in Longbow Gold). Writes
   C:\WAVLAT\WAVLAT.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <mmsystem.h>

static HANDLE log;
static LARGE_INTEGER freq;
static volatile LONG callbacks;
static LARGE_INTEGER cb_at[16];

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

static LONGLONG now_qpc(void)
{
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.QuadPart;
}

/* Microseconds from `a` to `b`, performance counter ticks. */
static DWORD micros(LONGLONG a, LONGLONG b)
{
    return (DWORD)MulDiv((int)(DWORD)(b - a), 1000000, (int)freq.LowPart);
}

static WAVEHDR *volatile cb_hdr[16];

static void CALLBACK on_wave(HWAVEOUT h, UINT msg, DWORD inst, DWORD p1, DWORD p2)
{
    if (msg == WOM_DONE) {
        LONG n = callbacks;
        if (n < 16) {
            QueryPerformanceCounter(&cb_at[n]);
            cb_hdr[n] = (WAVEHDR *)p1;
        }
        callbacks = n + 1;
    }
}

static unsigned char silence[65536];
static WAVEHDR hdr[4];
/* A header of its own for each block of `idle_block`, so that a block
   the driver still holds is never written again. */
static WAVEHDR idle_hdr[16];
static int idle_used;

/* Miles's test: a block of `bytes`, written to an idle device. Logs
   whether WHDR_DONE was set when timeGetTime first moved on after the
   write, timeGetTime's milliseconds to WHDR_DONE as Miles counts them,
   and the performance counter's microseconds from the write to the
   flag and to WOM_DONE, with whether that WOM_DONE was for this block.
   Each block has a header of its own, and a block that isn't done
   after a second is taken back with waveOutReset. */
static void idle_block(HWAVEOUT wo, DWORD bytes, int round)
{
    WAVEHDR *h = &idle_hdr[idle_used++ & 15];
    DWORD t0, t1, done_at_tick, done, spins = 0;
    LONGLONG w, d;
    MMRESULT r, p, reset = 0, u;
    MMTIME pos;
    h->lpData = (LPSTR)silence;
    h->dwBufferLength = bytes;
    h->dwFlags = 0;
    h->dwLoops = 0;
    p = waveOutPrepareHeader(wo, h, sizeof(*h));
    callbacks = 0;
    cb_hdr[0] = 0;
    w = now_qpc();
    r = waveOutWrite(wo, h, sizeof(*h));
    t0 = timeGetTime();
    while (timeGetTime() == t0)
        spins++;
    done_at_tick = h->dwFlags & WHDR_DONE;
    t1 = timeGetTime();
    while (!(h->dwFlags & WHDR_DONE) && timeGetTime() - t0 < 1000)
        ;
    d = now_qpc();
    t1 = timeGetTime() - t0;
    done = h->dwFlags & WHDR_DONE;
    Sleep(50);
    pos.wType = TIME_BYTES;
    waveOutGetPosition(wo, &pos, sizeof(pos));
    if (!done)
        reset = waveOutReset(wo);
    u = waveOutUnprepareHeader(wo, h, sizeof(*h));
    put("idle %u bytes round %d: prepare %u, write %u, done at first tick %u, done %u, "
        "timeGetTime to done %u ms, write to done flag %u us, write to WOM_DONE %u us, "
        "callbacks %d, first for this block %u, position %u, reset %u, unprepare %u\r\n",
        bytes, round, p, r, done_at_tick ? 1 : 0, done ? 1 : 0, t1, micros(w, d),
        callbacks ? micros(w, cb_at[0].QuadPart) : 0, (int)callbacks,
        cb_hdr[0] == h ? 1 : 0, pos.u.cb, reset, u);
}

/* Miles's test as Miles runs it: the device opened afresh in `f`, one
   block of 32 bytes, and the device closed. */
static void fresh_device(WAVEFORMATEX *f, int round)
{
    HWAVEOUT wo;
    MMRESULT r = waveOutOpen(&wo, WAVE_MAPPER, f, (DWORD)on_wave, 0, CALLBACK_FUNCTION);
    if (r) {
        put("fresh device round %d: waveOutOpen %u\r\n", round, r);
        return;
    }
    put("fresh device round %d: ", round);
    idle_block(wo, 32, round);
    waveOutReset(wo);
    put("fresh device round %d: waveOutClose %u\r\n", round, waveOutClose(wo));
}

/* Four blocks of `bytes` written one after another to an idle device:
   the microseconds from the first write to each block's WHDR_DONE. */
static void stream(HWAVEOUT wo, DWORD bytes)
{
    LONGLONG w, d[4];
    int i, left = 4;
    for (i = 0; i < 4; i++) {
        hdr[i].lpData = (LPSTR)silence;
        hdr[i].dwBufferLength = bytes;
        hdr[i].dwFlags = 0;
        hdr[i].dwLoops = 0;
        waveOutPrepareHeader(wo, &hdr[i], sizeof(hdr[i]));
        d[i] = 0;
    }
    w = now_qpc();
    for (i = 0; i < 4; i++)
        waveOutWrite(wo, &hdr[i], sizeof(hdr[i]));
    while (left > 0 && micros(w, now_qpc()) < 5000000) {
        for (i = 0; i < 4; i++) {
            if (!d[i] && (hdr[i].dwFlags & WHDR_DONE)) {
                d[i] = now_qpc();
                left--;
            }
        }
    }
    put("stream of 4 x %u bytes: done after %u, %u, %u, %u us\r\n", bytes,
        d[0] ? micros(w, d[0]) : 0, d[1] ? micros(w, d[1]) : 0, d[2] ? micros(w, d[2]) : 0,
        d[3] ? micros(w, d[3]) : 0);
    for (i = 0; i < 4; i++)
        waveOutUnprepareHeader(wo, &hdr[i], sizeof(hdr[i]));
}

/* A block of `bytes` written while another of `playing` bytes plays,
   `after` ms after that one was written: microseconds from the second
   write to its WHDR_DONE, and from the first block's WHDR_DONE to it. */
static void behind(HWAVEOUT wo, DWORD playing, DWORD bytes, DWORD after)
{
    LONGLONG w, w2, d1 = 0, d2 = 0;
    int i;
    for (i = 0; i < 2; i++) {
        hdr[i].lpData = (LPSTR)silence;
        hdr[i].dwBufferLength = i ? bytes : playing;
        hdr[i].dwFlags = 0;
        hdr[i].dwLoops = 0;
        waveOutPrepareHeader(wo, &hdr[i], sizeof(hdr[i]));
    }
    w = now_qpc();
    waveOutWrite(wo, &hdr[0], sizeof(hdr[0]));
    while (micros(w, now_qpc()) < after * 1000)
        ;
    w2 = now_qpc();
    waveOutWrite(wo, &hdr[1], sizeof(hdr[1]));
    while ((!d1 || !d2) && micros(w, now_qpc()) < 5000000) {
        if (!d1 && (hdr[0].dwFlags & WHDR_DONE))
            d1 = now_qpc();
        if (!d2 && (hdr[1].dwFlags & WHDR_DONE))
            d2 = now_qpc();
    }
    put("%u bytes written %u ms after %u bytes: first done after %u us, second %u us after "
        "its write, %u us after the first\r\n",
        bytes, after, playing, d1 ? micros(w, d1) : 0, d2 ? micros(w2, d2) : 0,
        (d1 && d2) ? micros(d1, d2) : 0);
    for (i = 0; i < 2; i++)
        waveOutUnprepareHeader(wo, &hdr[i], sizeof(hdr[i]));
}

void start(void)
{
    WAVEFORMATEX f;
    WAVEOUTCAPSA caps;
    HWAVEOUT wo;
    MMRESULT r;
    UINT n;
    int i;
    CreateDirectoryA("C:\\WAVLAT", 0);
    log = CreateFileA("C:\\WAVLAT\\WAVLAT.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                      FILE_ATTRIBUTE_NORMAL, 0);
    QueryPerformanceFrequency(&freq);
    put("version %08X, performance counter %u Hz\r\n", GetVersion(), freq.LowPart);
    for (i = 0; i < sizeof(silence); i++)
        silence[i] = 0x80;
    n = waveOutGetNumDevs();
    put("devices %u\r\n", n);
    if (n && waveOutGetDevCapsA(0, &caps, sizeof(caps)) == 0)
        put("device 0: %s, formats %08X, channels %u, support %08X\r\n", caps.szPname,
            caps.dwFormats, caps.wChannels, caps.dwSupport);
    put("timeBeginPeriod(1) %u\r\n", timeBeginPeriod(1));
    /* Longbow Gold's format: PCM, mono, 22050 Hz, 8 bits. */
    f.wFormatTag = WAVE_FORMAT_PCM;
    f.nChannels = 1;
    f.nSamplesPerSec = 22050;
    f.nAvgBytesPerSec = 22050;
    f.nBlockAlign = 1;
    f.wBitsPerSample = 8;
    f.cbSize = 0;
    for (i = 0; i < 6; i++) {
        fresh_device(&f, i);
        Sleep(300);
    }
    r = waveOutOpen(&wo, WAVE_MAPPER, &f, (DWORD)on_wave, 0, CALLBACK_FUNCTION);
    put("waveOutOpen %u\r\n", r);
    if (r == 0) {
        for (i = 0; i < 6; i++) {
            idle_block(wo, 32, i);
            Sleep(300);
        }
        idle_block(wo, 441, 0);
        Sleep(300);
        idle_block(wo, 2205, 0);
        Sleep(300);
        idle_block(wo, 8820, 0);
        Sleep(600);
        stream(wo, 32);
        Sleep(300);
        stream(wo, 2205);
        Sleep(600);
        behind(wo, 8820, 32, 100);
        Sleep(600);
        behind(wo, 2205, 32, 50);
        Sleep(300);
        put("waveOutReset %u\r\n", waveOutReset(wo));
        put("waveOutClose %u\r\n", waveOutClose(wo));
    }
    timeEndPeriod(1);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
