/* WAITCOMM.EXE: what Windows 98 SE's WaitCommEvent does on a serial port
   (#3399: Need for Speed Underground 2 imports it). Writes
   C:\PRB\PRB.TXT, ending with a line "done". Section 4 needs a Hayes
   modem on COM1: it echoes what it gets, and AT&C0 and AT&C1 turn its
   carrier line on and off. Each wait runs in a thread of its own. Build
   with Open Watcom (build.cmd). */
#include <windows.h>
#include <stdarg.h>

static HANDLE logf;
static HANDLE port;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(line, fmt, ap);
    va_end(ap);
    lstrcatA(line, "\r\n");
    WriteFile(logf, line, lstrlenA(line), &n, NULL);
    FlushFileBuffers(logf);
}

/* A WaitCommEvent in a thread of its own. */
typedef struct {
    HANDLE h, thread;
    DWORD mask, error;
    OVERLAPPED *ov;
    int ret;
} WAIT;

static DWORD WINAPI waiter(void *p)
{
    WAIT *w = p;
    SetLastError(12345);
    w->ret = WaitCommEvent(w->h, &w->mask, w->ov);
    w->error = GetLastError();
    return 0;
}

static void start(WAIT *w, HANDLE h, OVERLAPPED *ov)
{
    DWORD id;
    w->h = h;
    w->ov = ov;
    w->mask = 0xABABABAB;
    w->ret = -1;
    w->thread = CreateThread(NULL, 0, waiter, w, 0, &id);
}

/* What the wait has given after at most `ms`. */
static int shown(const char *name, WAIT *w, DWORD ms)
{
    if (WaitForSingleObject(w->thread, ms) != WAIT_OBJECT_0) {
        put("%s: still waiting, mask %08lX", name, w->mask);
        return 0;
    }
    put("%s: ret %d error %lu mask %08lX", name, w->ret, w->error, w->mask);
    return 1;
}

/* Ends a wait that still goes on, with a new mask, and says what it gave. */
static void finish(const char *name, WAIT *w)
{
    char line[128];
    if (WaitForSingleObject(w->thread, 0) != WAIT_OBJECT_0) {
        int ok = SetCommMask(w->h, 0);
        wsprintfA(line, "%s, ended by SetCommMask 0 (%d)", name, ok);
        if (!shown(line, w, 1000)) TerminateThread(w->thread, 0);
    }
    CloseHandle(w->thread);
}

/* One wait, at most `ms`, then ended. */
static void one(const char *name, DWORD ms)
{
    WAIT w;
    start(&w, port, NULL);
    shown(name, &w, ms);
    finish(name, &w);
}

/* COM1 open and set to 9600,n,8,1 with DTR and RTS on. */
static int open_port(DWORD flags)
{
    COMMTIMEOUTS t;
    DCB d;
    port = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0, NULL,
                       OPEN_EXISTING, flags, NULL);
    if (port == INVALID_HANDLE_VALUE) {
        put("open failed %lu", GetLastError());
        return 0;
    }
    ZeroMemory(&t, sizeof t);
    t.ReadIntervalTimeout = MAXDWORD;
    t.WriteTotalTimeoutConstant = 2000;
    SetCommTimeouts(port, &t);
    ZeroMemory(&d, sizeof d);
    d.DCBlength = sizeof d;
    GetCommState(port, &d);
    d.BaudRate = 9600;
    d.ByteSize = 8;
    d.Parity = NOPARITY;
    d.StopBits = ONESTOPBIT;
    d.fBinary = 1;
    d.fParity = d.fOutxCtsFlow = d.fOutxDsrFlow = 0;
    d.fDsrSensitivity = d.fOutX = d.fInX = d.fNull = d.fErrorChar = 0;
    d.fDtrControl = DTR_CONTROL_ENABLE;
    d.fRtsControl = RTS_CONTROL_ENABLE;
    if (!SetCommState(port, &d)) put("SetCommState failed %lu", GetLastError());
    return 1;
}

static OVERLAPPED wov;
static void transmit(const char *s, int n, int overlapped)
{
    DWORD done = 0;
    int ok;
    SetLastError(12345);
    if (overlapped) {
        ZeroMemory(&wov, sizeof wov);
        wov.hEvent = CreateEventA(NULL, TRUE, FALSE, NULL);
        ok = WriteFile(port, s, n, &done, &wov);
        if (!ok && GetLastError() == ERROR_IO_PENDING)
            WaitForSingleObject(wov.hEvent, 2000);
        CloseHandle(wov.hEvent);
    } else {
        ok = WriteFile(port, s, n, &done, NULL);
        if (!ok || done != n)
            put("  write ret %d error %lu wrote %lu", ok, GetLastError(), done);
    }
}

