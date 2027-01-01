/* WSAIOCTL.EXE: what Windows 98 SE's WS2_32 does for WSAIoctl (#3399: Need
   for Speed Underground 2 imports it). Writes C:\PRB\PRB.TXT, ending with
   a line "done". It sends over loopback alone. Each section runs in a
   thread of its own, given up after a time limit. Build with Open Watcom
   (build.cmd). */
#include <winsock2.h>
#include <windows.h>
#include <stdarg.h>

#define IO_(x) (0x20000000 | (x))
#define OR_(x) (0x40000000 | (x))
#define IN_(x) (0x80000000 | (x))
#define RW_(x) (0xC0000000 | (x))
#define WS2 0x08000000
#define KEEPALIVE_VALS 0x98000004

static HANDLE logf;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(line, fmt, ap);
    va_end(ap);
    lstrcatA(line, "\r\n");
    WriteFile(logf, line, lstrlenA(line), &n, NULL);
    FlushFileBuffers(logf);
}

static const struct { DWORD code; const char *name; } codes[] = {
    {0x8004667E, "FIONBIO"},
    {0x4004667F, "FIONREAD"},
    {0x8004667D, "FIOASYNC"},
    {0x40047307, "SIOCATMARK"},
    {0x80047300, "SIOCSHIWAT"},
    {0x40047301, "SIOCGHIWAT"},
    {0x80047302, "SIOCSLOWAT"},
    {0x40047303, "SIOCGLOWAT"},
    {0x4004747F, "SIO_GET_INTERFACE_LIST"},
    {IN_(WS2 | 1), "SIO_ASSOCIATE_HANDLE"},
    {IO_(WS2 | 2), "SIO_ENABLE_CIRCULAR_QUEUEING"},
    {OR_(WS2 | 3), "SIO_FIND_ROUTE"},
    {IO_(WS2 | 4), "SIO_FLUSH"},
    {OR_(WS2 | 5), "SIO_GET_BROADCAST_ADDRESS"},
    {RW_(WS2 | 6), "SIO_GET_EXTENSION_FUNCTION_POINTER"},
    {RW_(WS2 | 7), "SIO_GET_QOS"},
    {RW_(WS2 | 8), "SIO_GET_GROUP_QOS"},
    {IN_(WS2 | 9), "SIO_MULTIPOINT_LOOPBACK"},
    {IN_(WS2 | 10), "SIO_MULTICAST_SCOPE"},
    {IN_(WS2 | 11), "SIO_SET_QOS"},
    {IN_(WS2 | 12), "SIO_SET_GROUP_QOS"},
    {RW_(WS2 | 13), "SIO_TRANSLATE_HANDLE"},
    {RW_(WS2 | 20), "SIO_ROUTING_INTERFACE_QUERY"},
    {IN_(WS2 | 21), "SIO_ROUTING_INTERFACE_CHANGE"},
    {OR_(WS2 | 22), "SIO_ADDRESS_LIST_QUERY"},
    {IO_(WS2 | 23), "SIO_ADDRESS_LIST_CHANGE"},
    {OR_(WS2 | 24), "SIO_QUERY_TARGET_PNP_HANDLE"},
    {0x98000001, "SIO_RCVALL"},
    {0x98000002, "SIO_RCVALL_MCAST"},
    {0x98000003, "SIO_RCVALL_IGMPMCAST"},
    {KEEPALIVE_VALS, "SIO_KEEPALIVE_VALS"},
    {0x98000005, "SIO_ABSORB_RTRALERT"},
    {0x98000006, "SIO_UCAST_IF"},
    {0x9800000C, "SIO_UDP_CONNRESET"},
    {0x12345678, "12345678h"},
    {0, "0"},
};
#define CODES (sizeof codes / sizeof *codes)
#define NBIO 0x8004667E
#define NREAD 0x4004667F

static union { DWORD d[256]; char b[1024]; } out;
static DWORD got;

/* One call, logged with what it left: the count, and the output's DWORDs
   up to the last it changed (16 at most). A DWORD still ABABABABh wasn't
   written. */
