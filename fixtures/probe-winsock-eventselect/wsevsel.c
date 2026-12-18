/* WSEVSEL.EXE: what Windows 98 SE's WS2_32 does for WSAEventSelect and
   WSAEnumNetworkEvents on UDP sockets, for #4584 (Black & White's
   multiplayer library calls WSAEventSelect at startup). Writes
   C:\PRB\PRB.TXT, ending with a line "done". Needs no peer: it sends
   over loopback. Each section runs in a thread of its own, which the
   main thread gives up on after a time limit. Built without the C
   runtime (build.cmd). */
#include <winsock2.h>
#include <windows.h>

#pragma function(memset)
void *memset(void *d, int c, size_t n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

static HANDLE logf;
static CRITICAL_SECTION logcs;

static void P(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    EnterCriticalSection(&logcs);
    SetFilePointer(logf, 0, 0, FILE_END);
    WriteFile(logf, line, n, &w, 0);
    WriteFile(logf, "\r\n", 2, &w, 0);
    FlushFileBuffers(logf);
    LeaveCriticalSection(&logcs);
}

static int rv, ev;
#define T(expr) (WSASetLastError(0), rv = (int)(expr), ev = WSAGetLastError(), rv)
#define R(label) P("%s: ret %d err %d", label, rv, ev)

static struct sockaddr_in sa(u_long addr, u_short port)
{
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = addr;
    a.sin_port = htons(port);
    return a;
}

static SOCKET udp(void) { return socket(AF_INET, SOCK_DGRAM, 0); }

static u_long LOOP;

/* A socket bound to 127.0.0.1 on a port of its own; its port in *port. */
static SOCKET bound(u_short *port)
{
    struct sockaddr_in a = sa(LOOP, 0);
    int n = sizeof a;
    SOCKET s = udp();
    bind(s, (struct sockaddr *)&a, sizeof a);
    getsockname(s, (struct sockaddr *)&a, &n);
    *port = ntohs(a.sin_port);
    return s;
}

static void send_to(SOCKET from, u_short port, int len)
{
    char b[64];
    struct sockaddr_in a = sa(LOOP, port);
    memset(b, 'x', sizeof b);
    T(sendto(from, b, len, 0, (struct sockaddr *)&a, sizeof a));
    if (rv != len)
        P("  sendto ret %d err %d", rv, ev);
}

/* The event's state: set or not, by a wait of 0 ms (which resets an
   auto-reset event that is set). */
static const char *state(HANDLE e, DWORD ms)
{
    DWORD r = WaitForSingleObject(e, ms);
    return r == WAIT_OBJECT_0 ? "set" : r == WAIT_TIMEOUT ? "not set" : "wait failed";
}

static void show_enum(const char *label, SOCKET s, HANDLE e)
{
    WSANETWORKEVENTS n;
    int i;
    memset(&n, 0xCC, sizeof n);
    T(WSAEnumNetworkEvents(s, e, &n));
    if (rv) {
        R(label);
        return;
    }
    P("%s: ret 0 events %08X", label, n.lNetworkEvents);
    /* The probe fills the structure with CCh first: an entry still
       CCCCCCCCh wasn't written. */
    for (i = 0; i < FD_MAX_EVENTS; i++)
        if (n.iErrorCode[i] != (int)0xCCCCCCCC)
            P("%s: iErrorCode[%d] %d", label, i, n.iErrorCode[i]);
}

static int recv1(SOCKET s)
{
    char b[64];
    return T(recv(s, b, sizeof b, 0));
}

/* ---- 1: argument checks ---- */

static void t1(void)
{
    SOCKET s = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE m = CreateMutexA(0, FALSE, 0);
    u_long nb = 0;
    WSANETWORKEVENTS n;
    T(WSAEventSelect(0x1234, e, FD_READ));
    R("1a bad socket");
    T(WSAEventSelect(s, 0, FD_READ));
    R("1b event 0, FD_READ");
    T(WSAEventSelect(s, (HANDLE)0x1234, FD_READ));
    R("1c event 0x1234, FD_READ");
    T(WSAEventSelect(s, m, FD_READ));
    R("1d a mutex, FD_READ");
    T(WSAEventSelect(s, e, 0x400));
    R("1e mask 400h");
    T(WSAEventSelect(s, e, 0x80000000));
    R("1f mask 80000000h");
    T(WSAEventSelect(s, e, FD_ACCEPT | FD_CONNECT | FD_CLOSE | FD_OOB));
    R("1g accept, connect, close and oob");
    T(WSAEventSelect(s, 0, 0));
    R("1h event 0, mask 0");
    T(WSAEventSelect(s, e, FD_READ | FD_WRITE));
    R("1i read and write");
    T(ioctlsocket(s, FIONBIO, &nb));
    R("1i then FIONBIO 0");
    T(recv1(s));
    R("1i then recv on the unbound socket");
    T(WSAEnumNetworkEvents(0x1234, e, &n));
    R("1j enum, bad socket");
    T(WSAEnumNetworkEvents(s, e, 0));
    R("1k enum, NULL events");
    T(WSAEnumNetworkEvents(s, (HANDLE)0x1234, &n));
    R("1l enum, event 0x1234");
    T(WSAEnumNetworkEvents(s, m, &n));
    R("1m enum, a mutex");
    T(WSAEventSelect(s, e, 0));
    R("1n mask 0");
    T(ioctlsocket(s, FIONBIO, &nb));
    R("1n then FIONBIO 0");
    closesocket(s);
    CloseHandle(e);
    CloseHandle(m);
}

/* ---- 2: FD_WRITE ---- */

static void t2(void)
{
    SOCKET s = udp(), b;
    u_short port;
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    T(WSAEventSelect(s, e, FD_READ | FD_WRITE));
    R("2a unbound, read and write");
    P("2a event at once: %s", state(e, 0));
    show_enum("2a enum", s, e);
    P("2a event after the enum: %s", state(e, 0));
    show_enum("2a enum again", s, e);
    T(WSAEventSelect(s, e, FD_WRITE));
    R("2b select write again");
    P("2b event: %s", state(e, 0));
    show_enum("2b enum with event 0", s, 0);
    P("2b event after an enum with event 0: %s", state(e, 0));
    ResetEvent(e);
    b = bound(&port);
    send_to(s, port, 4);
    P("2c after a sendto: event %s", state(e, 0));
    show_enum("2c enum", s, e);
    T(WSAEventSelect(s, e, FD_READ));
    R("2d select read only");
    P("2d event: %s", state(e, 0));
    show_enum("2d enum", s, e);
    T(WSAEventSelect(b, e, FD_WRITE));
    R("2e a bound socket, write");
    P("2e event: %s", state(e, 0));
    show_enum("2e enum", b, e);
    closesocket(s);
    closesocket(b);
    CloseHandle(e);
}

/* ---- 3: FD_READ with an auto-reset event and no enum, as Black &
   White does ---- */

static void t3(void)
{
    u_short port;
    SOCKET r = bound(&port), s = udp();
    HANDLE e = CreateEventA(0, FALSE, FALSE, 0);
    T(WSAEventSelect(r, e, FD_READ));
    R("3a select read");
    P("3a event: %s", state(e, 0));
    send_to(s, port, 4);
    P("3b after one datagram: %s", state(e, 1000));
    send_to(s, port, 5);
    P("3c after a second, no recv: %s", state(e, 300));
    recv1(r);
    R("3d recv");
    P("3d after the recv, one left: %s", state(e, 300));
    recv1(r);
    R("3e recv");
    P("3e after the second recv, none left: %s", state(e, 300));
    recv1(r);
    R("3f recv, nothing there");
    P("3f event: %s", state(e, 300));
    send_to(s, port, 6);
    P("3g after a third datagram: %s", state(e, 1000));
    send_to(s, port, 7);
    Sleep(200);
    P("3h after a fourth: %s", state(e, 0));
    show_enum("3h enum", r, 0);
    send_to(s, port, 8);
    Sleep(200);
    P("3i after a fifth, enum but no recv: %s", state(e, 0));
    recv1(r);
    R("3j recv");
    P("3j after the recv, two left: %s", state(e, 300));
    show_enum("3j enum", r, 0);
    closesocket(r);
    closesocket(s);
    CloseHandle(e);
}

/* ---- 4: the record, with a manual-reset event and the enum ---- */

static void t4(void)
{
    u_short port;
    SOCKET r = bound(&port), s = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    send_to(s, port, 4);
    Sleep(200);
    T(WSAEventSelect(r, e, FD_READ));
    R("4a select read with a datagram queued");
    P("4a event: %s", state(e, 0));
    show_enum("4a enum", r, e);
    P("4a event after the enum: %s", state(e, 0));
    recv1(r);
    R("4b recv");
    P("4b event: %s", state(e, 300));
    show_enum("4b enum", r, e);
    send_to(s, port, 5);
    Sleep(200);
    P("4c after a datagram: %s", state(e, 0));
    T(WSAEventSelect(r, e, FD_READ));
    R("4d select read again, before an enum");
    P("4d event: %s", state(e, 0));
    show_enum("4d enum", r, e);
    T(WSAEventSelect(r, e, FD_READ | FD_WRITE));
    R("4e select read and write, datagram still there");
    P("4e event: %s", state(e, 0));
    show_enum("4e enum", r, e);
    recv1(r);
    R("4f recv");
    show_enum("4f enum", r, e);
    closesocket(r);
    closesocket(s);
    CloseHandle(e);
}

/* ---- 5: cancelling, another event, closesocket ---- */

static void t5(void)
{
    u_short port;
    SOCKET r = bound(&port), s = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE f = CreateEventA(0, TRUE, FALSE, 0);
    T(WSAEventSelect(r, e, FD_READ));
    R("5a select read");
    T(WSAEventSelect(r, e, 0));
    R("5b mask 0");
    send_to(s, port, 4);
    Sleep(200);
    P("5b after a datagram: %s", state(e, 0));
    show_enum("5b enum", r, e);
    recv1(r);
    R("5b recv");
    T(WSAEventSelect(r, e, FD_READ));
    R("5c select read on e");
    T(WSAEventSelect(r, f, FD_READ));
    R("5c select read on f");
    send_to(s, port, 4);
    Sleep(200);
    P("5c after a datagram: e %s, f %s", state(e, 0), state(f, 0));
    ResetEvent(e);
    ResetEvent(f);
    send_to(s, port, 4);
    Sleep(200);
    closesocket(r);
    P("5d after closesocket with a datagram queued: f %s", state(f, 0));
    closesocket(s);
    CloseHandle(e);
    CloseHandle(f);
}

/* ---- 6: WSAAsyncSelect and WSAEventSelect replace each other ---- */

static int pumped(HWND w, UINT msg)
{
    MSG m;
    int k = 0;
    while (PeekMessageA(&m, w, msg, msg, PM_REMOVE))
        k++;
    return k;
}

static void t6(void)
{
    u_short port;
    SOCKET r = bound(&port), s = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HWND w = CreateWindowExA(0, "STATIC", "wsevsel", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    T(WSAAsyncSelect(r, w, WM_USER + 1, FD_READ));
    R("6a async select read");
    T(WSAEventSelect(r, e, FD_READ));
    R("6a then event select read");
    send_to(s, port, 4);
    Sleep(200);
    P("6a after a datagram: event %s, %d messages", state(e, 0), pumped(w, WM_USER + 1));
    recv1(r);
    ResetEvent(e);
    T(WSAAsyncSelect(r, w, WM_USER + 1, FD_READ));
    R("6b async select read again");
    send_to(s, port, 4);
    Sleep(200);
    P("6b after a datagram: event %s, %d messages", state(e, 0), pumped(w, WM_USER + 1));
    show_enum("6b enum", r, e);
    closesocket(r);
    closesocket(s);
    DestroyWindow(w);
    CloseHandle(e);
}

/* ---- 7: what a select does to the event, and when it looks at the
   datagrams already queued ---- */

static void t7(void)
{
    u_short p1, p2, p3;
    SOCKET r1 = bound(&p1), r2 = bound(&p2), r3 = bound(&p3), s = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    SetEvent(e);
    T(WSAEventSelect(r1, e, FD_READ));
    R("7a select read, event set before, nothing queued");
    P("7a event: %s", state(e, 0));
    SetEvent(e);
    T(WSAEventSelect(r1, e, 0));
    R("7b mask 0, event set before");
    P("7b event: %s", state(e, 0));
    ResetEvent(e);
    T(WSAEventSelect(r2, e, FD_WRITE));
    R("7c select write only");
    show_enum("7c enum", r2, e);
    send_to(s, p2, 4);
    Sleep(200);
    P("7c after a datagram: %s", state(e, 0));
    T(WSAEventSelect(r2, e, FD_READ));
    R("7c then select read, a datagram queued");
    P("7c event: %s", state(e, 0));
    show_enum("7c enum", r2, e);
    T(WSAEventSelect(r3, e, FD_READ));
    R("7d select read, nothing queued");
    P("7d event: %s", state(e, 0));
    T(WSAEventSelect(r3, e, 0));
    R("7d mask 0");
    send_to(s, p3, 4);
    Sleep(200);
    T(WSAEventSelect(r3, e, FD_READ));
    R("7d select read again, a datagram queued");
    P("7d event: %s", state(e, 0));
    show_enum("7d enum", r3, e);
    send_to(s, p3, 5);
    Sleep(200);
    P("7e after another datagram: %s", state(e, 0));
    show_enum("7e enum", r3, e);
    closesocket(r1);
    closesocket(r2);
    closesocket(r3);
    closesocket(s);
    CloseHandle(e);
}

/* ---- 8: switching between WSAAsyncSelect and WSAEventSelect, and
   events 0 ---- */

static void t8(void)
{
    u_short p1, p2, p3, p4;
    SOCKET a = bound(&p1), b = bound(&p2), c = bound(&p3), d = bound(&p4), s = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE m = CreateMutexA(0, FALSE, 0);
    HWND w = CreateWindowExA(0, "STATIC", "wsevsel8", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    /* a: a cancelled async select first, a datagram queued. */
    T(WSAAsyncSelect(a, w, WM_USER + 2, 0));
    R("8a async select 0");
    send_to(s, p1, 4);
    Sleep(200);
    T(WSAEventSelect(a, e, FD_READ | FD_WRITE));
    R("8a event select read and write");
    P("8a event: %s, %d messages", state(e, 0), pumped(w, WM_USER + 2));
    show_enum("8a enum", a, e);
    /* b: FD_WRITE given by an event select, then an async select. */
    T(WSAEventSelect(b, e, FD_WRITE));
    R("8b event select write");
    show_enum("8b enum", b, e);
    T(WSAAsyncSelect(b, w, WM_USER + 3, FD_WRITE));
    R("8b async select write");
    Sleep(200);
    P("8b %d messages", pumped(w, WM_USER + 3));
    T(WSAEventSelect(b, e, FD_WRITE));
    R("8b event select write again");
    P("8b event: %s", state(e, 0));
    show_enum("8b enum", b, e);
    /* c: FD_WRITE after events 0. */
    T(WSAEventSelect(c, e, FD_WRITE));
    show_enum("8c enum", c, e);
    T(WSAEventSelect(c, e, 0));
    T(WSAEventSelect(c, e, FD_WRITE));
    R("8c write after events 0");
    P("8c event: %s", state(e, 0));
    show_enum("8c enum", c, e);
    /* d: the record through an async select, with no datagram after. */
    T(WSAEventSelect(d, e, FD_READ));
    send_to(s, p4, 4);
    Sleep(200);
    T(WSAAsyncSelect(d, w, WM_USER + 4, 0));
    R("8d async select 0 with FD_READ recorded");
    show_enum("8d enum", d, e);
    /* f: WSAAsyncSelect twice, with FD_WRITE given and a datagram that
       had its FD_READ. */
    {
        u_short p6;
        SOCKET f = bound(&p6);
        T(WSAAsyncSelect(f, w, WM_USER + 5, FD_READ | FD_WRITE));
        R("8f async select read and write");
        send_to(s, p6, 4);
        Sleep(200);
        P("8f %d messages", pumped(w, WM_USER + 5));
        T(WSAAsyncSelect(f, w, WM_USER + 5, FD_READ | FD_WRITE));
        R("8f async select again");
        Sleep(200);
        P("8f %d messages", pumped(w, WM_USER + 5));
        T(WSAEventSelect(f, e, FD_READ));
        R("8f event select read");
        P("8f event: %s", state(e, 0));
        show_enum("8f enum after the event select", f, 0);
        send_to(s, p6, 5);
        Sleep(200);
        T(WSAAsyncSelect(f, w, WM_USER + 5, FD_READ));
        R("8f async select read, after a datagram recorded FD_READ");
        show_enum("8f enum", f, e);
        closesocket(f);
    }
    /* events 0 with a mutex, and with a closed handle value. */
    T(WSAEventSelect(d, m, 0));
    R("8e events 0, a mutex");
    T(WSAEventSelect(d, (HANDLE)0x1234, 0));
    R("8e events 0, handle 0x1234");
    closesocket(a);
    closesocket(b);
    closesocket(c);
    closesocket(d);
    closesocket(s);
    DestroyWindow(w);
    CloseHandle(e);
    CloseHandle(m);
}

/* ---- 9: follow-ups of the evidence pass ---- */

static void t9(void)
{
    u_short pa, pb, pc, pd, pe, pf, pg, ph;
    SOCKET a = bound(&pa), b = bound(&pb), c = bound(&pc), d = bound(&pd);
    SOCKET f = bound(&pf), g = bound(&pg), h = bound(&ph), s = udp(), k;
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HWND w = CreateWindowExA(0, "STATIC", "wsevsel9", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    static const long bits[] = {0x40, 0x80, 0x100, 0x200};
    u_long nb = 0;
    int i;
    char label[64];
    struct sockaddr_in to;
    WSANETWORKEVENTS n;

    /* a: FD_READ again after events 0, for a datagram that came after
       one that had its FD_READ. */
    T(WSAEventSelect(a, e, FD_READ));
    send_to(s, pa, 4);
    Sleep(200);
    show_enum("9a enum after the first datagram", a, e);
    T(WSAEventSelect(a, e, 0));
    send_to(s, pa, 5);
    Sleep(200);
    T(WSAEventSelect(a, e, FD_READ));
    R("9a select read again");
    P("9a event: %s", state(e, 0));
    show_enum("9a enum", a, e);

    /* b: what an async select after an event select posts, counted. */
    T(WSAEventSelect(b, e, FD_READ));
    send_to(s, pb, 4);
    Sleep(200);
    show_enum("9b enum", b, e);
    T(WSAAsyncSelect(b, w, WM_USER + 6, FD_READ));
    R("9b async select read, a datagram queued that had its FD_READ");
    Sleep(200);
    P("9b %d messages", pumped(w, WM_USER + 6));
    show_enum("9b enum after the async select", b, e);

    /* c: an event select for FD_WRITE after an async select posted it. */
    T(WSAAsyncSelect(c, w, WM_USER + 7, FD_READ | FD_WRITE));
    Sleep(200);
    P("9c %d messages", pumped(w, WM_USER + 7));
    T(WSAEventSelect(c, e, FD_WRITE));
    R("9c event select write");
    P("9c event: %s", state(e, 0));
    show_enum("9c enum", c, e);

    /* d: an async select's own notifications and the record; then an
       async select with events after the record was emptied by recv. */
    T(WSAAsyncSelect(d, w, WM_USER + 8, FD_READ));
    send_to(s, pd, 4);
    Sleep(200);
    P("9d %d messages", pumped(w, WM_USER + 8));
    show_enum("9d enum of an async-only socket", d, e);
    recv1(d);
    T(WSAEventSelect(d, e, FD_READ));
    send_to(s, pd, 4);
    Sleep(200);
    recv1(d);
    R("9d recv, the queue empty, FD_READ recorded");
    T(WSAAsyncSelect(d, w, WM_USER + 8, FD_READ));
    show_enum("9d enum after an async select with events", d, e);

    /* f: FD_WRITE, events 0, then an async select of FD_WRITE. */
    T(WSAEventSelect(f, e, FD_WRITE));
    show_enum("9f enum", f, e);
    T(WSAEventSelect(f, e, 0));
    T(WSAAsyncSelect(f, w, WM_USER + 9, FD_WRITE));
    Sleep(200);
    P("9f async select write after events 0: %d messages", pumped(w, WM_USER + 9));

    /* g: the cancel with handle 0, and events 0 and blocking. */
    T(WSAEventSelect(g, e, FD_READ));
    T(WSAEventSelect(g, 0, 0));
    R("9g events 0, handle 0");
    send_to(s, pg, 4);
    Sleep(200);
    P("9g after a datagram: %s", state(e, 0));
    show_enum("9g enum", g, e);
    T(ioctlsocket(g, FIONBIO, &nb));
    R("9g FIONBIO 0");
    recv1(g);
    T(WSAEventSelect(g, e, FD_READ));
    send_to(s, pg, 4);
    Sleep(200);
    T(WSAEventSelect(g, e, 0));
    R("9g events 0 with FD_READ recorded");
    show_enum("9g enum after events 0", g, e);
    recv1(g);

    /* h: an async-selected socket after the enum cleared its record. */
    T(WSAAsyncSelect(h, w, WM_USER + 10, FD_READ));
    send_to(s, ph, 4);
    Sleep(200);
    P("9h %d messages", pumped(w, WM_USER + 10));
    show_enum("9h enum", h, e);
    send_to(s, ph, 5);
    Sleep(200);
    P("9h after a second datagram: %d messages", pumped(w, WM_USER + 10));

    /* i: the cancel of an async select with window 0, then an event
       select of FD_READ for a datagram whose message was posted. */
    k = bound(&pe);
    T(WSAAsyncSelect(k, w, WM_USER + 11, FD_READ));
    send_to(s, pe, 4);
    Sleep(200);
    P("9i %d messages", pumped(w, WM_USER + 11));
    T(WSAAsyncSelect(k, 0, 0, 0));
    R("9i async select, window 0, no events");
    T(WSAEventSelect(k, e, FD_READ));
    P("9i event select read: %s", state(e, 0));
    show_enum("9i enum", k, e);
    closesocket(k);

    /* j: the bits 40h to 200h one at a time. */
    k = udp();
    for (i = 0; i < 4; i++) {
        wsprintfA(label, "9j mask %lXh", bits[i]);
        T(WSAEventSelect(k, e, bits[i]));
        R(label);
    }

    /* k: FD_CONNECT and connect on a UDP socket. */
    T(WSAEventSelect(k, e, FD_READ | FD_CONNECT));
    ResetEvent(e);
    to = sa(LOOP, pa);
    T(connect(k, (struct sockaddr *)&to, sizeof to));
    R("9k connect");
    Sleep(200);
    P("9k event: %s", state(e, 0));
    show_enum("9k enum", k, e);
    closesocket(k);

    /* l: the enum's error paths and the record. */
    k = bound(&pe);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, pe, 4);
    Sleep(200);
    T(WSAEnumNetworkEvents(k, e, 0));
    R("9l enum, NULL structure, FD_READ recorded");
    P("9l event: %s", state(e, 0));
    memset(&n, 0xCC, sizeof n);
    T(WSAEnumNetworkEvents(k, (HANDLE)0x1234, &n));
    R("9l enum, handle 0x1234");
    P("9l events %08X, event: %s", n.lNetworkEvents, state(e, 0));
    show_enum("9l enum again", k, e);
    closesocket(k);

    /* m, last, as it may block: recv on an empty queue after events
       0, on a socket only WSAEventSelect made nonblocking. */
    k = bound(&pe);
    T(WSAEventSelect(k, e, FD_READ));
    T(WSAEventSelect(k, e, 0));
    recv1(k);
    R("9m recv on an empty queue after events 0");
    closesocket(k);

    closesocket(a);
    closesocket(b);
    closesocket(c);
    closesocket(d);
    closesocket(f);
    closesocket(g);
    closesocket(h);
    closesocket(s);
    DestroyWindow(w);
    CloseHandle(e);
}

/* ---- 10: follow-ups of the second evidence pass ---- */

typedef int (PASCAL *async_t)(SOCKET, HWND, u_int, long);

static void t10(void)
{
    u_short p;
    SOCKET s = udp(), k;
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HWND w = CreateWindowExA(0, "STATIC", "wsevsel10", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    HWND gone = CreateWindowExA(0, "STATIC", "gone", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    HMODULE ws1 = LoadLibraryA("WSOCK32.DLL");
    async_t async1 = ws1 ? (async_t)GetProcAddress(ws1, "WSAAsyncSelect") : 0;
    DestroyWindow(gone);

    /* a: event select gave FD_READ, enum, events 0, async select. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    show_enum("10a enum", k, e);
    T(WSAEventSelect(k, e, 0));
    T(WSAAsyncSelect(k, w, WM_USER + 20, FD_READ));
    Sleep(200);
    P("10a async select after events 0: %d messages", pumped(w, WM_USER + 20));
    T(WSAAsyncSelect(k, w, WM_USER + 20, FD_READ));
    Sleep(200);
    P("10a a second async select: %d messages", pumped(w, WM_USER + 20));
    closesocket(k);

    /* b: 8f's last step, counted: FD_READ given and recorded, a second
       datagram, then an async select of FD_READ. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    send_to(s, p, 5);
    Sleep(200);
    T(WSAAsyncSelect(k, w, WM_USER + 21, FD_READ));
    Sleep(200);
    P("10b async select, FD_READ recorded: %d messages", pumped(w, WM_USER + 21));
    show_enum("10b enum", k, e);
    closesocket(k);

    /* c: a recv that empties the queue, FD_READ recorded. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    recv1(k);
    show_enum("10c enum after a recv emptied the queue", k, e);
    closesocket(k);

    /* d: two datagrams, the second with FD_READ recorded, then the same
       select again; and events 0 then FD_READ with nothing new. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    ResetEvent(e);
    send_to(s, p, 5);
    Sleep(200);
    T(WSAEventSelect(k, e, FD_READ));
    P("10d the same select again: %s", state(e, 0));
    show_enum("10d enum", k, e);
    T(WSAEventSelect(k, e, 0));
    T(WSAEventSelect(k, e, FD_READ));
    P("10d events 0, then FD_READ, nothing new: %s", state(e, 0));
    show_enum("10d enum again", k, e);
    closesocket(k);

    /* e: FD_READ and FD_WRITE recorded, then a select of FD_READ. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ | FD_WRITE));
    send_to(s, p, 4);
    Sleep(200);
    T(WSAEventSelect(k, e, FD_READ));
    show_enum("10e enum after a select of FD_READ", k, e);
    closesocket(k);

    /* f: 9b, then an event select of FD_READ again. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    show_enum("10f enum", k, e);
    T(WSAAsyncSelect(k, w, WM_USER + 22, FD_READ));
    Sleep(200);
    P("10f %d messages", pumped(w, WM_USER + 22));
    T(WSAEventSelect(k, e, FD_READ));
    P("10f event select read: %s", state(e, 0));
    show_enum("10f enum after", k, e);
    closesocket(k);

    /* g: windows that aren't, with and without events. */
    k = bound(&p);
    T(WSAAsyncSelect(k, (HWND)0x1234, WM_USER + 23, 0));
    R("10g async select, window 1234h, no events");
    T(WSAAsyncSelect(k, (HWND)0x1234, WM_USER + 23, FD_READ));
    R("10g async select, window 1234h, FD_READ");
    T(WSAAsyncSelect(k, gone, WM_USER + 23, 0));
    R("10g async select, a destroyed window, no events");
    T(WSAAsyncSelect(k, gone, WM_USER + 23, FD_READ));
    R("10g async select, a destroyed window, FD_READ");
    if (async1) {
        T(async1(k, 0, 0, 0));
        R("10g WSOCK32 async select, window 0, no events");
    } else {
        P("10g no WSOCK32 WSAAsyncSelect");
    }
    closesocket(k);

    /* h: FD_WRITE given by an event select, then two async selects. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_WRITE));
    T(WSAAsyncSelect(k, w, WM_USER + 24, FD_WRITE));
    Sleep(200);
    P("10h first async select: %d messages", pumped(w, WM_USER + 24));
    T(WSAAsyncSelect(k, w, WM_USER + 24, FD_WRITE));
    Sleep(200);
    P("10h second async select: %d messages", pumped(w, WM_USER + 24));
    closesocket(k);

    /* i: 9h counted right after the enum. */
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 25, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    P("10i %d messages", pumped(w, WM_USER + 25));
    show_enum("10i enum", k, e);
    Sleep(200);
    P("10i after the enum: %d messages", pumped(w, WM_USER + 25));
    closesocket(k);

    /* j: the record of a posted FD_WRITE. */
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 26, FD_WRITE));
    Sleep(200);
    P("10j %d messages", pumped(w, WM_USER + 26));
    show_enum("10j enum after an async FD_WRITE", k, e);
    closesocket(k);
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_WRITE));
    T(WSAAsyncSelect(k, w, WM_USER + 26, FD_WRITE));
    Sleep(200);
    pumped(w, WM_USER + 26);
    show_enum("10j enum, event FD_WRITE then async FD_WRITE", k, e);
    closesocket(k);

    /* k: an event select of FD_WRITE, a datagram, an async select of
       FD_READ. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_WRITE));
    send_to(s, p, 4);
    Sleep(200);
    T(WSAAsyncSelect(k, w, WM_USER + 27, FD_READ));
    Sleep(200);
    P("10k %d messages", pumped(w, WM_USER + 27));
    closesocket(k);

    closesocket(s);
    DestroyWindow(w);
    CloseHandle(e);
}

/* ---- 11: follow-ups of the third evidence pass ---- */

static void t11(void)
{
    u_short p;
    SOCKET s = udp(), k;
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HWND w = CreateWindowExA(0, "STATIC", "wsevsel11", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    HWND gone;
    HMODULE ws1 = LoadLibraryA("WSOCK32.DLL");
    async_t async1 = ws1 ? (async_t)GetProcAddress(ws1, "WSAAsyncSelect") : 0;
    u_long nb = 0;

    /* a: a second datagram while FD_READ is recorded, the enum, then
       the same select; with events 0 for the enum; through async. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    send_to(s, p, 5);
    Sleep(200);
    show_enum("11a enum", k, e);
    T(WSAEventSelect(k, e, FD_READ));
    P("11a the same select after the enum: %s", state(e, 0));
    closesocket(k);
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    send_to(s, p, 5);
    Sleep(200);
    T(WSAEventSelect(k, e, 0));
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_READ));
    P("11a events 0 in place of the enum: %s", state(e, 0));
    closesocket(k);
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 30, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    send_to(s, p, 5);
    Sleep(200);
    P("11a async %d messages", pumped(w, WM_USER + 30));
    show_enum("11a async enum", k, e);
    T(WSAAsyncSelect(k, w, WM_USER + 30, FD_READ));
    Sleep(200);
    P("11a async select after the enum: %d messages", pumped(w, WM_USER + 30));
    closesocket(k);

    /* b: FD_WRITE posted by an async select, the enum, then a select. */
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 31, FD_WRITE));
    Sleep(200);
    P("11b %d messages", pumped(w, WM_USER + 31));
    show_enum("11b enum", k, e);
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_WRITE));
    P("11b event select write after the enum: %s", state(e, 0));
    show_enum("11b enum after", k, e);
    closesocket(k);
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 31, FD_WRITE));
    Sleep(200);
    pumped(w, WM_USER + 31);
    show_enum("11b async enum", k, e);
    T(WSAAsyncSelect(k, w, WM_USER + 31, FD_WRITE));
    Sleep(200);
    P("11b async select write after the enum: %d messages", pumped(w, WM_USER + 31));
    closesocket(k);

    /* c: the same event select again, the event reset, no enum. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_READ));
    P("11c read again, event reset: %s", state(e, 0));
    closesocket(k);
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_WRITE));
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_WRITE));
    P("11c write again, event reset: %s", state(e, 0));
    closesocket(k);

    /* d: a failed async select over a live one. */
    gone = CreateWindowExA(0, "STATIC", "gone", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    k = bound(&p);
    T(WSAAsyncSelect(k, gone, WM_USER + 32, FD_READ));
    DestroyWindow(gone);
    T(WSAAsyncSelect(k, gone, 0, 0));
    R("11d async select of 0, the window destroyed");
    T(ioctlsocket(k, FIONBIO, &nb));
    R("11d FIONBIO 0 after it");
    closesocket(k);
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 33, FD_READ));
    T(WSAAsyncSelect(k, 0, 0, 0));
    R("11d async select of 0, window 0, over a live one");
    send_to(s, p, 4);
    Sleep(200);
    P("11d after a datagram: %d messages", pumped(w, WM_USER + 33));
    T(ioctlsocket(k, FIONBIO, &nb));
    R("11d FIONBIO 0 after it");
    closesocket(k);

    /* e: WSOCK32 with handles that aren't windows. */
    k = bound(&p);
    if (async1) {
        T(async1(k, (HWND)0x1234, 0, 0));
        R("11e WSOCK32, window 1234h, no events");
        T(async1(k, (HWND)0x1234, WM_USER + 34, FD_READ));
        R("11e WSOCK32, window 1234h, FD_READ");
        T(async1(k, gone, 0, 0));
        R("11e WSOCK32, a destroyed window, no events");
        T(async1(k, gone, WM_USER + 34, FD_READ));
        R("11e WSOCK32, a destroyed window, FD_READ");
    }
    closesocket(k);

    /* f: an async select of FD_READ over a record of both. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ | FD_WRITE));
    send_to(s, p, 4);
    Sleep(200);
    T(WSAAsyncSelect(k, w, WM_USER + 35, FD_READ));
    Sleep(200);
    P("11f %d messages", pumped(w, WM_USER + 35));
    show_enum("11f enum", k, e);
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_WRITE));
    P("11f event select write after: %s", state(e, 0));
    closesocket(k);

    closesocket(s);
    DestroyWindow(w);
    CloseHandle(e);
}

/* ---- 12: follow-ups of the fourth evidence pass ---- */