static DWORD queued(void)
{
    COMSTAT st;
    DWORD e;
    ClearCommError(port, &e, &st);
    return st.cbInQue;
}

static void read_all(void)
{
    char b[256];
    DWORD n;
    ReadFile(port, b, sizeof b, &n, NULL);
}

/* ---- 1: handles ---- */
static void t1(void)
{
    WAIT w;
    HANDLE f = CreateFileA("C:\\PRB\\X.TMP", GENERIC_READ | GENERIC_WRITE, 0,
                           NULL, CREATE_ALWAYS, 0, NULL);
    HANDLE e = CreateEventA(NULL, TRUE, FALSE, NULL);
    start(&w, NULL, NULL); shown("1a handle 0", &w, 1000);
    start(&w, INVALID_HANDLE_VALUE, NULL); shown("1b handle -1", &w, 1000);
    start(&w, (HANDLE)0x1234, NULL); shown("1c handle 1234h", &w, 1000);
    start(&w, f, NULL); shown("1d a file", &w, 1000);
    start(&w, e, NULL); shown("1e an event", &w, 1000);
    CloseHandle(f);
    CloseHandle(e);
    DeleteFileA("C:\\PRB\\X.TMP");
    if (open_port(0)) {
        CloseHandle(port);
        start(&w, port, NULL); shown("1f a closed port", &w, 1000);
    }
}

/* ---- 2: the mask ---- */
static void t2(void)
{
    WAIT w, v;
    DWORD m = 0xABABABAB;
    int r;
    if (!open_port(0)) return;
    GetCommMask(port, &m);
    put("2a mask of a new port %08lX", m);
    one("2b mask 0", 700);
    for (r = 0; r < 2; r++) {
        DWORD bits = r ? 0xFFFFFFFF : 0x1FFF;
        int ok;
        SetLastError(12345);
        ok = SetCommMask(port, bits);
        put("2c SetCommMask %08lX ret %d error %lu", bits, ok, GetLastError());
        GetCommMask(port, &m);
        put("2c then GetCommMask %08lX", m);
    }
    SetCommMask(port, EV_RXCHAR);
    start(&w, port, NULL);
    shown("2d RXCHAR, nothing comes", &w, 700);
    SetCommMask(port, EV_RXCHAR);
    shown("2d after SetCommMask of the same mask", &w, 700);
    finish("2d", &w);
    SetCommMask(port, EV_RXCHAR);
    start(&w, port, NULL);
    shown("2e RXCHAR, nothing comes", &w, 300);
    start(&v, port, NULL);
    shown("2e a second wait beside it", &v, 700);
    shown("2e the first", &w, 0);
    SetCommMask(port, EV_TXEMPTY);
    shown("2e after SetCommMask TXEMPTY, the first", &w, 700);
    shown("2e after SetCommMask TXEMPTY, the second", &v, 700);
    finish("2e the first", &w);
    finish("2e the second", &v);
    SetCommMask(port, EV_RXCHAR);
    start(&w, port, NULL);
    shown("2f RXCHAR", &w, 300);
    r = PurgeComm(port, PURGE_TXABORT | PURGE_RXABORT | PURGE_TXCLEAR | PURGE_RXCLEAR);
    put("2f PurgeComm ret %d", r);
    shown("2f after PurgeComm", &w, 700);
    finish("2f", &w);
    SetCommMask(port, EV_RXCHAR);
    start(&w, port, NULL);
    shown("2g RXCHAR", &w, 300);
    r = CloseHandle(port);
    put("2g CloseHandle ret %d", r);
    if (!shown("2g after CloseHandle", &w, 1500)) TerminateThread(w.thread, 0);
}