static int call(const char *label, SOCKET s, DWORD code, void *in, DWORD cin,
                void *o, DWORD cout, DWORD *count, WSAOVERLAPPED *ov,
                LPWSAOVERLAPPED_COMPLETION_ROUTINE done)
{
    char line[1000];
    int r, e, i, last = -1;
    memset(&out, 0xAB, sizeof out);
    got = 0xABABABAB;
    WSASetLastError(0);
    r = WSAIoctl(s, code, in, cin, o, cout, count, ov, done);
    e = WSAGetLastError();
    for (i = 0; i < 256; i++)
        if (out.d[i] != 0xABABABAB) last = i;
    wsprintfA(line, "%s: ret %d err %d count %08lX", label, r, e, got);
    if (last >= 0) lstrcatA(line, " out");
    for (i = 0; i <= last; i++) {
        int from = i;
        while (i < last && out.d[i] == 0xABABABAB && out.d[i + 1] == 0xABABABAB) i++;
        if (i > from) wsprintfA(line + lstrlenA(line), " ABABABAB*%d", i - from + 1);
        else wsprintfA(line + lstrlenA(line), " %08lX", out.d[i]);
    }
    put("%s", line);
    return r;
}

static SOCKET udp(void) { return socket(AF_INET, SOCK_DGRAM, 0); }
static SOCKET tcp(void) { return socket(AF_INET, SOCK_STREAM, 0); }

static void address(struct sockaddr_in *a, const char *ip, int port)
{
    memset(a, 0, sizeof *a);
    a->sin_family = AF_INET;
    a->sin_addr.s_addr = inet_addr(ip);
    a->sin_port = htons((u_short)port);
}

static u_short bound(SOCKET s, const char *ip)
{
    struct sockaddr_in a;
    int n = sizeof a;
    address(&a, ip, 0);
    if (bind(s, (struct sockaddr *)&a, sizeof a))
        put("  bind err %d", WSAGetLastError());
    getsockname(s, (struct sockaddr *)&a, &n);
    return ntohs(a.sin_port);
}

static void queue(SOCKET s, u_short port, int len)
{
    struct sockaddr_in a;
    char b[64];
    memset(b, 'x', sizeof b);
    address(&a, "127.0.0.1", port);
    if (sendto(s, b, len, 0, (struct sockaddr *)&a, sizeof a) != len)
        put("  sendto err %d", WSAGetLastError());
}

static void nonblocking(SOCKET s)
{
    u_long on = 1;
    ioctlsocket(s, FIONBIO, &on);
}

/* ---- 1: every code on each kind of socket: in a DWORD of 1, out 1024
   bytes; then the same with nothing in and nothing out. ---- */
static void codes_on(const char *kind, SOCKET s)
{
    int i;
    char label[128];
    for (i = 0; i < CODES; i++) {
        DWORD in[8];
        memset(in, 0, sizeof in);
        in[0] = 1;
        wsprintfA(label, "1 %s %s", kind, codes[i].name);
        call(label, s, codes[i].code, in, 4, &out, sizeof out, &got, 0, 0);
        wsprintfA(label, "1 %s %s, no buffers", kind, codes[i].name);
        call(label, s, codes[i].code, 0, 0, 0, 0, &got, 0, 0);
    }
}

static void t1a(void)
{
    SOCKET s = udp();
    nonblocking(s);
    codes_on("UDP unbound", s);
    closesocket(s);
}

static void t1b(void)
{
    SOCKET s = udp();
    bound(s, "0.0.0.0");
    nonblocking(s);
    codes_on("UDP bound", s);
    closesocket(s);
}

static void t1c(void)
{
    SOCKET s = tcp();
    nonblocking(s);
    codes_on("TCP", s);
    closesocket(s);
}

static void t1d(void)
{
    int i;
    char label[128];
    for (i = 0; i < CODES; i++) {
        DWORD in = 1;
        wsprintfA(label, "1 no socket %s", codes[i].name);
        call(label, 0x1234, codes[i].code, &in, 4, &out, sizeof out, &got, 0, 0);
    }
}