static void t12(void)
{
    u_short p;
    SOCKET s = udp(), k;
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HWND w = CreateWindowExA(0, "STATIC", "wsevsel12", 0, 0, 0, 10, 10, 0, 0, 0, 0);

    /* a: FD_READ recorded, events 0, the same select, one datagram. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    T(WSAEventSelect(k, e, 0));
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_READ));
    P("12a read after events 0, one datagram: %s", state(e, 0));
    show_enum("12a enum", k, e);
    closesocket(k);

    /* b: FD_WRITE recorded, hidden by a select of FD_READ, then asked
       for again. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ | FD_WRITE));
    T(WSAEventSelect(k, e, FD_READ));
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_WRITE));
    P("12b write after a select of read: %s", state(e, 0));
    show_enum("12b enum", k, e);
    closesocket(k);

    /* c: FD_WRITE recorded, events 0, then FD_WRITE again. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_WRITE));
    T(WSAEventSelect(k, e, 0));
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_WRITE));
    P("12c write after events 0: %s", state(e, 0));
    show_enum("12c enum", k, e);
    closesocket(k);

    /* d: FD_READ recorded, unselected at the enum, then asked for. */
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    T(WSAEventSelect(k, e, 0));
    show_enum("12d enum under events 0", k, e);
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_READ));
    P("12d read after it: %s", state(e, 0));
    show_enum("12d enum after", k, e);
    closesocket(k);
    k = bound(&p);
    T(WSAEventSelect(k, e, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    T(WSAEventSelect(k, e, FD_WRITE));
    show_enum("12d enum under write", k, e);
    ResetEvent(e);
    T(WSAEventSelect(k, e, FD_READ));
    P("12d read after the enum under write: %s", state(e, 0));
    show_enum("12d enum after it", k, e);
    closesocket(k);

    /* e: async FD_READ, two datagrams, events 0, a recv that leaves
       one, async FD_READ. */
    k = bound(&p);
    T(WSAAsyncSelect(k, w, WM_USER + 40, FD_READ));
    send_to(s, p, 4);
    Sleep(200);
    send_to(s, p, 5);
    Sleep(200);
    P("12e %d messages", pumped(w, WM_USER + 40));
    T(WSAEventSelect(k, e, 0));
    recv1(k);
    R("12e recv, one left");
    T(WSAAsyncSelect(k, w, WM_USER + 40, FD_READ));
    Sleep(200);
    P("12e async select read again: %d messages", pumped(w, WM_USER + 40));
    closesocket(k);

    closesocket(s);
    DestroyWindow(w);
    CloseHandle(e);
}

/* ---- running the sections ---- */

typedef void (*section_t)(void);
static section_t cur;
static DWORD WINAPI runner(LPVOID p)
{
    cur();
    return 0;
}

static void run(const char *name, section_t f, DWORD limit)
{
    HANDLE th;
    DWORD id;
    P("== %s", name);
    cur = f;
    th = CreateThread(0, 0, runner, 0, 0, &id);
    if (!th) {
        P("%s: CreateThread failed", name);
        return;
    }
    if (WaitForSingleObject(th, limit) == WAIT_TIMEOUT) {
        P("%s: TIMEOUT after %u ms, thread left behind", name, limit);
        TerminateThread(th, 1);
    }
    CloseHandle(th);
}

void start(void)
{
    WSADATA d;
    HANDLE e;
    WSANETWORKEVENTS n;
    InitializeCriticalSection(&logcs);
    CreateDirectoryA("C:\\PRB", 0);
    logf = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, 0);
    P("wsevsel: WSAEventSelect probe");
    P("GetVersion %08X", GetVersion());
    e = CreateEventA(0, TRUE, FALSE, 0);
    T(WSAEventSelect(0x1234, e, FD_READ));
    R("0 before WSAStartup, select");
    T(WSAEnumNetworkEvents(0x1234, e, &n));
    R("0 before WSAStartup, enum");
    CloseHandle(e);
    T(WSAStartup(0x0202, &d));
    R("main WSAStartup(0202)");
    LOOP = inet_addr("127.0.0.1");
    run("1 argument checks", t1, 20000);
    run("2 FD_WRITE", t2, 20000);
    run("3 FD_READ, auto-reset event, no enum", t3, 30000);
    run("4 the record", t4, 30000);
    run("5 cancelling and another event", t5, 20000);
    run("6 WSAAsyncSelect", t6, 20000);
    run("7 the event, and datagrams already queued", t7, 20000);
    run("8 switching, and events 0", t8, 20000);
    run("9 follow-ups", t9, 30000);
    run("10 follow-ups of the second pass", t10, 30000);
    run("11 follow-ups of the third pass", t11, 30000);
    run("12 follow-ups of the fourth pass", t12, 30000);
    P("done");
    CloseHandle(logf);
    ExitProcess(0);
}