/* ---- 3: TXEMPTY, no loopback ---- */
static void t3(void)
{
    WAIT w;
    if (!open_port(0)) return;
    SetCommMask(port, EV_TXEMPTY);
    one("3a TXEMPTY, nothing sent", 700);
    SetCommMask(port, EV_TXEMPTY);
    start(&w, port, NULL);
    shown("3b TXEMPTY, waiting", &w, 300);
    transmit("abcd", 4, 0);
    shown("3b after a write", &w, 1000);
    finish("3b", &w);
    {
        WAIT v;
        SetCommMask(port, EV_TXEMPTY);
        start(&w, port, NULL);
        Sleep(200);
        start(&v, port, NULL);
        Sleep(200);
        transmit("abcd", 4, 0);
        shown("3g two waits, then a write, the first", &w, 700);
        shown("3g the second", &v, 0);
        transmit("abcd", 4, 0);
        shown("3g after another write, the first", &w, 700);
        shown("3g after another write, the second", &v, 0);
        finish("3g the first", &w);
        finish("3g the second", &v);
    }
    SetCommMask(port, EV_TXEMPTY);
    transmit("abcd", 4, 0);
    Sleep(300);
    one("3c TXEMPTY, sent before the wait", 700);
    SetCommMask(port, EV_TXEMPTY);
    transmit("abcd", 4, 0);
    Sleep(300);
    start(&w, port, NULL);
    shown("3d the first wait after a write", &w, 700);
    finish("3d", &w);
    start(&w, port, NULL);
    shown("3d the second", &w, 700);
    finish("3d the second", &w);
    SetCommMask(port, 0);
    transmit("abcd", 4, 0);
    Sleep(300);
    SetCommMask(port, EV_TXEMPTY);
    one("3e sent with mask 0, then mask TXEMPTY", 700);
    SetCommMask(port, EV_TXEMPTY);
    transmit("abcd", 4, 0);
    Sleep(300);
    SetCommMask(port, EV_TXEMPTY | EV_RXCHAR);
    one("3f sent, then another mask with TXEMPTY", 700);
    {
        int ok;
        SetCommMask(port, EV_TXEMPTY);
        start(&w, port, NULL);
        shown("3h TXEMPTY, waiting", &w, 300);
        SetLastError(12345);
        ok = TransmitCommChar(port, 'x');
        put("3h TransmitCommChar ret %d error %lu", ok, GetLastError());
        shown("3h after it", &w, 1000);
        finish("3h", &w);
        SetCommMask(port, EV_TXEMPTY);
        ok = TransmitCommChar(port, 'x');
        Sleep(300);
        put("3i TransmitCommChar ret %d", ok);
        one("3i TXEMPTY, sent before the wait", 700);
    }
    CloseHandle(port);
}

/* ---- 4: with the modem ---- */
static void settle(void)
{
    Sleep(400);
    read_all();
}

static void carrier(int on)
{
    transmit(on ? "AT&C0\r" : "AT&C1\r", 6, 0);
}

static DWORD lines(void)
{
    DWORD s = 0xABABABAB;
    GetCommModemStatus(port, &s);
    return s;
}