/* ---- 2: FIONBIO ---- */
static void t2(void)
{
    SOCKET s = udp();
    DWORD on[2] = {1, 0}, off = 0;
    WORD half = 1;
    char b[8];
    int r;
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    bound(s, "127.0.0.1");
    call("2a FIONBIO 1, in 4, no out", s, NBIO, on, 4, 0, 0, &got, 0, 0);
    WSASetLastError(0);
    r = recv(s, b, 8, 0);
    put("2a then recv ret %d err %d", r, WSAGetLastError());
    call("2b FIONBIO 1, in 8", s, NBIO, on, 8, 0, 0, &got, 0, 0);
    call("2c FIONBIO 1, in 2", s, NBIO, &half, 2, 0, 0, &got, 0, 0);
    call("2d FIONBIO 1, in 0", s, NBIO, on, 0, 0, 0, &got, 0, 0);
    call("2e FIONBIO, in NULL with 4", s, NBIO, 0, 4, 0, 0, &got, 0, 0);
    call("2f FIONBIO 0, count NULL", s, NBIO, &off, 4, 0, 0, 0, 0, 0);
    call("2g FIONBIO 1, out 4", s, NBIO, on, 4, &out, 4, &got, 0, 0);
    call("2h FIONBIO 1, in NULL with 0", s, NBIO, 0, 0, 0, 0, &got, 0, 0);
    WSAEventSelect(s, e, FD_READ);
    call("2j FIONBIO 0 with an event selected", s, NBIO, &off, 4, 0, 0, &got, 0, 0);
    call("2j FIONBIO 1 with an event selected", s, NBIO, on, 4, 0, 0, &got, 0, 0);
    WSAEventSelect(s, e, 0);
    call("2k FIONBIO 0 after it", s, NBIO, &off, 4, 0, 0, &got, 0, 0);
    off = 2;
    call("2l FIONBIO 2", s, NBIO, &off, 4, 0, 0, &got, 0, 0);
    closesocket(s);
    call("2m a closed socket", s, NBIO, on, 4, 0, 0, &got, 0, 0);
}

/* ---- 3: FIONREAD ---- */
static void t3(void)
{
    SOCKET s = udp(), c = udp();
    u_short port = bound(s, "127.0.0.1");
    char b[64];
    call("3a FIONREAD, nothing queued", s, NREAD, 0, 0, &out, 4, &got, 0, 0);
    queue(c, port, 10);
    queue(c, port, 20);
    Sleep(200);
    call("3b 10 and 20 bytes queued", s, NREAD, 0, 0, &out, 4, &got, 0, 0);
    call("3c out 8", s, NREAD, 0, 0, &out, 8, &got, 0, 0);
    call("3d out 2", s, NREAD, 0, 0, &out, 2, &got, 0, 0);
    call("3e out 0", s, NREAD, 0, 0, &out, 0, &got, 0, 0);
    call("3f out NULL with 4", s, NREAD, 0, 0, 0, 4, &got, 0, 0);
    call("3g count NULL", s, NREAD, 0, 0, &out, 4, 0, 0, 0);
    call("3i in 4 as well", s, NREAD, b, 4, &out, 4, &got, 0, 0);
    recv(s, b, 64, 0);
    call("3j after a recv", s, NREAD, 0, 0, &out, 4, &got, 0, 0);
    recv(s, b, 64, 0);
    call("3k after the second", s, NREAD, 0, 0, &out, 4, &got, 0, 0);
    closesocket(s);
    closesocket(c);
}