static void t4(void)
{
    WAIT w;
    DCB dcb;
    char b[80];
    DWORD n;
    DWORD all = EV_RXCHAR | EV_RXFLAG | EV_TXEMPTY | EV_CTS | EV_DSR |
                EV_RLSD | EV_BREAK | EV_ERR | EV_RING;
    if (!open_port(0)) return;
    Sleep(500);
    transmit("ATE1\r", 5, 0);
    Sleep(1000);
    put("4a %lu in the queue after ATE1, modem status %08lX", queued(), lines());
    ReadFile(port, b, sizeof b, &n, NULL);
    settle();
    transmit("abc", 3, 0);
    Sleep(400);
    put("4a echoed: %lu in the queue", queued());
    if (!queued()) {
        CloseHandle(port);
        return;
    }
    read_all();

    SetCommMask(port, EV_RXCHAR);
    start(&w, port, NULL);
    shown("4b RXCHAR, waiting", &w, 300);
    transmit("a", 1, 0);
    shown("4b after a character", &w, 700);
    finish("4b", &w);
    one("4c its character unread, a second wait", 700);
    SetCommMask(port, EV_RXCHAR);
    one("4d the same after a new mask", 700);
    settle();

    SetCommMask(port, EV_RXCHAR);
    transmit("abc", 3, 0);
    Sleep(400);
    one("4e three characters before the wait", 700);
    one("4e a second wait", 700);
    settle();
    SetCommMask(port, EV_RXCHAR);
    transmit("abc", 3, 0);
    settle();
    one("4f three characters, read before the wait", 700);
    settle();

    GetCommState(port, &dcb);
    dcb.EvtChar = 't';
    SetCommState(port, &dcb);
    SetCommMask(port, EV_RXFLAG);
    start(&w, port, NULL);
    transmit("a", 1, 0);
    shown("4g RXFLAG, another character", &w, 500);
    transmit("t", 1, 0);
    shown("4g RXFLAG, EvtChar", &w, 700);
    n = 0;
    ZeroMemory(b, sizeof b);
    ReadFile(port, b, sizeof b - 1, &n, NULL);
    GetCommState(port, &dcb);
    put("4g read %lu: %02X %02X, EvtChar %02X", n, (BYTE)b[0], (BYTE)b[1],
        (BYTE)dcb.EvtChar);
    finish("4g", &w);
    settle();
    SetCommMask(port, EV_RXFLAG | EV_RXCHAR | EV_TXEMPTY);
    transmit("atb", 3, 0);
    Sleep(400);
    one("4h RXFLAG, RXCHAR and TXEMPTY together", 700);
    one("4h a second wait", 700);
    settle();
    SetCommMask(port, EV_RXCHAR);
    transmit("atb", 3, 0);
    Sleep(400);
    SetCommMask(port, EV_RXCHAR | EV_TXEMPTY | EV_RXFLAG);
    one("4i came under mask RXCHAR, then a wider one", 700);
    settle();
    SetCommMask(port, EV_RXCHAR | EV_TXEMPTY);
    transmit("atb", 3, 0);
    Sleep(400);
    SetCommMask(port, EV_TXEMPTY);
    one("4i came under RXCHAR and TXEMPTY, then mask TXEMPTY", 700);
    settle();
    SetCommMask(port, EV_RXCHAR);
    transmit("atb", 3, 0);
    Sleep(400);
    SetCommMask(port, EV_TXEMPTY);
    one("4i came under RXCHAR, then mask TXEMPTY", 700);
    SetCommMask(port, EV_RXCHAR);
    one("4i then mask RXCHAR", 700);
    settle();
    SetCommMask(port, EV_RXCHAR);
    transmit("atb", 3, 0);
    Sleep(400);
    SetCommMask(port, 0);
    SetCommMask(port, EV_RXCHAR);
    one("4i came under RXCHAR, then masks 0 and RXCHAR", 700);
    settle();
    transmit("\r", 1, 0);
    settle();

    carrier(0);
    settle();
    put("4j modem status with the carrier off %08lX", lines());
    SetCommMask(port, EV_RLSD);
    start(&w, port, NULL);
    carrier(1);
    shown("4j RLSD, the carrier on", &w, 1500);
    finish("4j", &w);
    put("4j modem status %08lX", lines());
    SetCommMask(port, EV_RLSD);
    start(&w, port, NULL);
    carrier(0);
    shown("4j RLSD, the carrier off", &w, 1500);
    finish("4j", &w);
    settle();
    SetCommMask(port, EV_RLSD);
    carrier(1);
    Sleep(600);
    carrier(0);
    Sleep(600);
    put("4k modem status %08lX", lines());
    one("4k the carrier on and off before the wait", 700);
    settle();
    SetCommMask(port, EV_CTS | EV_DSR | EV_RING);
    start(&w, port, NULL);
    carrier(1);
    shown("4k CTS, DSR and RING, when the carrier changes", &w, 1000);
    finish("4k", &w);
    settle();
    SetCommMask(port, 0);
    carrier(0);
    Sleep(600);
    SetCommMask(port, EV_RLSD);
    one("4k changed under mask 0", 700);
    settle();
    SetCommMask(port, all & ~EV_TXEMPTY);
    start(&w, port, NULL);
    transmit("at", 2, 0);
    shown("4l all but TXEMPTY, after EvtChar", &w, 700);
    finish("4l", &w);
    Sleep(200);
    settle();
    SetCommMask(port, EV_RXCHAR);
    transmit("a", 1, 0);
    Sleep(300);
    PurgeComm(port, PURGE_RXCLEAR);
    one("4m received, then PurgeComm", 700);
    CloseHandle(port);
}

/* ---- 5: overlapped ---- */
static void ov_state(const char *name, OVERLAPPED *o, DWORD mask)
{
    DWORD n = 0xABABABAB, e;
    int r;
    put("%s: mask %08lX Internal %08lX InternalHigh %08lX event %s", name, mask,
        o->Internal, o->InternalHigh,
        !o->hEvent ? "none"
        : WaitForSingleObject(o->hEvent, 0) == WAIT_OBJECT_0 ? "set" : "not set");
    SetLastError(12345);
    r = GetOverlappedResult(port, o, &n, FALSE);
    e = GetLastError();
    put("%s: GetOverlappedResult ret %d error %lu count %08lX", name, r, e, n);
}

static int ov_wait(const char *name, OVERLAPPED *o, DWORD *mask, int set)
{
    int r;
    DWORD e;
    o->Internal = 0xABABABAB;
    o->InternalHigh = 0xABABABAB;
    o->Offset = o->OffsetHigh = 0;
    *mask = 0xABABABAB;
    if (o->hEvent) {
        if (set) SetEvent(o->hEvent);
        else ResetEvent(o->hEvent);
    }
    SetLastError(12345);
    r = WaitCommEvent(port, mask, o);
    e = GetLastError();
    put("%s: ret %d error %lu", name, r, e);
    return r;
}

static void ov_io(const char *name, OVERLAPPED *o, int reading, DWORD size)
{
    static char b[16] = "abcdefgh";
    DWORD n = 0xABABABAB, e;
    int r;
    o->Internal = o->InternalHigh = 0xABABABAB;
    o->Offset = o->OffsetHigh = 0;
    ResetEvent(o->hEvent);
    SetLastError(12345);
    r = reading ? ReadFile(port, b, size, &n, o) : WriteFile(port, b, size, &n, o);
    e = GetLastError();
    put("%s: ret %d error %lu count %08lX", name, r, e, n);
    put("%s: Internal %08lX InternalHigh %08lX", name, o->Internal, o->InternalHigh);
}

static void t5(void)
{
    COMMTIMEOUTS t;
    OVERLAPPED o, q;
    DWORD m, k, n;
    int r;
    WAIT w;
    ZeroMemory(&o, sizeof o);
    ZeroMemory(&q, sizeof q);
    o.hEvent = CreateEventA(NULL, TRUE, FALSE, NULL);
    q.hEvent = CreateEventA(NULL, TRUE, FALSE, NULL);

    if (!open_port(0)) return;
    SetCommMask(port, EV_TXEMPTY);
    start(&w, port, &o);
    shown("5a an OVERLAPPED on a port opened without the flag", &w, 700);
    if (WaitForSingleObject(w.thread, 0) == WAIT_OBJECT_0)
        ov_state("5a", &o, w.mask);
    finish("5a", &w);
    CloseHandle(port);

    if (!open_port(FILE_FLAG_OVERLAPPED)) return;
    SetCommMask(port, EV_TXEMPTY);
    start(&w, port, NULL);
    shown("5b no OVERLAPPED on a port opened with the flag", &w, 700);
    finish("5b", &w);

    SetCommMask(port, 0);
    ov_wait("5c mask 0", &o, &m, 1);
    Sleep(200);
    ov_state("5c", &o, m);
    SetCommMask(port, EV_TXEMPTY);
    Sleep(200);
    ov_state("5c after SetCommMask TXEMPTY", &o, m);

    SetCommMask(port, EV_TXEMPTY);
    ov_wait("5d TXEMPTY, the event set before", &o, &m, 1);
    Sleep(200);
    ov_state("5d pending", &o, m);
    transmit("abcd", 4, 1);
    Sleep(300);
    ov_state("5d after a write", &o, m);

    SetCommMask(port, EV_TXEMPTY);
    transmit("abcd", 4, 1);
    Sleep(300);
    ov_wait("5e sent before the call", &o, &m, 0);
    Sleep(200);
    ov_state("5e", &o, m);

    SetCommMask(port, EV_TXEMPTY);
    ov_wait("5f TXEMPTY", &o, &m, 0);
    ov_wait("5f a second one beside it", &q, &k, 0);
    Sleep(200);
    ov_state("5f the first", &o, m);
    ov_state("5f the second", &q, k);
    transmit("abcd", 4, 1);
    Sleep(300);
    ov_state("5f after a write, the first", &o, m);
    ov_state("5f after a write, the second", &q, k);

    SetCommMask(port, EV_TXEMPTY);
    ov_wait("5g TXEMPTY", &o, &m, 0);
    SetCommMask(port, EV_TXEMPTY);
    Sleep(200);
    ov_state("5g after SetCommMask of the same mask", &o, m);

    /* WaitCommEvent of a second OVERLAPPED takes the first one's place. */
    SetCommMask(port, EV_TXEMPTY);
    ov_wait("5h TXEMPTY", &o, &m, 0);
    ov_wait("5h the same again", &q, &k, 0);
    SetCommMask(port, 0);
    Sleep(200);
    ov_state("5h after SetCommMask 0, the first", &o, m);
    ov_state("5h after SetCommMask 0, the second", &q, k);

    SetCommMask(port, EV_TXEMPTY);
    ov_wait("5i TXEMPTY", &o, &m, 0);
    r = PurgeComm(port, PURGE_TXABORT | PURGE_RXABORT | PURGE_TXCLEAR | PURGE_RXCLEAR);
    put("5i PurgeComm ret %d", r);
    Sleep(200);
    ov_state("5i after PurgeComm", &o, m);
    transmit("abcd", 4, 1);
    n = 0xABABABAB;
    SetLastError(12345);
    r = GetOverlappedResult(port, &o, &n, TRUE);
    k = GetLastError();
    put("5i GetOverlappedResult waiting: ret %d error %lu count %08lX mask %08lX",
        r, k, n, m);

    /* A write and reads on the same kind of handle. */
    SetCommMask(port, 0);
    ov_io("5k WriteFile of 4", &q, 0, 4);
    Sleep(300);
    ov_state("5k WriteFile of 4", &q, 0);
    SetEvent(q.hEvent);
    ov_state("5k the same with its event set", &q, 0);
    ResetEvent(q.hEvent);
    ov_state("5k the same with its event reset", &q, 0);
    Sleep(300);
    PurgeComm(port, PURGE_RXCLEAR);
    ov_io("5l ReadFile, nothing there, no timeout", &q, 1, 4);
    Sleep(200);
    ov_state("5l", &q, 0);

    transmit("at", 2, 1);
    Sleep(300);
    ov_io("5m ReadFile of 2, which are there", &q, 1, 2);
    ov_state("5m", &q, 0);
    ZeroMemory(&t, sizeof t);
    SetCommTimeouts(port, &t);
    ov_io("5n ReadFile of 2, nothing there, no end", &q, 1, 2);
    ov_state("5n", &q, 0);
    transmit("at", 2, 1);
    Sleep(300);
    ov_state("5n after two came", &q, 0);

    SetCommMask(port, EV_TXEMPTY);
    ov_wait("5j TXEMPTY", &o, &m, 0);
    CloseHandle(port);
    Sleep(300);
    put("5j after CloseHandle: mask %08lX Internal %08lX InternalHigh %08lX event %s",
        m, o.Internal, o.InternalHigh,
        WaitForSingleObject(o.hEvent, 0) == WAIT_OBJECT_0 ? "set" : "not set");
}