/* ---- 4: the codes about addresses ---- */
static void t4(void)
{
    SOCKET s = udp();
    struct sockaddr_in a;
    static const char *to[] = {"127.0.0.1", "10.0.2.2", "10.0.2.15",
                               "192.0.2.1", "255.255.255.255", "224.0.0.1", "0.0.0.0"};
    char label[128];
    int i, n;
    nonblocking(s);
    for (i = 0; i < 7; i++) {
        address(&a, to[i], 5000);
        wsprintfA(label, "4a ROUTING_INTERFACE_QUERY %s", to[i]);
        call(label, s, RW_(WS2 | 20), &a, 16, &out, 16, &got, 0, 0);
        wsprintfA(label, "4a ROUTING_INTERFACE_CHANGE %s", to[i]);
        call(label, s, IN_(WS2 | 21), &a, 16, 0, 0, &got, 0, 0);
    }
    address(&a, "10.0.2.2", 5000);
    call("4e ROUTING_INTERFACE_QUERY, in 8", s, RW_(WS2 | 20), &a, 8, &out, 16, &got, 0, 0);
    call("4e ROUTING_INTERFACE_QUERY, out 8", s, RW_(WS2 | 20), &a, 16, &out, 8, &got, 0, 0);
    call("4e ROUTING_INTERFACE_QUERY, in 32 and out 32", s, RW_(WS2 | 20), &a, 32, &out, 32, &got, 0, 0);
    call("4e ROUTING_INTERFACE_CHANGE, in 8", s, IN_(WS2 | 21), &a, 8, 0, 0, &got, 0, 0);
    a.sin_family = 5;
    call("4e ROUTING_INTERFACE_QUERY, family 5", s, RW_(WS2 | 20), &a, 16, &out, 16, &got, 0, 0);
    call("4e ROUTING_INTERFACE_CHANGE, family 5", s, IN_(WS2 | 21), &a, 16, 0, 0, &got, 0, 0);
    for (n = 0; n <= 40; n += n < 24 ? 8 : 4) {
        wsprintfA(label, "4b ADDRESS_LIST_QUERY, out %d", n);
        call(label, s, OR_(WS2 | 22), 0, 0, &out, n, &got, 0, 0);
    }
    for (n = 8; n <= 32; n += 8) {
        wsprintfA(label, "4c GET_BROADCAST_ADDRESS, out %d", n);
        call(label, s, OR_(WS2 | 5), 0, 0, &out, n, &got, 0, 0);
    }
    for (n = 0; n <= 304; n += 38) {
        wsprintfA(label, "4d GET_INTERFACE_LIST, out %d", n);
        call(label, s, 0x4004747F, 0, 0, &out, n, &got, 0, 0);
    }
    closesocket(s);
}

/* ---- 5: overlapped ---- */
static int completed;
static DWORD c_error, c_count;
static WSAOVERLAPPED *c_ov;

static void CALLBACK completion(DWORD error, DWORD count, WSAOVERLAPPED *o, DWORD flags)
{
    completed++;
    c_error = error;
    c_count = count;
    c_ov = o;
}

static void ov_state(const char *label, WSAOVERLAPPED *o)
{
    put("%s: Internal %08lX InternalHigh %08lX event %s", label, o->Internal,
        o->InternalHigh,
        !o->hEvent ? "none"
        : WaitForSingleObject(o->hEvent, 0) == WAIT_OBJECT_0 ? "set" : "not set");
}

static void ov_clear(WSAOVERLAPPED *o, HANDLE e)
{
    memset(o, 0xAB, sizeof *o);
    o->hEvent = e;
    if (e) ResetEvent(e);
}