/* ---- 6: threads that end, and a port opened without the flag ---- */
static OVERLAPPED tov;
static DWORD tmask;

static DWORD WINAPI leaves(void *p)
{
    DWORD e;
    int r;
    tmask = 0xABABABAB;
    tov.Internal = tov.InternalHigh = 0xABABABAB;
    ResetEvent(tov.hEvent);
    SetLastError(12345);
    r = WaitCommEvent(port, &tmask, &tov);
    e = GetLastError();
    put("6 WaitCommEvent of a thread: ret %d error %lu", r, e);
    if (p) Sleep(INFINITE);
    return 0;
}

static DWORD WINAPI result_waits(void *p)
{
    DWORD n = 0xABABABAB, e;
    int r;
    SetLastError(12345);
    r = GetOverlappedResult(port, p, &n, TRUE);
    e = GetLastError();
    put("6 GetOverlappedResult waiting: ret %d error %lu count %08lX", r, e, n);
    return 0;
}

static void waiting_result(const char *name, OVERLAPPED *o)
{
    DWORD id;
    HANDLE t = CreateThread(NULL, 0, result_waits, o, 0, &id);
    if (WaitForSingleObject(t, 1000) != WAIT_OBJECT_0) {
        put("%s: GetOverlappedResult still waits", name);
        SetEvent(o->hEvent);
        WaitForSingleObject(t, 1000);
    }
    CloseHandle(t);
}

static void t6(void)
{
    static char many[200];
    COMMTIMEOUTS t;
    OVERLAPPED q;
    DCB d;
    DWORD id, n, e;
    HANDLE h;
    int i, r;
    ZeroMemory(&q, sizeof q);
    ZeroMemory(&tov, sizeof tov);
    q.hEvent = CreateEventA(NULL, TRUE, FALSE, NULL);
    tov.hEvent = CreateEventA(NULL, TRUE, FALSE, NULL);
    if (!open_port(FILE_FLAG_OVERLAPPED)) return;
    for (i = 0; i < 2; i++) {
        /* The event that the first one left is taken first. */
        SetCommMask(port, EV_TXEMPTY);
        if (i) ov_wait("6a before the second", &q, &n, 0);
        h = CreateThread(NULL, 0, leaves, (void *)i, 0, &id);
        Sleep(300);
        if (i) TerminateThread(h, 0);
        Sleep(300);
        ov_state(i ? "6a the thread terminated" : "6a the thread ended", &tov, tmask);
        transmit("abcd", 4, 1);
        Sleep(300);
        ov_state("6a after a write", &tov, tmask);
        CloseHandle(h);
    }
    SetCommMask(port, 0);
    PurgeComm(port, PURGE_RXCLEAR);

    /* Is a long write's event set at once, or when it has been sent? */
    GetCommState(port, &d);
    d.BaudRate = 300;
    SetCommState(port, &d);
    memset(many, ' ', sizeof many);
    q.Internal = q.InternalHigh = 0xABABABAB;
    ResetEvent(q.hEvent);
    SetLastError(12345);
    n = 0xABABABAB;
    r = WriteFile(port, many, sizeof many, &n, &q);
    e = GetLastError();
    put("6b WriteFile of 200 at 300 bauds: ret %d error %lu count %08lX", r, e, n);
    ov_state("6b right after", &q, 0);
    Sleep(1000);
    ov_state("6b a second later", &q, 0);
    Sleep(9000);
    ov_state("6b ten seconds later", &q, 0);
    d.BaudRate = 9600;
    SetCommState(port, &d);
    ov_io("6c WriteFile of 0", &q, 0, 0);
    ov_state("6c", &q, 0);
    Sleep(200);
    ov_state("6c later", &q, 0);
    PurgeComm(port, PURGE_RXCLEAR);
    ov_io("6i ReadFile of 0", &q, 1, 0);
    ov_state("6i", &q, 0);
    SetLastError(12345);
    n = 0xABABABAB;
    r = WriteFile(port, many, 2, &n, NULL);
    e = GetLastError();
    put("6d WriteFile without an OVERLAPPED: ret %d error %lu count %08lX", r, e, n);
    Sleep(300);
    PurgeComm(port, PURGE_RXCLEAR);
    n = 0xABABABAB;
    SetLastError(12345);
    r = ReadFile(port, many, 2, &n, NULL);
    e = GetLastError();
    put("6d ReadFile without an OVERLAPPED: ret %d error %lu count %08lX", r, e, n);
    CloseHandle(port);

    if (!open_port(0)) return;
    ov_io("6e a port without the flag, WriteFile of 4", &q, 0, 4);
    ov_state("6e", &q, 0);
    waiting_result("6e", &q);
    Sleep(300);
    PurgeComm(port, PURGE_RXCLEAR);
    ov_io("6f ReadFile of 4, nothing there", &q, 1, 4);
    ov_state("6f", &q, 0);
    waiting_result("6f", &q);
    transmit("at", 2, 0);
    Sleep(300);
    ov_io("6g ReadFile of 2, which are there", &q, 1, 2);
    ov_state("6g", &q, 0);
    waiting_result("6g", &q);
    ZeroMemory(&t, sizeof t);
    t.ReadTotalTimeoutConstant = 500;
    SetCommTimeouts(port, &t);
    PurgeComm(port, PURGE_RXCLEAR);
    ov_io("6h ReadFile of 2 with a timeout, nothing there", &q, 1, 2);
    ov_state("6h", &q, 0);
    CloseHandle(port);
}

/* ---- 8: GetCommConfig and SetCommConfig ---- */
static union { DWORD d[32]; BYTE b[128]; COMMCONFIG c; } cc;

static void get_config(const char *name, HANDLE h, void *at, DWORD *size)
{
    char line[400];
    DWORD e;
    int r, i, last = -1;
    SetLastError(12345);
    r = GetCommConfig(h, at, size);
    e = GetLastError();
    for (i = 0; i < 128; i++)
        if (cc.b[i] != 0xAB) last = i;
    wsprintfA(line, "%s: ret %d error %lu size %lu, bytes", name, r, e,
              size ? *size : 0);
    for (i = 0; i <= last; i++) {
        if (i % 4 == 0) lstrcatA(line, " ");
        wsprintfA(line + lstrlenA(line), "%02X", cc.b[i]);
    }
    put("%s", line);
}

static void set_config(const char *name, HANDLE h, DWORD size)
{
    DCB d;
    DWORD e;
    int r;
    SetLastError(12345);
    r = SetCommConfig(h, &cc.c, size);
    e = GetLastError();
    put("%s: ret %d error %lu", name, r, e);
    ZeroMemory(&d, sizeof d);
    if (h == port && GetCommState(port, &d))
        put("%s: then rate %lu size %d parity %d stop %d EvtChar %02X", name,
            d.BaudRate, d.ByteSize, d.Parity, d.StopBits, (BYTE)d.EvtChar);
}

#define FILL() memset(&cc, 0xAB, sizeof cc)

/* SetCommState and SetCommConfig with the same DCB. */
static void bad(const char *what, DCB *x)
{
    DWORD e;
    int r;
    SetLastError(12345);
    r = SetCommState(port, x);
    e = GetLastError();
    put("8i SetCommState, %s: ret %d error %lu", what, r, e);
    memset(&cc, 0, sizeof cc);
    cc.c.dwSize = sizeof(COMMCONFIG);
    cc.c.wVersion = 0x100;
    cc.c.dcb = *x;
    SetLastError(12345);
    r = SetCommConfig(port, &cc.c, sizeof(COMMCONFIG));
    e = GetLastError();
    put("8i SetCommConfig, %s: ret %d error %lu", what, r, e);
}