static void t5(void)
{
    SOCKET s = udp(), c = udp();
    u_short port = bound(s, "127.0.0.1");
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE e2 = CreateEventA(0, TRUE, FALSE, 0), e4 = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE e5 = CreateEventA(0, TRUE, FALSE, 0), e6 = CreateEventA(0, TRUE, FALSE, 0);
    WSAOVERLAPPED o, o2, o3, o4, o5, o6;
    struct sockaddr_in a;
    DWORD on = 1, r;
    queue(c, port, 10);
    Sleep(200);
    ov_clear(&o, e);
    call("5a FIONREAD with an event", s, NREAD, 0, 0, &out, 4, &got, &o, 0);
    Sleep(100);
    ov_state("5a", &o);
    ov_clear(&o, e);
    call("5b FIONREAD, count NULL", s, NREAD, 0, 0, &out, 4, 0, &o, 0);
    ov_state("5b", &o);
    ov_clear(&o, 0);
    call("5c FIONREAD, a routine", s, NREAD, 0, 0, &out, 4, &got, &o, completion);
    put("5c routine ran %d times before a wait", completed);
    r = SleepEx(200, TRUE);
    put("5c SleepEx ret %lu, routine ran %d times, error %lu count %08lX ov %s", r,
        completed, c_error, c_count, c_ov == &o ? "ours" : "other");
    ov_state("5c", &o);
    ov_clear(&o, e);
    call("5d FIONBIO with an event", s, NBIO, &on, 4, 0, 0, &got, &o, 0);
    ov_state("5d", &o);
    ov_clear(&o, e);
    call("5e an unknown code with an event", s, 0x12345678, &on, 4, &out, 4, &got, &o, 0);
    ov_state("5e", &o);
    completed = 0;
    ov_clear(&o, 0);
    call("5f an unknown code with a routine", s, 0x12345678, &on, 4, &out, 4, &got, &o, completion);
    r = SleepEx(200, TRUE);
    put("5f SleepEx ret %lu, routine ran %d times", r, completed);
    completed = 0;
    call("5g a routine without an OVERLAPPED", s, NREAD, 0, 0, &out, 4, &got, 0, completion);
    r = SleepEx(200, TRUE);
    put("5g SleepEx ret %lu, routine ran %d times", r, completed);
    ov_clear(&o, e);
    call("5h ADDRESS_LIST_CHANGE with an event", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o, 0);
    Sleep(200);
    ov_state("5h", &o);
    WSASetLastError(0);
    r = WSAGetOverlappedResult(s, &o, &got, FALSE, &on);
    put("5h WSAGetOverlappedResult ret %lu err %d", r, WSAGetLastError());
    ov_clear(&o2, e2);
    call("5i a second ADDRESS_LIST_CHANGE", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o2, 0);
    completed = 0;
    ov_clear(&o3, 0);
    call("5j a third with a routine", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o3, completion);
    nonblocking(s);
    ov_clear(&o4, e4);
    call("5k ADDRESS_LIST_CHANGE with an event on a nonblocking socket", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o4, 0);
    ov_state("5k", &o4);
    address(&a, "10.0.2.2", 5000);
    ov_clear(&o5, e5);
    call("5l ROUTING_INTERFACE_CHANGE with an event", s, IN_(WS2 | 21), &a, 16, 0, 0, &got, &o5, 0);
    ov_state("5l", &o5);
    ov_clear(&o6, e6);
    call("5m ADDRESS_LIST_QUERY, out 0, with an event", s, OR_(WS2 | 22), 0, 0, &out, 0, &got, &o6, 0);
    ov_state("5m", &o6);
    ov_clear(&o6, e6);
    call("5m GET_QOS with an event", s, RW_(WS2 | 7), 0, 0, &out, 64, &got, &o6, 0);
    ov_state("5m", &o6);
    ov_clear(&o6, e6);
    call("5m GET_INTERFACE_LIST with an event", s, 0x4004747F, 0, 0, &out, 76, &got, &o6, 0);
    ov_state("5m", &o6);
    closesocket(s);
    Sleep(200);
    ov_state("5h after closesocket", &o);
    ov_state("5i after closesocket", &o2);
    r = SleepEx(200, TRUE);
    put("5j SleepEx ret %lu, routine ran %d times, error %lu count %08lX", r, completed,
        c_error, c_count);
    ov_state("5j after closesocket", &o3);
    ov_state("5k after closesocket", &o4);
    ov_state("5l after closesocket", &o5);
    closesocket(c);
}

/* ---- 6: blocking sockets, and order of the checks ---- */
static void t6(void)
{
    SOCKET s = udp(), t = tcp();
    DWORD on = 1;
    call("6a no socket, bad code", 0x1234, 0x12345678, &on, 4, &out, 4, &got, 0, 0);
    call("6b no socket, count NULL", 0x1234, NREAD, 0, 0, &out, 4, 0, 0, 0);
    call("6c bad code, count NULL", s, 0x12345678, &on, 4, &out, 4, 0, 0, 0);
    call("6d TCP FIONREAD", t, NREAD, 0, 0, &out, 4, &got, 0, 0);
    call("6e TCP SIOCATMARK", t, 0x40047307, 0, 0, &out, 4, &got, 0, 0);
    call("6f TCP FIONBIO 1", t, NBIO, &on, 4, 0, 0, &got, 0, 0);
    {
        u_long a = 7;
        int r;
        WSASetLastError(0);
        r = ioctlsocket(s, SIOCATMARK, &a);
        put("6g ioctlsocket SIOCATMARK UDP ret %d err %d value %08lX", r,
            WSAGetLastError(), a);
        WSASetLastError(0);
        r = ioctlsocket(t, SIOCATMARK, &a);
        put("6g ioctlsocket SIOCATMARK TCP ret %d err %d value %08lX", r,
            WSAGetLastError(), a);
    }
    closesocket(s);
    closesocket(t);
}

/* ---- 7: a call that waits while its socket becomes nonblocking ---- */
static DWORD WINAPI blocked(void *p)
{
    DWORD n = 0xABABABAB;
    call("7 ADDRESS_LIST_CHANGE", (SOCKET)p, IO_(WS2 | 23), 0, 0, 0, 0, &n, 0, 0);
    call("7 FIONREAD of the same thread then", (SOCKET)p, NREAD, 0, 0, &out, 4, &n, 0, 0);
    return 0;
}

static void t7(void)
{
    SOCKET s = udp();
    DWORD id;
    HANDLE t = CreateThread(NULL, 0, blocked, (void *)s, 0, &id);
    put("7 before: %s", WaitForSingleObject(t, 700) ? "waiting" : "ended");
    nonblocking(s);
    put("7 nonblocking: %s", WaitForSingleObject(t, 1500) ? "waiting" : "ended");
    closesocket(s);
    put("7 closed: %s", WaitForSingleObject(t, 1500) ? "waiting" : "ended");
}

/* ---- 8: what becomes of calls that are under way ---- */
static WSAOVERLAPPED tov;

static DWORD WINAPI leaves(void *p)
{
    call("8 ADDRESS_LIST_CHANGE of a thread", (SOCKET)p, IO_(WS2 | 23), 0, 0, 0, 0, &got, &tov, 0);
    return 0;
}

static DWORD WINAPI stays(void *p)
{
    leaves(p);
    Sleep(INFINITE);
    return 0;
}

static void result(const char *label, SOCKET s, WSAOVERLAPPED *o)
{
    DWORD n = 0xABABABAB, flags = 0xABABABAB;
    int r;
    WSASetLastError(0);
    r = WSAGetOverlappedResult(s, o, &n, FALSE, &flags);
    put("%s: WSAGetOverlappedResult ret %d err %d count %08lX flags %08lX", label, r,
        WSAGetLastError(), n, flags);
}

static void events(const char *label, SOCKET s, HANDLE e)
{
    WSANETWORKEVENTS n;
    int r, set = WaitForSingleObject(e, 0) == WAIT_OBJECT_0;
    memset(&n, 0, sizeof n);
    r = WSAEnumNetworkEvents(s, e, &n);
    put("%s: event %s, WSAEnumNetworkEvents ret %d events %08lX", label,
        set ? "set" : "not set", r, n.lNetworkEvents);
}