static void t8(void)
{
    static const DWORD sizes[] = {0, 1, 8, 36, 48, 51, 52, 56, 128};
    char name[64];
    DWORD n;
    DCB d;
    int i;
    put("8a sizeof COMMCONFIG %d, DCB at %d", sizeof(COMMCONFIG),
        (int)&((COMMCONFIG *)0)->dcb);
    FILL(); n = sizeof cc;
    get_config("8b handle 1234h", (HANDLE)0x1234, &cc, &n);
    FILL();
    set_config("8b handle 1234h, set", (HANDLE)0x1234, 52);
    if (!open_port(0)) return;
    GetCommState(port, &d);
    d.EvtChar = 'x';
    SetCommState(port, &d);
    for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        FILL(); n = sizes[i];
        wsprintfA(name, "8c size %lu", n);
        get_config(name, port, &cc, &n);
    }
    FILL(); n = sizeof cc;
    cc.c.dwSize = 52;
    cc.c.wVersion = 1;
    get_config("8d dwSize 52, version 1 before", port, &cc, &n);
    cc.c.dcb.BaudRate = 2400;
    cc.c.dcb.ByteSize = 7;
    cc.c.dcb.Parity = EVENPARITY;
    cc.c.dcb.EvtChar = 'y';
    set_config("8e 2400,e,7,1, as GetCommConfig gave it", port, 52);
    cc.c.dcb.BaudRate = 1200;
    set_config("8f 1200, size 0", port, 0);
    cc.c.dcb.BaudRate = 2400;
    set_config("8f 2400, size 48", port, 48);
    cc.c.dcb.BaudRate = 4800;
    set_config("8f 4800, size 128", port, 128);
    cc.c.dcb.BaudRate = 9600;
    cc.c.dwSize = 0;
    set_config("8g 9600, dwSize 0", port, 52);
    cc.c.dwSize = 52;
    cc.c.dcb.BaudRate = 1200;
    cc.c.wVersion = 0x7777;
    set_config("8g 1200, version 7777h", port, 52);
    cc.c.wVersion = 1;
    cc.c.dcb.BaudRate = 2400;
    cc.c.dwProviderSubType = 0x7777;
    set_config("8g 2400, subtype 7777h", port, 52);
    cc.c.dwProviderSubType = 1;
    cc.c.dcb.BaudRate = 4800;
    cc.c.dcb.DCBlength = 0;
    set_config("8g 4800, DCBlength 0", port, 52);
    cc.c.dcb.DCBlength = sizeof(DCB);
    cc.c.dcb.ByteSize = 3;
    set_config("8h 3 data bits", port, 52);
    d.EvtChar = 0;
    d.ByteSize = 8;
    d.Parity = NOPARITY;
    SetCommState(port, &d);
    GetCommState(port, &d);
#define BAD(what, field, value) { DCB x = d; x.field = value; bad(what, &x); }
    BAD("as it is", ByteSize, 8);
    BAD("3 data bits", ByteSize, 3);
    BAD("9 data bits", ByteSize, 9);
    BAD("parity 5", Parity, 5);
    BAD("stop bits 3", StopBits, 3);
    BAD("rate 0", BaudRate, 0);
    BAD("rate 1", BaudRate, 1);
    BAD("rate 230400", BaudRate, 230400);
    BAD("XonChar as XoffChar", XonChar, x.XoffChar);
    BAD("8 data bits with 1.5 stop bits", StopBits, ONE5STOPBITS);
    d.ByteSize = 5;
    BAD("5 data bits with 2 stop bits", StopBits, TWOSTOPBITS);
    d.ByteSize = 8;
    d.EvtChar = 0;
    SetCommState(port, &d);
    CloseHandle(port);
}

typedef void (*SECTION)(void);
static SECTION sections[] = {t1, t2, t3, t4, t5, t6, t8};

static DWORD WINAPI run(void *p)
{
    ((SECTION)p)();
    return 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    DWORD id;
    HANDLE t;
    logf = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    put("version %08lX", GetVersion());
    for (i = 0; i < sizeof sections / sizeof *sections; i++) {
        t = CreateThread(NULL, 0, run, sections[i], 0, &id);
        if (WaitForSingleObject(t, 90000) != WAIT_OBJECT_0) {
            put("section %d given up", i + 1);
            TerminateThread(t, 0);
            CloseHandle(port);
        }
    }
    put("done");
    CloseHandle(logf);
    return 0;
}