static void t8(void)
{
    SOCKET s = udp(), c = udp(), b = udp();
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0), e2 = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE n = CreateEventA(0, TRUE, FALSE, 0), t;
    WSAOVERLAPPED o, o2, o3;
    DWORD id, on = 1;
    int i, r;
    ov_clear(&o, e);
    call("8a FIONREAD with an event", s, NREAD, 0, 0, &out, 4, &got, &o, 0);
    result("8a", s, &o);
    result("8a no socket", 0x1234, &o);
    ov_clear(&o, 0);
    call("8b FIONREAD without an event", s, NREAD, 0, 0, &out, 4, &got, &o, 0);
    result("8b", s, &o);
    ov_clear(&o, e);
    call("8c an unknown code", s, 0x12345678, &on, 4, &out, 4, &got, &o, 0);
    result("8c", s, &o);
    ov_clear(&o, e);
    call("8d ADDRESS_LIST_CHANGE", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o, 0);
    result("8d", s, &o);
    for (i = 0; i < 2; i++) {
        ov_clear(&tov, e2);
        t = CreateThread(NULL, 0, i ? stays : leaves, (void *)c, 0, &id);
        Sleep(300);
        if (i) TerminateThread(t, 0);
        Sleep(300);
        ov_state(i ? "8e the thread terminated" : "8e the thread ended", &tov);
        result("8e", c, &tov);
    }
    nonblocking(b);
    WSAEventSelect(b, n, FD_ADDRESS_LIST_CHANGE | FD_ROUTING_INTERFACE_CHANGE);
    events("8f selected", b, n);
    call("8f ADDRESS_LIST_CHANGE, nonblocking", b, IO_(WS2 | 23), 0, 0, 0, 0, &got, 0, 0);
    events("8f after the call", b, n);
    ov_clear(&o2, e2);
    call("8g ADDRESS_LIST_CHANGE", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o2, 0);
    completed = 0;
    ov_clear(&o3, 0);
    call("8g with a routine", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &o3, completion);
    r = WSACleanup();
    put("8g WSACleanup ret %d", r);
    Sleep(200);
    ov_state("8g after WSACleanup", &o2);
    r = SleepEx(200, TRUE);
    put("8g SleepEx ret %lu, routine ran %d times, error %lu count %08lX", r, completed,
        c_error, c_count);
    ov_state("8g the routine's", &o3);
    put("8g a socket: %s", udp() == INVALID_SOCKET ? "none" : "made");
}

/* ---- 9: WSAGetOverlappedResult that waits ---- */
static WSAOVERLAPPED wov;

static DWORD WINAPI waits(void *p)
{
    DWORD n = 0xABABABAB, flags = 0xABABABAB;
    int r;
    WSASetLastError(0);
    r = WSAGetOverlappedResult((SOCKET)p, &wov, &n, TRUE, &flags);
    put("9 waiting: WSAGetOverlappedResult ret %d err %d count %08lX flags %08lX", r,
        WSAGetLastError(), n, flags);
    return 0;
}

static void t9(void)
{
    static const char *const ways[] = {"its event set", "closesocket", "no event",
                                       "a bad handle"};
    HANDLE e = CreateEventA(0, TRUE, FALSE, 0), t;
    WSADATA d;
    SOCKET s;
    DWORD id;
    int i;
    WSAStartup(0x0202, &d);
    for (i = 0; i < 4; i++) {
        s = udp();
        ov_clear(&wov, i == 2 ? 0 : i == 3 ? (HANDLE)0x1234 : e);
        call("9 ADDRESS_LIST_CHANGE", s, IO_(WS2 | 23), 0, 0, 0, 0, &got, &wov, 0);
        t = CreateThread(NULL, 0, waits, (void *)s, 0, &id);
        put("9 %s, before: %s", ways[i], WaitForSingleObject(t, 700) ? "waiting" : "ended");
        if (i == 0) SetEvent(e);
        if (i) closesocket(s);
        put("9 %s: %s", ways[i], WaitForSingleObject(t, 1500) ? "waiting" : "ended");
        if (i == 0) closesocket(s);
        WaitForSingleObject(t, 1500);
    }
}

typedef void (*SECTION)(void);
static const struct { const char *name; SECTION f; } sections[] = {
    {"1a", t1a}, {"1b", t1b}, {"1c", t1c}, {"1d", t1d}, {"2", t2},
    {"3", t3}, {"4", t4}, {"5", t5}, {"6", t6}, {"7", t7}, {"8", t8}, {"9", t9}};

static DWORD WINAPI run(void *p)
{
    ((SECTION)p)();
    return 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    DWORD id, on = 1;
    WSADATA d;
    HANDLE t;
    logf = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    put("version %08lX", GetVersion());
    call("0 before WSAStartup", 0x1234, NBIO, &on, 4, 0, 0, &got, 0, 0);
    i = WSAStartup(0x0202, &d);
    put("WSAStartup ret %d version %04X", i, d.wVersion);
    for (i = 0; i < sizeof sections / sizeof *sections; i++) {
        t = CreateThread(NULL, 0, run, sections[i].f, 0, &id);
        if (WaitForSingleObject(t, 60000) != WAIT_OBJECT_0) {
            put("section %s given up", sections[i].name);
        }
    }
    put("done");
    CloseHandle(logf);
    return 0;
}
