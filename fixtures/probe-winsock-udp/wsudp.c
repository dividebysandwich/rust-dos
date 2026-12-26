/* WSUDP.EXE: what Windows 98 SE's Winsock does for UDP datagram
   sockets, for #3507 (LAN play over IPX/UDP). Uses WSOCK32 (Winsock 1.1,
   WSAStartup(0x0101)) unless a line says WS2_32. Writes C:\PRB\PRB.TXT,
   ending with a line "done". Needs no peer: it uses loopback, the
   machine's own address, broadcasts and one address on its subnet that
   no host has. Each section runs in a thread of its own, which the main
   thread gives up on after a time limit, so a call that hangs costs only
   its section. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <winsock.h>

/* winsock.h (1.1) numbering for the IP level's options, which WSOCK32
   takes. */
#define W1_IP_MULTICAST_TTL 3
#define W1_IP_MULTICAST_LOOP 4
#define W1_IP_TTL 7
/* Winsock 2's SOL_SOCKET options. */
#define W2_SO_MAX_MSG_SIZE 0x2003
#define W2_SO_PROTOCOL_INFOA 0x2004

#pragma function(memset, memcpy)
void *memset(void *d, int c, size_t n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}
void *memcpy(void *d, const void *s, size_t n)
{
    unsigned char *p = d;
    const unsigned char *q = s;
    while (n--)
        *p++ = *q++;
    return d;
}

static HANDLE logf;
static CRITICAL_SECTION logcs;
static DWORD t0;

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

#define S(x) ((x) ? (x) : "(null)")

static DWORD now(void) { return timeGetTime(); }

/* Microseconds between two performance counter readings. */
static LARGE_INTEGER qpf;
static long us_between(LARGE_INTEGER a, LARGE_INTEGER b)
{
    DWORD d = b.LowPart - a.LowPart;
    if (b.HighPart - a.HighPart > 1 || (d & 0x80000000))
        return -1;
    return MulDiv((int)d, 1000000, (int)qpf.LowPart);
}

/* The machine's own name and address, found in section 2. */
static char own_name[256];
static u_long own_addr;     /* network order */
static u_long sub_bcast;    /* own address | 0.0.0.255 (SLiRP's /24) */
static u_long dead_addr;    /* own subnet .77, no host there */

static char ipbuf[8][64];
static int ipn;
static const char *ip(u_long a)
{
    char *b = ipbuf[ipn++ & 7];
    unsigned char *c = (unsigned char *)&a;
    if (a == own_addr && a)
        wsprintfA(b, "own");
    else if (a == sub_bcast && a)
        wsprintfA(b, "subnet-bcast");
    else if (a == dead_addr && a)
        wsprintfA(b, "dead(.77)");
    else
        wsprintfA(b, "%d.%d.%d.%d", c[0], c[1], c[2], c[3]);
    return b;
}

static const char *nm(const char *s)
{
    if (!s)
        return "(null)";
    if (own_name[0] && !lstrcmpiA(s, own_name))
        return lstrcmpA(s, own_name) ? "<own name, other case>" : "<own name>";
    return s;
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

static int bindp(SOCKET s, u_long addr, u_short port)
{
    struct sockaddr_in a = sa(addr, port);
    return T(bind(s, (struct sockaddr *)&a, sizeof a));
}

static u_short localport(SOCKET s)
{
    struct sockaddr_in a;
    int n = sizeof a;
    memset(&a, 0, sizeof a);
    if (getsockname(s, (struct sockaddr *)&a, &n))
        return 0;
    return ntohs(a.sin_port);
}

static int sendto_(SOCKET s, const char *b, int n, int fl, u_long addr, u_short port)
{
    struct sockaddr_in a = sa(addr, port);
    return T(sendto(s, b, n, fl, (struct sockaddr *)&a, sizeof a));
}

/* 1 if s is readable within ms milliseconds. */
static int readable(SOCKET s, int ms)
{
    fd_set r;
    struct timeval tv;
    FD_ZERO(&r);
    FD_SET(s, &r);
    tv.tv_sec = ms / 1000;
    tv.tv_usec = (ms % 1000) * 1000;
    return select(0, &r, 0, 0, &tv) > 0;
}

static char rbuf[70000], sbuf[70000];

/* Receives one datagram if one comes within ms, and logs it. */
static void recv_log(const char *label, SOCKET s, int ms, u_short sender_port)
{
    struct sockaddr_in f;
    int fl = sizeof f, n;
    if (!readable(s, ms)) {
        P("%s: nothing within %d ms", label, ms);
        return;
    }
    memset(&f, 0, sizeof f);
    n = T(recvfrom(s, rbuf, sizeof rbuf, 0, (struct sockaddr *)&f, &fl));
    if (n == SOCKET_ERROR) {
        P("%s: recvfrom ret -1 err %d", label, ev);
        return;
    }
    P("%s: got %d bytes from %s port %s (fromlen %d)", label, n, ip(f.sin_addr.s_addr),
      !sender_port ? (f.sin_port ? "nonzero" : "0")
                   : (ntohs(f.sin_port) == sender_port ? "=sender's" : "other"),
      fl);
}

static int drain(SOCKET s)
{
    int k = 0;
    while (readable(s, 100) && recv(s, rbuf, sizeof rbuf, 0) != SOCKET_ERROR)
        k++;
    return k;
}

static void fill(char *b, int n, int seed)
{
    int i;
    for (i = 0; i < n; i++)
        b[i] = (char)(seed + i * 7);
}

/* ---- 1: WSAStartup ---- */

static void show_wsadata(const char *label, WSADATA *d)
{
    P("%s: wVersion %04X wHighVersion %04X", label, d->wVersion, d->wHighVersion);
    P("%s: szDescription \"%s\"", label, d->szDescription);
    P("%s: szSystemStatus \"%s\"", label, d->szSystemStatus);
    P("%s: iMaxSockets %u iMaxUdpDg %u lpVendorInfo %s", label, d->iMaxSockets,
      d->iMaxUdpDg, d->lpVendorInfo ? "nonnull" : "null");
}

typedef int(WINAPI *startup_t)(WORD, WSADATA *);
typedef int(WINAPI *cleanup_t)(void);
typedef int(WINAPI *lasterr_t)(void);

static void t1(void)
{
    WSADATA d;
    HMODULE ws2;
    static const WORD vers[] = {0x0101, 0x0202, 0x0002, 0x0001, 0x0303};
    int i;
    for (i = 0; i < 5; i++) {
        char l[64];
        memset(&d, 0xCC, sizeof d);
        d.szDescription[0] = d.szSystemStatus[0] = 0;
        wsprintfA(l, "1 wsock32 WSAStartup(%04X)", vers[i]);
        T(WSAStartup(vers[i], &d));
        R(l);
        if (rv == 0) {
            show_wsadata(l, &d);
            T(WSACleanup());
            R("1 wsock32 WSACleanup");
        }
    }
    ws2 = LoadLibraryA("WS2_32.DLL");
    P("1 LoadLibrary WS2_32: %s", ws2 ? "ok" : "failed");
    if (ws2) {
        startup_t st = (startup_t)GetProcAddress(ws2, "WSAStartup");
        cleanup_t cl = (cleanup_t)GetProcAddress(ws2, "WSACleanup");
        P("1 WS2_32 WSAStartup in WSOCK32 is the same function: %s",
          (FARPROC)st == GetProcAddress(GetModuleHandleA("WSOCK32.DLL"), "WSAStartup") ? "yes"
                                                                                       : "no");
        for (i = 0; st && cl && i < 2; i++) {
            char l[64];
            int r;
            WORD v = i ? 0x0202 : 0x0101;
            memset(&d, 0xCC, sizeof d);
            d.szDescription[0] = d.szSystemStatus[0] = 0;
            wsprintfA(l, "1 WS2_32 WSAStartup(%04X)", v);
            r = st(v, &d);
            /* WSAStartup returns its error; WSAGetLastError isn't
               meaningful before it succeeds. */
            P("%s: ret %d", l, r);
            if (r == 0) {
                show_wsadata(l, &d);
                P("1 WS2_32 WSACleanup: ret %d", cl());
            }
        }
    }
}

/* ---- 2: host names ---- */

static void show_host(const char *label, struct hostent *h)
{
    int i;
    if (!h) {
        P("%s: NULL err %d", label, ev);
        return;
    }
    P("%s: h_name \"%s\" h_addrtype %d h_length %d", label, nm(h->h_name), h->h_addrtype,
      h->h_length);
    for (i = 0; h->h_aliases && h->h_aliases[i] && i < 8; i++)
        P("%s: alias \"%s\"", label, nm(h->h_aliases[i]));
    for (i = 0; h->h_addr_list && h->h_addr_list[i] && i < 8; i++)
        P("%s: addr %s", label, ip(*(u_long *)h->h_addr_list[i]));
    P("%s: %d addresses", label, i);
}

static int count(char **l)
{
    int i = 0;
    while (l && l[i])
        i++;
    return i;
}

static void t2(void)
{
    struct hostent *h;
    char buf[256];
    int i;
    static const char *names[] = {"", "localhost", "127.0.0.1", "LOCALHOST"};
    memset(buf, 0, sizeof buf);
    T(gethostname(buf, sizeof buf));
    lstrcpyA(own_name, buf);
    P("2 gethostname: ret %d err %d len %d", rv, ev, lstrlenA(buf));
    T(gethostname(buf, 3));
    R("2 gethostname(len 3)");
    h = (struct hostent *)T(gethostbyname(own_name));
    if (h) {
        for (i = 0; h->h_addr_list[i]; i++) {
            u_long a = *(u_long *)h->h_addr_list[i];
            if (!own_addr && a && a != htonl(INADDR_LOOPBACK))
                own_addr = a;
        }
    }
    if (own_addr) {
        sub_bcast = own_addr | htonl(0xFF);
        dead_addr = (own_addr & htonl(0xFFFFFF00)) | htonl(77);
    }
    P("2 own address: %s", own_addr ? "found" : "none");
    {
        unsigned char *c = (unsigned char *)&own_addr;
        P("2 own address is %d.%d.%d.%d", c[0], c[1], c[2], c[3]);
    }
    h = (struct hostent *)T(gethostbyname(own_name));
    show_host("2 gethostbyname(own)", h);
    if (h)
        P("2 gethostbyname(own): aliases %d", count(h->h_aliases));
    for (i = 0; i < 4; i++) {
        char l[80];
        wsprintfA(l, "2 gethostbyname(\"%s\")", names[i]);
        h = (struct hostent *)T(gethostbyname(names[i]));
        show_host(l, h);
        if (h)
            P("%s: aliases %d", l, count(h->h_aliases));
    }
    {
        u_long a = htonl(INADDR_LOOPBACK);
        h = (struct hostent *)T(gethostbyaddr((char *)&a, 4, AF_INET));
        show_host("2 gethostbyaddr(127.0.0.1)", h);
        h = (struct hostent *)T(gethostbyaddr((char *)&own_addr, 4, AF_INET));
        show_host("2 gethostbyaddr(own)", h);
    }
    P("2 inet_addr(\"255.255.255.255\") %08X inet_addr(\"x\") %08X inet_addr(\"\") %08X",
      inet_addr("255.255.255.255"), inet_addr("x"), inet_addr(""));
}

/* ---- 3: per-thread result buffers ---- */

static void t3(void)
{
    struct hostent *hp;
    struct servent *sp;
    struct protoent *pp;
    char *ntoa;
    char name[256];
    int len;
    u_long a0;
    struct in_addr in;

    hp = gethostbyname("localhost");
    if (!hp) {
        P("3 gethostbyname(localhost) failed");
        return;
    }
    lstrcpyA(name, hp->h_name);
    len = hp->h_length;
    a0 = *(u_long *)hp->h_addr_list[0];
    sp = getservbyname("echo", "udp");
    pp = getprotobyname("udp");
    P("3 host then serv then proto: sp %s pp %s", sp ? "ok" : "NULL", pp ? "ok" : "NULL");
    P("3 after: hp h_name same %s, h_length same %s, addr same %s",
      lstrcmpA(hp->h_name ? hp->h_name : "", name) ? "no" : "yes",
      hp->h_length == len ? "yes" : "no",
      (hp->h_addr_list && hp->h_addr_list[0] && *(u_long *)hp->h_addr_list[0] == a0) ? "yes"
                                                                                    : "no");
    P("3 hp==sp %d hp==pp %d sp==pp %d", (void *)hp == (void *)sp, (void *)hp == (void *)pp,
      (void *)sp == (void *)pp);
    if (sp)
        P("3 sp s_name \"%s\" port %d proto \"%s\"", S(sp->s_name), ntohs(sp->s_port),
          S(sp->s_proto));
    if (pp)
        P("3 pp p_name \"%s\" p_proto %d", S(pp->p_name), pp->p_proto);

    /* Reverse: service first, then host. */
    sp = getservbyname("echo", "udp");
    if (sp) {
        char sname[64];
        int sport = sp->s_port;
        lstrcpynA(sname, sp->s_name, 64);
        hp = gethostbyname("localhost");
        P("3 serv then host: sp s_name same %s, port same %s, sp==hp %d",
          lstrcmpA(sp->s_name ? sp->s_name : "", sname) ? "no" : "yes",
          sp->s_port == sport ? "yes" : "no", (void *)sp == (void *)hp);
        P("3 serv then host: sp s_name now \"%s\" port %d", S(sp->s_name), ntohs(sp->s_port));
    }
    pp = getprotobyname("udp");
    if (pp) {
        int proto = pp->p_proto;
        sp = getservbyname("echo", "udp");
        P("3 proto then serv: pp p_name now \"%s\" p_proto same %s, pp==sp %d", S(pp->p_name),
          pp->p_proto == proto ? "yes" : "no", (void *)pp == (void *)sp);
    }
    pp = getprotobyname("udp");
    if (pp) {
        int proto = pp->p_proto;
        hp = gethostbyname("localhost");
        P("3 proto then host: pp p_name now \"%s\" p_proto same %s, pp==hp %d", S(pp->p_name),
          pp->p_proto == proto ? "yes" : "no", (void *)pp == (void *)hp);
    }
    /* inet_ntoa's buffer. */
    hp = gethostbyname("localhost");
    sp = getservbyname("echo", "udp");
    pp = getprotobyname("udp");
    in.s_addr = htonl(0x01020304);
    ntoa = inet_ntoa(in);
    P("3 inet_ntoa(1.2.3.4) \"%s\": ==hp %d ==sp %d ==pp %d ==hp->h_name %d", S(ntoa),
      (void *)ntoa == (void *)hp, (void *)ntoa == (void *)sp, (void *)ntoa == (void *)pp,
      hp && ntoa == hp->h_name);
    if (hp)
        P("3 after inet_ntoa: hp h_name \"%s\"", nm(hp->h_name));
    if (sp)
        P("3 after inet_ntoa: sp s_name \"%s\"", S(sp->s_name));
    {
        char *n2;
        in.s_addr = htonl(0x05060708);
        n2 = inet_ntoa(in);
        P("3 second inet_ntoa(5.6.7.8) \"%s\": same buffer %d, first now \"%s\"", S(n2),
          n2 == ntoa, S(ntoa));
    }
    hp = gethostbyname("localhost");
    P("3 inet_ntoa buffer after gethostbyname: \"%s\"", S(ntoa));
}

/* ---- 4: protocols and services ---- */

static void show_proto(const char *label, struct protoent *p)
{
    char al[256];
    int i;
    if (!p) {
        P("%s: NULL err %d", label, ev);
        return;
    }
    al[0] = 0;
    for (i = 0; p->p_aliases && p->p_aliases[i] && i < 8; i++) {
        lstrcatA(al, " ");
        lstrcatA(al, p->p_aliases[i]);
    }
    P("%s: p_name \"%s\" aliases [%s ] p_proto %d", label, S(p->p_name), al, p->p_proto);
}

static void show_serv(const char *label, struct servent *s)
{
    char al[256];
    int i;
    if (!s) {
        P("%s: NULL err %d", label, ev);
        return;
    }
    al[0] = 0;
    for (i = 0; s->s_aliases && s->s_aliases[i] && i < 8; i++) {
        lstrcatA(al, " ");
        lstrcatA(al, s->s_aliases[i]);
    }
    P("%s: s_name \"%s\" aliases [%s ] port %d proto \"%s\"", label, S(s->s_name), al,
      ntohs(s->s_port), S(s->s_proto));
}

static void t4(void)
{
    static const char *pn[] = {"ip", "icmp", "ggp", "tcp", "egp", "pup", "udp",
                               "hmp", "xns-idp", "rdp", "rvd", "raw", "UDP", "nope"};
    static const int pnum[] = {0, 1, 3, 6, 8, 12, 17, 20, 22, 27, 66, 255, 99};
    static const char *sn[] = {"echo", "domain", "tftp", "http", "ftp", "ECHO"};
    static const char *sp[] = {"udp", "tcp", 0, "UDP"};
    int i, j;
    char l[80];
    for (i = 0; i < 14; i++) {
        struct protoent *p;
        wsprintfA(l, "4 getprotobyname(\"%s\")", pn[i]);
        p = (struct protoent *)T(getprotobyname(pn[i]));
        show_proto(l, p);
    }
    for (i = 0; i < 13; i++) {
        struct protoent *p;
        wsprintfA(l, "4 getprotobynumber(%d)", pnum[i]);
        p = (struct protoent *)T(getprotobynumber(pnum[i]));
        show_proto(l, p);
    }
    for (i = 0; i < 6; i++)
        for (j = 0; j < 4; j++) {
            struct servent *s;
            wsprintfA(l, "4 getservbyname(\"%s\",%s%s%s)", sn[i], sp[j] ? "\"" : "",
                      sp[j] ? sp[j] : "NULL", sp[j] ? "\"" : "");
            s = (struct servent *)T(getservbyname(sn[i], sp[j]));
            show_serv(l, s);
        }
    show_serv("4 getservbyport(7,\"udp\")",
              (struct servent *)T(getservbyport(htons(7), "udp")));
    show_serv("4 getservbyport(7,\"tcp\")",
              (struct servent *)T(getservbyport(htons(7), "tcp")));
    show_serv("4 getservbyport(53,NULL)", (struct servent *)T(getservbyport(htons(53), 0)));
    show_serv("4 getservbyport(69,\"udp\")",
              (struct servent *)T(getservbyport(htons(69), "udp")));
    show_serv("4 getservbyport(7,NULL) unswapped",
              (struct servent *)T(getservbyport(7, 0)));
}

/* ---- windows for the async calls ---- */

#define WM_ASYNC (WM_USER + 1)
#define WM_SOCK (WM_USER + 2)

static struct {
    UINT msg;
    WPARAM w;
    LPARAM l;
    DWORD t;
} got[64];
static int ngot;

static LRESULT CALLBACK wproc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_ASYNC || m == WM_SOCK) {
        if (ngot < 64) {
            got[ngot].msg = m;
            got[ngot].w = w;
            got[ngot].l = l;
            got[ngot].t = now();
            ngot++;
        }
        return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

static HWND make_window(void)
{
    WNDCLASSA wc;
    static int reg;
    if (!reg) {
        memset(&wc, 0, sizeof wc);
        wc.lpfnWndProc = wproc;
        wc.hInstance = GetModuleHandleA(0);
        wc.lpszClassName = "wsudp";
        RegisterClassA(&wc);
        reg = 1;
    }
    return CreateWindowA("wsudp", "wsudp", WS_OVERLAPPED, 0, 0, 10, 10, 0, 0,
                         GetModuleHandleA(0), 0);
}

static void pump(int ms)
{
    DWORD end = now() + ms;
    MSG m;
    for (;;) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        if ((int)(end - now()) <= 0)
            break;
        MsgWaitForMultipleObjects(0, 0, FALSE, 20, QS_ALLINPUT);
    }
}

/* ---- 5: WSACancelAsyncRequest ---- */

static char abuf1[MAXGETHOSTSTRUCT], abuf2[MAXGETHOSTSTRUCT];

static void t5(void)
{
    HWND w = make_window();
    HANDLE h1, h2;
    DWORD t;
    int i;
    P("5 window: %s", w ? "ok" : "failed");
    ngot = 0;
    h1 = (HANDLE)T(WSAAsyncGetHostByName(w, WM_ASYNC, "localhost", abuf1, sizeof abuf1));
    P("5 WSAAsyncGetHostByName #1: handle %s err %d", h1 ? "nonzero" : "0", ev);
    T(WSACancelAsyncRequest(h1));
    R("5 cancel #1 at once");
    t = now();
    pump(2000);
    P("5 after 2 s of messages: %d async messages", ngot);
    for (i = 0; i < ngot; i++)
        P("5   msg: wParam==#1 %d, error %d, buflen %d, %u ms", got[i].w == (WPARAM)h1,
          WSAGETASYNCERROR(got[i].l), WSAGETASYNCBUFLEN(got[i].l), got[i].t - t);
    T(WSACancelAsyncRequest(h1));
    R("5 cancel #1 again");

    ngot = 0;
    t = now();
    h2 = (HANDLE)T(WSAAsyncGetHostByName(w, WM_ASYNC, "localhost", abuf2, sizeof abuf2));
    P("5 WSAAsyncGetHostByName #2: handle %s err %d, ==#1 %d", h2 ? "nonzero" : "0", ev,
      h2 == h1);
    while (!ngot && now() - t < 5000)
        pump(20);
    for (i = 0; i < ngot; i++)
        P("5   msg: wParam==#2 %d ==#1 %d, error %d, buflen %d, after %u ms",
          got[i].w == (WPARAM)h2, got[i].w == (WPARAM)h1, WSAGETASYNCERROR(got[i].l),
          WSAGETASYNCBUFLEN(got[i].l), got[i].t - t);
    if (ngot) {
        struct hostent *he = (struct hostent *)abuf2;
        P("5 #2 result: h_name \"%s\" h_length %d", nm(he->h_name), he->h_length);
    } else
        P("5 #2: no message within 5 s");
    T(WSACancelAsyncRequest(h2));
    R("5 cancel #2 after its message");
    T(WSACancelAsyncRequest(0));
    R("5 cancel 0");
    T(WSACancelAsyncRequest((HANDLE)0x1234));
    R("5 cancel 0x1234");

    /* A service lookup, cancelled before the pump. */
    ngot = 0;
    h1 = (HANDLE)T(WSAAsyncGetServByName(w, WM_ASYNC, "echo", "udp", abuf1, sizeof abuf1));
    P("5 WSAAsyncGetServByName: handle %s err %d", h1 ? "nonzero" : "0", ev);
    T(WSACancelAsyncRequest(h1));
    R("5 cancel servbyname at once");
    pump(1000);
    P("5 servbyname after cancel: %d messages", ngot);
    /* A too-small buffer. */
    ngot = 0;
    t = now();
    h1 = (HANDLE)T(WSAAsyncGetHostByName(w, WM_ASYNC, "localhost", abuf1, 8));
    P("5 WSAAsyncGetHostByName buflen 8: handle %s err %d", h1 ? "nonzero" : "0", ev);
    while (!ngot && now() - t < 5000)
        pump(20);
    for (i = 0; i < ngot; i++)
        P("5   msg: wParam==handle %d, error %d, buflen %d", got[i].w == (WPARAM)h1,
          WSAGETASYNCERROR(got[i].l), WSAGETASYNCBUFLEN(got[i].l));
    DestroyWindow(w);
}

/* ---- 6: binding ---- */

static void show_name(const char *label, SOCKET s, int peer)
{
    struct sockaddr_in a;
    int n = sizeof a;
    memset(&a, 0xEE, sizeof a);
    if (peer)
        T(getpeername(s, (struct sockaddr *)&a, &n));
    else
        T(getsockname(s, (struct sockaddr *)&a, &n));
    if (rv)
        P("%s: ret %d err %d namelen %d", label, rv, ev, n);
    else
        P("%s: ret 0 family %d addr %s port %s namelen %d", label, a.sin_family,
          ip(a.sin_addr.s_addr), a.sin_port ? "nonzero" : "0", n);
}

#define BASE(n) ((u_short)(31000 + (n) * 20))

static void t6(void)
{
    SOCKET s, s2, a, b;
    u_short p;
    int one = 1, i;
    s = T(socket(AF_INET, SOCK_DGRAM, 0));
    P("6 socket(AF_INET,SOCK_DGRAM,0): %s err %d", s == INVALID_SOCKET ? "INVALID" : "ok", ev);
    a = T(socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP));
    P("6 socket(...,IPPROTO_UDP): %s err %d", a == INVALID_SOCKET ? "INVALID" : "ok", ev);
    closesocket(a);
    a = T(socket(AF_INET, SOCK_DGRAM, IPPROTO_TCP));
    P("6 socket(SOCK_DGRAM,IPPROTO_TCP): %s err %d", a == INVALID_SOCKET ? "INVALID" : "ok", ev);
    if (a != INVALID_SOCKET)
        closesocket(a);
    a = T(socket(AF_INET, SOCK_RAW, IPPROTO_ICMP));
    P("6 socket(SOCK_RAW,IPPROTO_ICMP): %s err %d", a == INVALID_SOCKET ? "INVALID" : "ok", ev);
    if (a != INVALID_SOCKET)
        closesocket(a);
    show_name("6 getsockname before bind", s, 0);
    show_name("6 getpeername before bind", s, 1);
    bindp(s, INADDR_ANY, 0);
    R("6 bind 0.0.0.0:0");
    show_name("6 getsockname after bind", s, 0);
    show_name("6 getpeername unconnected", s, 1);
    bindp(s, INADDR_ANY, 0);
    R("6 bind again 0.0.0.0:0");
    bindp(s, INADDR_ANY, BASE(6));
    R("6 bind again 0.0.0.0:fixed");
    {
        struct sockaddr_in x = sa(INADDR_ANY, 0);
        T(bind(s, (struct sockaddr *)&x, 8));
        R("6 bind again, namelen 8");
    }
    p = localport(s);
    s2 = udp();
    bindp(s2, INADDR_ANY, p);
    R("6 second socket, same port, no SO_REUSEADDR");
    closesocket(s2);
    s2 = udp();
    bindp(s2, htonl(INADDR_LOOPBACK), p);
    R("6 second socket, 127.0.0.1 on a port bound to 0.0.0.0");
    closesocket(s2);
    s2 = udp();
    T(setsockopt(s2, SOL_SOCKET, SO_REUSEADDR, (char *)&one, 4));
    R("6 setsockopt SO_REUSEADDR on second only");
    bindp(s2, INADDR_ANY, p);
    R("6 second socket with SO_REUSEADDR, first without");
    closesocket(s2);

    a = udp();
    b = udp();
    T(setsockopt(a, SOL_SOCKET, SO_REUSEADDR, (char *)&one, 4));
    T(setsockopt(b, SOL_SOCKET, SO_REUSEADDR, (char *)&one, 4));
    bindp(a, INADDR_ANY, BASE(6) + 1);
    R("6 SO_REUSEADDR on both: first bind fixed port");
    bindp(b, INADDR_ANY, BASE(6) + 1);
    R("6 SO_REUSEADDR on both: second bind same port");
    if (rv == 0) {
        /* Which of the two gets a datagram sent to that port? */
        SOCKET c = udp();
        int ga, gb;
        bindp(c, INADDR_ANY, 0);
        for (i = 0; i < 3; i++)
            sendto_(c, "reuse", 5, 0, htonl(INADDR_LOOPBACK), BASE(6) + 1);
        Sleep(300);
        ga = drain(a);
        gb = drain(b);
        P("6 3 datagrams to the shared port: first socket got %d, second %d", ga, gb);
        closesocket(c);
    }
    closesocket(a);
    closesocket(b);

    a = udp();
    bindp(a, htonl(INADDR_LOOPBACK), 0);
    R("6 bind 127.0.0.1:0");
    show_name("6 getsockname 127.0.0.1:0", a, 0);
    closesocket(a);
    a = udp();
    bindp(a, own_addr, 0);
    R("6 bind own:0");
    show_name("6 getsockname own:0", a, 0);
    closesocket(a);
    a = udp();
    bindp(a, dead_addr, 0);
    R("6 bind dead(.77):0");
    closesocket(a);
    a = udp();
    bindp(a, sub_bcast, 0);
    R("6 bind subnet-bcast:0");
    closesocket(a);
    a = udp();
    bindp(a, htonl(0x7F000002), 0);
    R("6 bind 127.0.0.2:0");
    closesocket(a);
    a = udp();
    {
        struct sockaddr_in x = sa(INADDR_ANY, 0);
        x.sin_family = 0;
        T(bind(a, (struct sockaddr *)&x, sizeof x));
        R("6 bind family 0");
        x.sin_family = AF_INET;
        T(bind(a, (struct sockaddr *)&x, 15));
        R("6 bind namelen 15");
        T(bind(a, (struct sockaddr *)&x, 16));
        R("6 bind namelen 16 after that");
    }
    closesocket(a);
    closesocket(s);
}

/* ---- 7: socket options ---- */

struct opt {
    int level, name;
    const char *label;
    int setval;
};
static const struct opt opts[] = {
    {SOL_SOCKET, 0x0001, "SO_DEBUG", 1},
    {SOL_SOCKET, 0x0002, "SO_ACCEPTCONN", 1},
    {SOL_SOCKET, 0x0004, "SO_REUSEADDR", 1},
    {SOL_SOCKET, 0x0008, "SO_KEEPALIVE", 1},
    {SOL_SOCKET, 0x0010, "SO_DONTROUTE", 1},
    {SOL_SOCKET, 0x0020, "SO_BROADCAST", 1},
    {SOL_SOCKET, 0x0040, "SO_USELOOPBACK", 1},
    {SOL_SOCKET, 0x0080, "SO_LINGER", -1},
    {SOL_SOCKET, (int)0xFFFFFF7F, "SO_DONTLINGER", 1},
    {SOL_SOCKET, 0x0100, "SO_OOBINLINE", 1},
    {SOL_SOCKET, 0x1001, "SO_SNDBUF", 16384},
    {SOL_SOCKET, 0x1002, "SO_RCVBUF", 16384},
    {SOL_SOCKET, 0x1003, "SO_SNDLOWAT", 100},
    {SOL_SOCKET, 0x1004, "SO_RCVLOWAT", 100},
    {SOL_SOCKET, 0x1005, "SO_SNDTIMEO", 1000},
    {SOL_SOCKET, 0x1006, "SO_RCVTIMEO", 1000},
    {SOL_SOCKET, 0x1007, "SO_ERROR", 1},
    {SOL_SOCKET, 0x1008, "SO_TYPE", 1},
    {SOL_SOCKET, 0x7777, "unknown 0x7777", 1},
    {IPPROTO_TCP, 0x0001, "TCP_NODELAY", 1},
    {IPPROTO_IP, W1_IP_TTL, "IP_TTL(7)", 33},
    {IPPROTO_IP, W1_IP_MULTICAST_TTL, "IP_MULTICAST_TTL(3)", 5},
    {IPPROTO_IP, W1_IP_MULTICAST_LOOP, "IP_MULTICAST_LOOP(4)", 0},
    {0x1234, 0x0020, "level 0x1234 SO_BROADCAST", 1},
};
#define NOPTS (sizeof opts / sizeof opts[0])

static void getopt_log(const char *pass, SOCKET s, const struct opt *o)
{
    char v[16];
    int n = 4;
    memset(v, 0xAA, sizeof v);
    T(getsockopt(s, o->level, o->name, v, &n));
    if (o->name == 0x0080 && o->level == SOL_SOCKET)
        P("7 %s getsockopt %s: ret %d err %d optlen %d onoff %d linger %d (bytes %08X)", pass,
          o->label, rv, ev, n, ((struct linger *)v)->l_onoff, ((struct linger *)v)->l_linger,
          *(DWORD *)v);
    else
        P("7 %s getsockopt %s: ret %d err %d optlen %d value %08X", pass, o->label, rv, ev, n,
          *(DWORD *)v);
}

typedef SOCKET(WINAPI *socket_t)(int, int, int);
typedef int(WINAPI *getsockopt_t)(SOCKET, int, int, char *, int *);
typedef int(WINAPI *closesocket_t)(SOCKET);

static void t7(void)
{
    SOCKET s = udp();
    unsigned i;
    bindp(s, INADDR_ANY, 0);
    for (i = 0; i < NOPTS; i++)
        getopt_log("default", s, &opts[i]);
    for (i = 0; i < NOPTS; i++) {
        char l[80];
        wsprintfA(l, "7 setsockopt %s=%d", opts[i].label, opts[i].setval);
        if (opts[i].setval == -1) {
            struct linger lg;
            lg.l_onoff = 1;
            lg.l_linger = 5;
            T(setsockopt(s, opts[i].level, opts[i].name, (char *)&lg, sizeof lg));
            P("7 setsockopt SO_LINGER {1,5}: ret %d err %d", rv, ev);
        } else {
            int v = opts[i].setval;
            T(setsockopt(s, opts[i].level, opts[i].name, (char *)&v, 4));
            R(l);
        }
    }
    for (i = 0; i < NOPTS; i++)
        getopt_log("after set", s, &opts[i]);
    {
        int v = 1;
        SOCKET b = udp();
        T(setsockopt(b, SOL_SOCKET, SO_BROADCAST, (char *)&v, 0));
        R("7 setsockopt SO_BROADCAST optlen 0");
        getopt_log("after optlen 0", b, &opts[5]);
        T(setsockopt(b, SOL_SOCKET, SO_BROADCAST, (char *)&v, 2));
        R("7 setsockopt SO_BROADCAST optlen 2");
        getopt_log("after optlen 2", b, &opts[5]);
        v = 0x10000;
        T(setsockopt(b, SOL_SOCKET, SO_BROADCAST, (char *)&v, 4));
        R("7 setsockopt SO_BROADCAST value 0x10000");
        getopt_log("after 0x10000", b, &opts[5]);
        T(setsockopt(b, SOL_SOCKET, SO_BROADCAST, 0, 4));
        R("7 setsockopt SO_BROADCAST NULL optval");
        v = 0;
        {
            int n = 2;
            char c[4];
            memset(c, 0xAA, 4);
            T(getsockopt(b, SOL_SOCKET, SO_BROADCAST, c, &n));
            P("7 getsockopt SO_BROADCAST optlen 2: ret %d err %d optlen %d bytes %08X", rv, ev,
              n, *(DWORD *)c);
            n = 8;
            T(getsockopt(b, SOL_SOCKET, SO_RCVBUF, c, &n));
            P("7 getsockopt SO_RCVBUF optlen 8: ret %d err %d optlen %d", rv, ev, n);
        }
        v = 0;
        T(setsockopt(b, SOL_SOCKET, SO_RCVBUF, (char *)&v, 4));
        R("7 setsockopt SO_RCVBUF=0");
        getopt_log("after RCVBUF 0", b, &opts[11]);
        v = 1000000;
        T(setsockopt(b, SOL_SOCKET, SO_RCVBUF, (char *)&v, 4));
        R("7 setsockopt SO_RCVBUF=1000000");
        getopt_log("after RCVBUF 1000000", b, &opts[11]);
        closesocket(b);
    }
    closesocket(s);
    /* An unbound socket's defaults. */
    s = udp();
    getopt_log("unbound", s, &opts[10]);
    getopt_log("unbound", s, &opts[11]);
    getopt_log("unbound", s, &opts[17]);
    closesocket(s);
    {
        HMODULE ws2 = LoadLibraryA("WS2_32.DLL");
        startup_t st = ws2 ? (startup_t)GetProcAddress(ws2, "WSAStartup") : 0;
        cleanup_t cl = ws2 ? (cleanup_t)GetProcAddress(ws2, "WSACleanup") : 0;
        socket_t so = ws2 ? (socket_t)GetProcAddress(ws2, "socket") : 0;
        getsockopt_t go = ws2 ? (getsockopt_t)GetProcAddress(ws2, "getsockopt") : 0;
        closesocket_t cs = ws2 ? (closesocket_t)GetProcAddress(ws2, "closesocket") : 0;
        lasterr_t le = ws2 ? (lasterr_t)GetProcAddress(ws2, "WSAGetLastError") : 0;
        WSADATA d;
        if (st && cl && so && go && cs && le && st(0x0202, &d) == 0) {
            SOCKET w = so(AF_INET, SOCK_DGRAM, 0);
            static char pi[1024];
            int n, r, v;
            n = 4;
            v = 0x55555555;
            r = go(w, SOL_SOCKET, W2_SO_MAX_MSG_SIZE, (char *)&v, &n);
            P("7 WS2_32 getsockopt SO_MAX_MSG_SIZE: ret %d err %d optlen %d value %u", r,
              r ? le() : 0, n, v);
            n = sizeof pi;
            memset(pi, 0, sizeof pi);
            r = go(w, SOL_SOCKET, W2_SO_PROTOCOL_INFOA, pi, &n);
            P("7 WS2_32 getsockopt SO_PROTOCOL_INFOA: ret %d err %d optlen %d", r, r ? le() : 0,
              n);
            if (r == 0) {
                DWORD *dw = (DWORD *)pi;
                /* WSAPROTOCOL_INFOA: dwServiceFlags1..4, dwProviderFlags,
                   GUID (16), dwCatalogEntryId, ProtocolChain (32),
                   iVersion, iAddressFamily, iMaxSockAddr, iMinSockAddr,
                   iSocketType, iProtocol, iProtocolMaxOffset,
                   iNetworkByteOrder, iSecurityScheme, dwMessageSize,
                   dwProviderReserved, szProtocol[256]. */
                int *iv = (int *)(pi + 4 * 5 + 16 + 4 + 32);
                P("7 WS2_32 protocol info: dwServiceFlags1 %08X dwProviderFlags %08X", dw[0],
                  dw[4]);
                P("7 WS2_32 protocol info: iVersion %d iAddressFamily %d iMaxSockAddr %d "
                  "iMinSockAddr %d iSocketType %d iProtocol %d",
                  iv[0], iv[1], iv[2], iv[3], iv[4], iv[5]);
                P("7 WS2_32 protocol info: iNetworkByteOrder %d dwMessageSize %u szProtocol "
                  "\"%s\"",
                  iv[7], (DWORD)iv[9], (char *)&iv[11]);
            }
            n = 4;
            v = 0x55555555;
            r = go(w, IPPROTO_IP, 4, (char *)&v, &n);
            P("7 WS2_32 getsockopt IPPROTO_IP 4 (ws2 IP_TTL): ret %d err %d optlen %d value "
              "%08X",
              r, r ? le() : 0, n, v);
            n = 4;
            v = 0x55555555;
            r = go(w, SOL_SOCKET, SO_RCVBUF, (char *)&v, &n);
            P("7 WS2_32 getsockopt SO_RCVBUF: ret %d err %d optlen %d value %u", r,
              r ? le() : 0, n, v);
            cs(w);
            cl();
        } else
            P("7 WS2_32: not started");
    }
}

/* ---- 8: ioctlsocket ---- */

static void t8(void)
{
    SOCKET s = udp(), c = udp();
    u_long v;
    int n;
    bindp(s, INADDR_ANY, BASE(8));
    bindp(c, INADDR_ANY, 0);
    v = 1;
    T(ioctlsocket(s, FIONBIO, &v));
    R("8 FIONBIO on");
    v = 0;
    T(ioctlsocket(s, FIONBIO, &v));
    R("8 FIONBIO off");
    v = 0x55555555;
    T(ioctlsocket(s, FIONREAD, &v));
    P("8 FIONREAD empty: ret %d err %d value %u", rv, ev, v);
    fill(sbuf, 600, 1);
    sendto_(c, sbuf, 600, 0, htonl(INADDR_LOOPBACK), BASE(8));
    R("8 sendto 600");
    fill(sbuf, 5, 2);
    sendto_(c, sbuf, 5, 0, htonl(INADDR_LOOPBACK), BASE(8));
    R("8 sendto 5");
    Sleep(300);
    v = 0x55555555;
    T(ioctlsocket(s, FIONREAD, &v));
    P("8 FIONREAD with 600+5 queued: ret %d err %d value %u", rv, ev, v);
    n = T(recv(s, rbuf, sizeof rbuf, 0));
    P("8 recv: %d err %d", n, ev);
    v = 0x55555555;
    T(ioctlsocket(s, FIONREAD, &v));
    P("8 FIONREAD after one recv: ret %d err %d value %u", rv, ev, v);
    n = T(recv(s, rbuf, sizeof rbuf, 0));
    P("8 recv: %d err %d", n, ev);
    v = 0x55555555;
    T(ioctlsocket(s, FIONREAD, &v));
    P("8 FIONREAD after both: ret %d err %d value %u", rv, ev, v);
    /* Order: 5 then 600. */
    sendto_(c, sbuf, 5, 0, htonl(INADDR_LOOPBACK), BASE(8));
    sendto_(c, sbuf, 600, 0, htonl(INADDR_LOOPBACK), BASE(8));
    Sleep(300);
    v = 0x55555555;
    T(ioctlsocket(s, FIONREAD, &v));
    P("8 FIONREAD with 5+600 queued: ret %d err %d value %u", rv, ev, v);
    drain(s);
    v = 0x55555555;
    T(ioctlsocket(s, SIOCATMARK, &v));
    P("8 SIOCATMARK: ret %d err %d value %u", rv, ev, v);
    v = 0x55555555;
    T(ioctlsocket(s, 0x40047863, &v));
    P("8 ioctlsocket unknown 0x40047863: ret %d err %d value %08X", rv, ev, v);
    v = 0x55555555;
    T(ioctlsocket(s, 0x8004667E, &v));
    P("8 ioctlsocket FIONBIO with IOC_OUT bit only (0x8004667E): ret %d err %d", rv, ev);
    {
        SOCKET u = udp();
        v = 0x55555555;
        T(ioctlsocket(u, FIONREAD, &v));
        P("8 FIONREAD on an unbound socket: ret %d err %d value %u", rv, ev, v);
        v = 1;
        T(ioctlsocket(u, FIONBIO, &v));
        R("8 FIONBIO on an unbound socket");
        closesocket(u);
    }
    closesocket(s);
    closesocket(c);
}

/* ---- 9: loopback traffic ---- */

static void t9(void)
{
    SOCKET s = udp(), rA = udp(), rL = udp(), rO = udp(), sL = udp();
    u_short PA = BASE(9), PL = BASE(9) + 1, PO = BASE(9) + 2, sp;
    int n;
    struct sockaddr_in f;
    int fl;
    bindp(s, INADDR_ANY, 0);
    sp = localport(s);
    bindp(rA, INADDR_ANY, PA);
    R("9 bind rA 0.0.0.0:PA");
    bindp(rL, htonl(INADDR_LOOPBACK), PL);
    R("9 bind rL 127.0.0.1:PL");
    bindp(rO, own_addr, PO);
    R("9 bind rO own:PO");
    bindp(sL, htonl(INADDR_LOOPBACK), 0);
    fill(sbuf, 64, 3);

    sendto_(s, sbuf, 64, 0, htonl(INADDR_LOOPBACK), PA);
    R("9 sendto 127.0.0.1:PA");
    recv_log("9   rA", rA, 500, sp);
    sendto_(s, sbuf, 64, 0, own_addr, PA);
    R("9 sendto own:PA");
    recv_log("9   rA", rA, 500, sp);
    sendto_(s, sbuf, 64, 0, htonl(INADDR_LOOPBACK), PL);
    R("9 sendto 127.0.0.1:PL");
    recv_log("9   rL", rL, 500, sp);
    sendto_(s, sbuf, 64, 0, own_addr, PL);
    R("9 sendto own:PL");
    recv_log("9   rL", rL, 500, sp);
    sendto_(s, sbuf, 64, 0, htonl(INADDR_LOOPBACK), PO);
    R("9 sendto 127.0.0.1:PO");
    recv_log("9   rO", rO, 500, sp);
    sendto_(s, sbuf, 64, 0, own_addr, PO);
    R("9 sendto own:PO");
    recv_log("9   rO", rO, 500, sp);
    sendto_(s, sbuf, 64, 0, htonl(0x7F000002), PA);
    R("9 sendto 127.0.0.2:PA");
    recv_log("9   rA", rA, 500, sp);
    sendto_(s, sbuf, 64, 0, INADDR_ANY, PA);
    R("9 sendto 0.0.0.0:PA");
    recv_log("9   rA", rA, 500, sp);
    sendto_(s, sbuf, 64, 0, htonl(INADDR_LOOPBACK), 0);
    R("9 sendto 127.0.0.1:0");
    {
        u_short lp = localport(sL);
        sendto_(sL, sbuf, 64, 0, own_addr, PA);
        R("9 from socket bound 127.0.0.1: sendto own:PA");
        recv_log("9   rA", rA, 500, lp);
        sendto_(sL, sbuf, 64, 0, htonl(INADDR_LOOPBACK), PA);
        R("9 from socket bound 127.0.0.1: sendto 127.0.0.1:PA");
        recv_log("9   rA", rA, 500, lp);
    }
    {
        SOCKET u = udp();
        sendto_(u, sbuf, 64, 0, htonl(INADDR_LOOPBACK), PA);
        R("9 sendto from an unbound socket");
        recv_log("9   rA", rA, 500, 0);
        show_name("9 unbound sender's getsockname after sendto", u, 0);
        closesocket(u);
    }
    drain(rA);

    /* A datagram larger than the buffer. */
    fill(sbuf, 100, 4);
    sendto_(s, sbuf, 100, 0, htonl(INADDR_LOOPBACK), PA);
    sendto_(s, sbuf + 1, 30, 0, htonl(INADDR_LOOPBACK), PA);
    Sleep(200);
    memset(rbuf, 0, 20);
    fl = sizeof f;
    memset(&f, 0, sizeof f);
    n = T(recvfrom(rA, rbuf, 10, 0, (struct sockaddr *)&f, &fl));
    {
        int i, same = 1;
        for (i = 0; i < 10; i++)
            if (rbuf[i] != sbuf[i])
                same = 0;
        P("9 recvfrom 100-byte datagram into 10: ret %d err %d, first 10 bytes match %d, "
          "byte 10 untouched %d, from %s fromlen %d",
          n, ev, same, rbuf[10] == 0, ip(f.sin_addr.s_addr), fl);
    }
    n = readable(rA, 300) ? T(recv(rA, rbuf, sizeof rbuf, 0)) : -2;
    P("9 next recv: %d err %d (30 = the next datagram, so the rest was dropped)", n,
      n == -2 ? 0 : ev);
    drain(rA);

    /* MSG_PEEK. */
    fill(sbuf, 50, 5);
    sendto_(s, sbuf, 50, 0, htonl(INADDR_LOOPBACK), PA);
    Sleep(200);
    n = T(recv(rA, rbuf, sizeof rbuf, MSG_PEEK));
    P("9 recv MSG_PEEK: %d err %d", n, ev);
    n = T(recv(rA, rbuf, 10, MSG_PEEK));
    P("9 recv MSG_PEEK into 10: %d err %d", n, ev);
    {
        u_long v = 0;
        ioctlsocket(rA, FIONREAD, &v);
        P("9 FIONREAD after peeks: %u", v);
    }
    n = T(recv(rA, rbuf, sizeof rbuf, 0));
    P("9 recv after peeks: %d err %d", n, ev);
    P("9 readable after that: %d", readable(rA, 200));

    /* Flags. */
    sendto_(s, sbuf, 20, MSG_OOB, htonl(INADDR_LOOPBACK), PA);
    R("9 sendto MSG_OOB");
    recv_log("9   rA", rA, 300, sp);
    sendto_(s, sbuf, 21, MSG_DONTROUTE, htonl(INADDR_LOOPBACK), PA);
    R("9 sendto MSG_DONTROUTE");
    recv_log("9   rA", rA, 300, sp);
    sendto_(s, sbuf, 22, 0x8, htonl(INADDR_LOOPBACK), PA);
    R("9 sendto flag 0x8");
    recv_log("9   rA", rA, 300, sp);
    sendto_(s, sbuf, 23, 0, htonl(INADDR_LOOPBACK), PA);
    Sleep(200);
    n = T(recv(rA, rbuf, sizeof rbuf, MSG_OOB));
    P("9 recv MSG_OOB with a datagram queued: %d err %d", n, ev);
    n = T(recv(rA, rbuf, sizeof rbuf, MSG_DONTROUTE));
    P("9 recv MSG_DONTROUTE: %d err %d", n, ev);
    n = T(recv(rA, rbuf, sizeof rbuf, 0x8));
    P("9 recv flag 0x8: %d err %d", n, ev);
    drain(rA);

    /* Zero-length datagram. */
    sendto_(s, sbuf, 0, 0, htonl(INADDR_LOOPBACK), PA);
    R("9 sendto 0 bytes");
    Sleep(200);
    {
        u_long v = 0x5555;
        T(ioctlsocket(rA, FIONREAD, &v));
        P("9 FIONREAD after a 0-byte datagram: ret %d value %u", rv, v);
    }
    P("9 readable after a 0-byte datagram: %d", readable(rA, 300));
    recv_log("9   rA", rA, 100, sp);
    sendto_(s, sbuf, 7, 0, htonl(INADDR_LOOPBACK), PA);
    recv_log("9   rA next (7 sent)", rA, 300, sp);
    sendto_(s, 0, 0, 0, htonl(INADDR_LOOPBACK), PA);
    R("9 sendto NULL buffer 0 bytes");
    recv_log("9   rA", rA, 300, sp);
    {
        struct sockaddr_in a = sa(htonl(INADDR_LOOPBACK), PA);
        T(sendto(s, sbuf, 8, 0, (struct sockaddr *)&a, 8));
        R("9 sendto tolen 8");
        T(sendto(s, sbuf, 8, 0, (struct sockaddr *)&a, 17));
        R("9 sendto tolen 17");
        T(sendto(s, sbuf, 8, 0, 0, 0));
        R("9 sendto NULL address");
        a.sin_family = 0;
        T(sendto(s, sbuf, 8, 0, (struct sockaddr *)&a, 16));
        R("9 sendto family 0");
        recv_log("9   rA", rA, 300, sp);
        drain(rA);
        fl = 4;
        sendto_(s, sbuf, 9, 0, htonl(INADDR_LOOPBACK), PA);
        Sleep(200);
        n = T(recvfrom(rA, rbuf, sizeof rbuf, 0, (struct sockaddr *)&f, &fl));
        P("9 recvfrom fromlen 4: %d err %d fromlen %d", n, ev, fl);
        n = readable(rA, 200) ? T(recv(rA, rbuf, sizeof rbuf, 0)) : -2;
        P("9 next recv: %d", n);
        sendto_(s, sbuf, 9, 0, htonl(INADDR_LOOPBACK), PA);
        Sleep(200);
        n = T(recvfrom(rA, rbuf, sizeof rbuf, 0, 0, 0));
        P("9 recvfrom NULL from: %d err %d", n, ev);
    }
    closesocket(s);
    closesocket(rA);
    closesocket(rL);
    closesocket(rO);
    closesocket(sL);
}

/* ---- 10: datagram sizes ---- */

static void t10(void)
{
    static const int sizes[] = {1472, 1473, 2000, 8192, 32768, 65467, 65468, 65507, 65508};
    SOCKET s = udp(), r = udp();
    int i, one = 1, n, k;
    u_short P10 = BASE(10);
    bindp(s, INADDR_ANY, 0);
    bindp(r, INADDR_ANY, P10);
    T(setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
    for (k = 0; k < 2; k++) {
        u_long to = k ? INADDR_BROADCAST : htonl(INADDR_LOOPBACK);
        for (i = 0; i < 9; i++) {
            char l[80];
            fill(sbuf, sizes[i], i);
            wsprintfA(l, "10 sendto %s %d bytes", ip(to), sizes[i]);
            sendto_(s, sbuf, sizes[i], 0, to, P10);
            R(l);
            if (readable(r, 500)) {
                n = T(recv(r, rbuf, sizeof rbuf, 0));
                P("10   received %d err %d, then %d more datagrams", n, ev, drain(r));
            } else
                P("10   nothing received within 500 ms");
        }
    }
    {
        /* Around the receive buffer (SO_RCVBUF), to 127.0.0.1 and to the
           own address, with the default buffer and with 0xFF00. */
        static const int s2[] = {8192, 8193, 9000, 16384, 32768, 65507};
        int pass, j, big = 0xFF00;
        for (pass = 0; pass < 2; pass++) {
            if (pass) {
                T(setsockopt(r, SOL_SOCKET, SO_RCVBUF, (char *)&big, 4));
                R("10 receiver SO_RCVBUF=0xFF00");
            }
            for (j = 0; j < 2; j++)
                for (i = 0; i < 6; i++) {
                    char l[96];
                    u_long to = j ? own_addr : htonl(INADDR_LOOPBACK);
                    fill(sbuf, s2[i], i);
                    wsprintfA(l, "10 %s sendto %s %d bytes", pass ? "rcvbuf FF00" : "rcvbuf default",
                              ip(to), s2[i]);
                    sendto_(s, sbuf, s2[i], 0, to, P10);
                    R(l);
                    if (readable(r, 500)) {
                        n = T(recv(r, rbuf, sizeof rbuf, 0));
                        P("10   received %d err %d, then %d more datagrams", n, ev, drain(r));
                    } else
                        P("10   nothing received within 500 ms");
                }
        }
        big = 8192;
        setsockopt(r, SOL_SOCKET, SO_RCVBUF, (char *)&big, 4);
        {
            static const int s3[] = {65527, 65528, 65535, 65536, 70000};
            for (i = 0; i < 5; i++) {
                char l[64];
                wsprintfA(l, "10 sendto 127.0.0.1 %d bytes", s3[i]);
                sendto_(s, sbuf, s3[i], 0, htonl(INADDR_LOOPBACK), P10);
                R(l);
            }
            drain(r);
        }
    }
    {
        int v = 0, ln = 4, sent = 0, got = 0, bytes = 0;
        u_long fr = 0;
        getsockopt(r, SOL_SOCKET, SO_RCVBUF, (char *)&v, &ln);
        P("10 receiver's SO_RCVBUF %d", v);
        fill(sbuf, 1024, 9);
        for (i = 0; i < 32; i++)
            if (sendto_(s, sbuf, 1024, 0, htonl(INADDR_LOOPBACK), P10) == 1024)
                sent++;
        Sleep(300);
        ioctlsocket(r, FIONREAD, &fr);
        while (readable(r, 200) && (n = recv(r, rbuf, sizeof rbuf, 0)) != SOCKET_ERROR) {
            got++;
            bytes += n;
        }
        P("10 burst of 32 x 1024 over loopback: %d sent, FIONREAD %u, %d received, %d bytes",
          sent, fr, got, bytes);
        sent = got = bytes = 0;
        fill(sbuf, 1400, 9);
        for (i = 0; i < 64; i++)
            if (sendto_(s, sbuf, 1400, 0, htonl(INADDR_LOOPBACK), P10) == 1400)
                sent++;
        Sleep(300);
        ioctlsocket(r, FIONREAD, &fr);
        while (readable(r, 200) && (n = recv(r, rbuf, sizeof rbuf, 0)) != SOCKET_ERROR) {
            got++;
            bytes += n;
        }
        P("10 burst of 64 x 1400 over loopback: %d sent, FIONREAD %u, %d received, %d bytes",
          sent, fr, got, bytes);
        sent = got = bytes = 0;
        for (i = 0; i < 64; i++)
            if (sendto_(s, sbuf, 1400, 0, INADDR_BROADCAST, P10) == 1400)
                sent++;
        Sleep(500);
        ioctlsocket(r, FIONREAD, &fr);
        while (readable(r, 200) && (n = recv(r, rbuf, sizeof rbuf, 0)) != SOCKET_ERROR) {
            got++;
            bytes += n;
        }
        P("10 burst of 64 x 1400 to 255.255.255.255: %d sent, FIONREAD %u, %d received, %d "
          "bytes",
          sent, fr, got, bytes);
        sent = got = bytes = 0;
        fill(sbuf, 8192, 9);
        for (i = 0; i < 16; i++)
            if (sendto_(s, sbuf, 8192, 0, htonl(INADDR_LOOPBACK), P10) == 8192)
                sent++;
        Sleep(300);
        ioctlsocket(r, FIONREAD, &fr);
        while (readable(r, 200) && (n = recv(r, rbuf, sizeof rbuf, 0)) != SOCKET_ERROR) {
            got++;
            bytes += n;
        }
        P("10 burst of 16 x 8192 over loopback: %d sent, FIONREAD %u, %d received, %d bytes",
          sent, fr, got, bytes);
    }
    closesocket(s);
    closesocket(r);
}

/* ---- 11: broadcasts ---- */

static void t11(void)
{
    SOCKET s = udp(), r = udp(), rO = udp(), rL = udp(), nb = udp();
    int one = 1;
    u_short PR = BASE(11), PS = BASE(11) + 1, PO = BASE(11) + 2, PL = BASE(11) + 3;
    bindp(s, INADDR_ANY, PS);
    bindp(r, INADDR_ANY, PR);
    bindp(rO, own_addr, PO);
    bindp(rL, htonl(INADDR_LOOPBACK), PL);
    bindp(nb, INADDR_ANY, 0);
    fill(sbuf, 40, 11);
    T(setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
    R("11 SO_BROADCAST on sender");
    sendto_(s, sbuf, 40, 0, INADDR_BROADCAST, PR);
    R("11 sendto 255.255.255.255:PR");
    recv_log("11   r (0.0.0.0:PR)", r, 1000, PS);
    sendto_(s, sbuf, 40, 0, sub_bcast, PR);
    R("11 sendto subnet-bcast:PR");
    recv_log("11   r (0.0.0.0:PR)", r, 1000, PS);
    sendto_(s, sbuf, 40, 0, INADDR_BROADCAST, PS);
    R("11 sendto 255.255.255.255 to its own port");
    recv_log("11   sender itself", s, 1000, PS);
    sendto_(s, sbuf, 40, 0, sub_bcast, PS);
    R("11 sendto subnet-bcast to its own port");
    recv_log("11   sender itself", s, 1000, PS);
    sendto_(s, sbuf, 40, 0, INADDR_BROADCAST, PO);
    R("11 sendto 255.255.255.255:PO");
    recv_log("11   rO (own:PO)", rO, 1000, PS);
    sendto_(s, sbuf, 40, 0, sub_bcast, PO);
    R("11 sendto subnet-bcast:PO");
    recv_log("11   rO (own:PO)", rO, 1000, PS);
    sendto_(s, sbuf, 40, 0, INADDR_BROADCAST, PL);
    R("11 sendto 255.255.255.255:PL");
    recv_log("11   rL (127.0.0.1:PL)", rL, 1000, PS);
    sendto_(s, sbuf, 40, 0, htonl(0x7FFFFFFF), PR);
    R("11 sendto 127.255.255.255:PR");
    recv_log("11   r", r, 1000, PS);
    sendto_(nb, sbuf, 40, 0, INADDR_BROADCAST, PR);
    R("11 without SO_BROADCAST: sendto 255.255.255.255:PR");
    recv_log("11   r", r, 1000, 0);
    sendto_(nb, sbuf, 40, 0, sub_bcast, PR);
    R("11 without SO_BROADCAST: sendto subnet-bcast:PR");
    recv_log("11   r", r, 1000, 0);
    {
        int zero = 0;
        T(setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&zero, 4));
        R("11 SO_BROADCAST off again");
        sendto_(s, sbuf, 40, 0, INADDR_BROADCAST, PR);
        R("11 after off: sendto 255.255.255.255:PR");
        recv_log("11   r", r, 1000, PS);
    }
    {
        SOCKET u = udp();
        T(setsockopt(u, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
        sendto_(u, sbuf, 40, 0, INADDR_BROADCAST, PR);
        R("11 unbound socket with SO_BROADCAST: sendto 255.255.255.255:PR");
        recv_log("11   r", r, 1000, 0);
        closesocket(u);
        u = udp();
        bindp(u, htonl(INADDR_LOOPBACK), 0);
        T(setsockopt(u, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
        sendto_(u, sbuf, 40, 0, INADDR_BROADCAST, PR);
        R("11 socket bound 127.0.0.1 with SO_BROADCAST: sendto 255.255.255.255:PR");
        recv_log("11   r", r, 1000, 0);
        closesocket(u);
    }
    closesocket(s);
    closesocket(r);
    closesocket(rO);
    closesocket(rL);
    closesocket(nb);
}

/* ---- 12: ARP to a host that doesn't answer ---- */

static void sends_to_dead(const char *label, SOCKET s)
{
    int i, ok = 0, wb = 0, other = 0, slow = 0, lasterr = 0;
    long tmax = 0, ttotal = 0;
    char line[600];
    int ln = 0;
    DWORD start = now();
    fill(sbuf, 100, 12);
    line[0] = 0;
    for (i = 0; i < 100; i++) {
        LARGE_INTEGER a, b;
        long us;
        QueryPerformanceCounter(&a);
        sendto_(s, sbuf, 100, 0, dead_addr, 31999);
        QueryPerformanceCounter(&b);
        us = us_between(a, b);
        if (rv == 100)
            ok++;
        else if (ev == WSAEWOULDBLOCK)
            wb++;
        else {
            other++;
            lasterr = ev;
        }
        if (us > tmax)
            tmax = us;
        ttotal += us;
        if (us > 1000000)
            slow++;
        /* Each send's outcome and time in ms, ten to a line. */
        ln += wsprintfA(line + ln, " %s%ld", rv == 100 ? "" : (ev == WSAEWOULDBLOCK ? "W" : "E"),
                        us / 1000);
        if (i % 10 == 9) {
            P("12 %s sends %d-%d (ms, W=WSAEWOULDBLOCK E=error):%s", label, i - 9, i, line);
            ln = 0;
            line[0] = 0;
        }
        if (slow >= 5) {
            P("12 %s: stopped after 5 sends of over 1 s", label);
            break;
        }
    }
    P("12 %s: %d ok, %d WSAEWOULDBLOCK, %d other (last err %d); longest %ld us, total %ld "
      "ms, wall %u ms",
      label, ok, wb, other, lasterr, tmax, ttotal / 1000, now() - start);
}

static void after_dead(const char *label, SOCKET s, SOCKET r, u_short PR)
{
    DWORD t;
    int one = 1;
    t = now();
    sendto_(s, sbuf, 33, 0, htonl(INADDR_LOOPBACK), PR);
    P("12 %s then loopback datagram: ret %d err %d, took %u ms", label, rv, ev, now() - t);
    t = now();
    if (readable(r, 5000))
        P("12 %s   loopback datagram arrived after %u ms (%d bytes)", label, now() - t,
          recv(r, rbuf, sizeof rbuf, 0));
    else
        P("12 %s   loopback datagram: nothing within 5 s", label);
    T(setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
    t = now();
    sendto_(s, sbuf, 34, 0, INADDR_BROADCAST, PR);
    P("12 %s then broadcast: ret %d err %d, took %u ms", label, rv, ev, now() - t);
    t = now();
    if (readable(r, 5000))
        P("12 %s   broadcast arrived after %u ms (%d bytes)", label, now() - t,
          recv(r, rbuf, sizeof rbuf, 0));
    else
        P("12 %s   broadcast: nothing within 5 s", label);
    t = now();
    sendto_(s, sbuf, 35, 0, own_addr, PR);
    P("12 %s then to own address: ret %d err %d, took %u ms", label, rv, ev, now() - t);
    t = now();
    if (readable(r, 5000))
        P("12 %s   own-address datagram arrived after %u ms (%d bytes)", label, now() - t,
          recv(r, rbuf, sizeof rbuf, 0));
    else
        P("12 %s   own-address datagram: nothing within 5 s", label);
    P("12 %s: anything for the sending socket (an answer): %s", label,
      readable(s, 500) ? "yes" : "no");
    if (readable(s, 0)) {
        int n = T(recv(s, rbuf, sizeof rbuf, 0));
        P("12 %s: recv on the sender: %d err %d", label, n, ev);
    }
}

static void t12(void)
{
    SOCKET s = udp(), b = udp(), r = udp();
    u_long on = 1;
    u_short PR = BASE(12);
    DWORD t;
    bindp(r, INADDR_ANY, PR);
    bindp(s, INADDR_ANY, 0);
    T(ioctlsocket(s, FIONBIO, &on));
    R("12 FIONBIO on");
    sends_to_dead("nonblocking", s);
    after_dead("nonblocking", s, r, PR);
    bindp(b, INADDR_ANY, 0);
    sends_to_dead("blocking", b);
    after_dead("blocking", b, r, PR);
    P("12 waiting 10 s");
    Sleep(10000);
    t = now();
    sendto_(b, sbuf, 100, 0, dead_addr, 31999);
    P("12 blocking: one more send after 10 s: ret %d err %d, %u ms", rv, ev, now() - t);
    t = now();
    sendto_(s, sbuf, 100, 0, dead_addr, 31999);
    P("12 nonblocking: one more send after 10 s: ret %d err %d, %u ms", rv, ev, now() - t);
    P("12 anything for the senders: nonblocking %s, blocking %s",
      readable(s, 300) ? "yes" : "no", readable(b, 300) ? "yes" : "no");
    closesocket(s);
    closesocket(b);
    closesocket(r);
}

/* ---- 13: connected UDP ---- */

static void t13(void)
{
    SOCKET c = udp(), rA = udp(), rL = udp(), o = udp(), u = udp(), v = udp();
    u_short PA = BASE(13), PL = BASE(13) + 1, cp;
    struct sockaddr_in a;
    int n, k;
    bindp(rA, INADDR_ANY, PA);
    bindp(rL, INADDR_ANY, PL);
    bindp(o, INADDR_ANY, 0);
    show_name("13 getsockname before connect (unbound)", c, 0);
    a = sa(htonl(INADDR_LOOPBACK), PA);
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("13 connect 127.0.0.1:PA (unbound socket)");
    show_name("13 getsockname after connect", c, 0);
    {
        struct sockaddr_in pa;
        int pl = sizeof pa;
        memset(&pa, 0, sizeof pa);
        T(getpeername(c, (struct sockaddr *)&pa, &pl));
        P("13 getpeername: ret %d err %d addr %s port %s", rv, ev, ip(pa.sin_addr.s_addr),
          ntohs(pa.sin_port) == PA ? "PA" : "other");
    }
    cp = localport(c);
    fill(sbuf, 20, 13);
    T(send(c, sbuf, 20, 0));
    R("13 send() on connected");
    recv_log("13   rA", rA, 500, cp);
    sendto_(c, sbuf, 21, 0, htonl(INADDR_LOOPBACK), PL);
    R("13 sendto 127.0.0.1:PL on connected");
    recv_log("13   rL", rL, 500, cp);
    recv_log("13   rA", rA, 300, cp);
    {
        struct sockaddr_in x = sa(htonl(INADDR_LOOPBACK), PA);
        T(sendto(c, sbuf, 22, 0, (struct sockaddr *)&x, sizeof x));
        R("13 sendto the connected address itself");
        recv_log("13   rA", rA, 500, cp);
        T(sendto(c, sbuf, 23, 0, 0, 0));
        R("13 sendto NULL address on connected");
        recv_log("13   rA", rA, 500, cp);
    }
    /* Filtering: o (another port) sends first, then rA (port PA). */
    sendto_(o, sbuf, 31, 0, htonl(INADDR_LOOPBACK), cp);
    R("13 other port sends to c");
    sendto_(rA, sbuf, 32, 0, htonl(INADDR_LOOPBACK), cp);
    R("13 PA sends to c");
    sendto_(rA, sbuf, 34, 0, own_addr, cp);
    R("13 PA sends to c via own address");
    Sleep(300);
    for (k = 0; k < 4 && readable(c, 300); k++) {
        struct sockaddr_in f;
        int fl = sizeof f;
        n = T(recvfrom(c, rbuf, sizeof rbuf, 0, (struct sockaddr *)&f, &fl));
        P("13   c got %d err %d from %s port %s", n, ev, ip(f.sin_addr.s_addr),
          ntohs(f.sin_port) == PA ? "PA" : "other");
    }
    if (!k)
        P("13   c got nothing");
    a = sa(INADDR_ANY, 0);
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("13 connect 0.0.0.0:0");
    show_name("13 getpeername after connect 0.0.0.0:0", c, 1);
    T(send(c, sbuf, 24, 0));
    R("13 send() after connect 0.0.0.0:0");
    recv_log("13   rA", rA, 300, cp);
    sendto_(o, sbuf, 35, 0, htonl(INADDR_LOOPBACK), cp);
    R("13 other port sends to c after connect 0.0.0.0:0");
    recv_log("13   c", c, 500, 0);
    a = sa(htonl(INADDR_LOOPBACK), PL);
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("13 reconnect to 127.0.0.1:PL");
    show_name("13 getpeername after reconnect", c, 1);
    a = sa(INADDR_ANY, PA);
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("13 connect 0.0.0.0:PA");
    show_name("13 getpeername after connect 0.0.0.0:PA", c, 1);
    a = sa(htonl(INADDR_LOOPBACK), 0);
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("13 connect 127.0.0.1:0");
    show_name("13 getpeername after connect 127.0.0.1:0", c, 1);
    a.sin_family = 0;
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("13 connect family 0");
    show_name("13 getpeername after connect family 0", c, 1);
    {
        int one = 1;
        SOCKET d = udp();
        a = sa(INADDR_BROADCAST, PA);
        T(connect(d, (struct sockaddr *)&a, sizeof a));
        R("13 connect 255.255.255.255:PA without SO_BROADCAST");
        T(send(d, sbuf, 25, 0));
        R("13   send");
        T(setsockopt(d, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
        T(send(d, sbuf, 26, 0));
        R("13   send with SO_BROADCAST");
        recv_log("13   rA", rA, 500, 0);
        closesocket(d);
    }
    T(send(u, sbuf, 20, 0));
    R("13 send() on an unconnected unbound socket");
    bindp(u, INADDR_ANY, 0);
    T(send(u, sbuf, 20, 0));
    R("13 send() on an unconnected bound socket");
    bindp(v, INADDR_ANY, 0);
    sendto_(o, sbuf, 36, 0, htonl(INADDR_LOOPBACK), localport(v));
    Sleep(200);
    n = T(recv(v, rbuf, sizeof rbuf, 0));
    P("13 recv() on an unconnected bound socket with a datagram: %d err %d", n, ev);
    {
        SOCKET w = udp();
        u_long on = 1;
        ioctlsocket(w, FIONBIO, &on);
        n = T(recv(w, rbuf, sizeof rbuf, 0));
        P("13 recv() on an unbound nonblocking socket: %d err %d", n, ev);
        n = T(recvfrom(w, rbuf, sizeof rbuf, 0, 0, 0));
        P("13 recvfrom() on an unbound nonblocking socket: %d err %d", n, ev);
        closesocket(w);
    }
    closesocket(c);
    closesocket(rA);
    closesocket(rL);
    closesocket(o);
    closesocket(u);
    closesocket(v);
}

/* ---- 14: shutdown ---- */

static void t14(void)
{
    SOCKET s = udp(), t = udp(), u = udp(), o = udp(), f = udp(), c = udp();
    u_short tp;
    int n;
    struct sockaddr_in a;
    bindp(s, INADDR_ANY, 0);
    bindp(t, INADDR_ANY, 0);
    bindp(u, INADDR_ANY, 0);
    bindp(o, INADDR_ANY, 0);
    tp = localport(t);
    fill(sbuf, 40, 14);
    T(shutdown(s, 1));
    R("14 shutdown(SD_SEND) unconnected bound");
    sendto_(s, sbuf, 40, 0, htonl(INADDR_LOOPBACK), tp);
    R("14   sendto after SD_SEND");
    recv_log("14   t", t, 300, 0);
    sendto_(o, sbuf, 40, 0, htonl(INADDR_LOOPBACK), localport(s));
    recv_log("14   s still receives", s, 300, 0);
    T(shutdown(t, 0));
    R("14 shutdown(SD_RECEIVE) unconnected bound");
    sendto_(o, sbuf, 41, 0, htonl(INADDR_LOOPBACK), tp);
    R("14   datagram to it");
    Sleep(200);
    {
        u_long v = 0x5555;
        T(ioctlsocket(t, FIONREAD, &v));
        P("14   FIONREAD: ret %d err %d value %u", rv, ev, v);
    }
    P("14   readable: %d", readable(t, 300));
    n = T(recv(t, rbuf, sizeof rbuf, 0));
    P("14   recv after SD_RECEIVE: %d err %d", n, ev);
    sendto_(t, sbuf, 42, 0, htonl(INADDR_LOOPBACK), localport(o));
    R("14   sendto after SD_RECEIVE");
    recv_log("14   o", o, 300, 0);
    T(shutdown(u, 2));
    R("14 shutdown(SD_BOTH)");
    sendto_(u, sbuf, 40, 0, htonl(INADDR_LOOPBACK), localport(o));
    R("14   sendto after SD_BOTH");
    n = T(recv(u, rbuf, sizeof rbuf, 0));
    P("14   recv after SD_BOTH: %d err %d", n, ev);
    T(shutdown(f, 2));
    R("14 shutdown on a fresh unbound socket");
    T(shutdown(o, 3));
    R("14 shutdown how=3");
    a = sa(htonl(INADDR_LOOPBACK), localport(o));
    connect(c, (struct sockaddr *)&a, sizeof a);
    T(shutdown(c, 1));
    R("14 shutdown(SD_SEND) connected");
    T(send(c, sbuf, 10, 0));
    R("14   send after");
    closesocket(s);
    closesocket(t);
    closesocket(u);
    closesocket(o);
    closesocket(f);
    closesocket(c);
}

/* ---- 15: select ---- */

static void t15(void)
{
    SOCKET e = udp(), w = udp(), c = udp(), x = udp();
    fd_set r, wr, ex;
    struct timeval tv;
    DWORD t;
    int n;
    bindp(e, INADDR_ANY, 0);
    bindp(c, INADDR_ANY, 0);
    FD_ZERO(&r);
    FD_SET(e, &r);
    tv.tv_sec = 0;
    tv.tv_usec = 0;
    n = T(select(0, &r, 0, 0, &tv));
    P("15 readfds empty socket, timeout 0: ret %d err %d isset %d", n, ev, FD_ISSET(e, &r));
    sendto_(c, sbuf, 10, 0, htonl(INADDR_LOOPBACK), localport(e));
    Sleep(200);
    FD_ZERO(&r);
    FD_SET(e, &r);
    n = T(select(0, &r, 0, 0, &tv));
    P("15 readfds after a datagram, timeout 0: ret %d err %d isset %d", n, ev, FD_ISSET(e, &r));
    FD_ZERO(&wr);
    FD_SET(w, &wr);
    n = T(select(0, 0, &wr, 0, &tv));
    P("15 writefds fresh unbound socket: ret %d err %d isset %d", n, ev, FD_ISSET(w, &wr));
    FD_ZERO(&wr);
    FD_SET(e, &wr);
    n = T(select(0, 0, &wr, 0, &tv));
    P("15 writefds bound socket: ret %d err %d isset %d", n, ev, FD_ISSET(e, &wr));
    FD_ZERO(&ex);
    FD_SET(e, &ex);
    n = T(select(0, 0, 0, &ex, &tv));
    P("15 exceptfds bound socket with data: ret %d err %d isset %d", n, ev, FD_ISSET(e, &ex));
    FD_ZERO(&r);
    FD_SET(e, &r);
    FD_ZERO(&wr);
    FD_SET(e, &wr);
    FD_ZERO(&ex);
    FD_SET(e, &ex);
    n = T(select(0, &r, &wr, &ex, &tv));
    P("15 all three with the same socket: ret %d err %d isset r %d w %d e %d", n, ev,
      FD_ISSET(e, &r), FD_ISSET(e, &wr), FD_ISSET(e, &ex));
    n = T(select(0, 0, 0, 0, &tv));
    P("15 all sets NULL, timeout 0: ret %d err %d", n, ev);
    FD_ZERO(&r);
    n = T(select(0, &r, 0, 0, &tv));
    P("15 empty readfds, timeout 0: ret %d err %d", n, ev);
    closesocket(x);
    FD_ZERO(&r);
    FD_SET(x, &r);
    n = T(select(0, &r, 0, 0, &tv));
    P("15 a closed socket in readfds: ret %d err %d", n, ev);
    FD_ZERO(&r);
    FD_SET((SOCKET)0x7FFF, &r);
    n = T(select(0, &r, 0, 0, &tv));
    P("15 socket 0x7FFF in readfds: ret %d err %d", n, ev);
    FD_ZERO(&r);
    FD_SET(e, &r);
    FD_SET(e, &r);
    n = T(select(0, &r, 0, 0, &tv));
    P("15 the same socket twice in readfds: ret %d err %d count %u", n, ev, r.fd_count);
    FD_ZERO(&r);
    FD_SET(e, &r);
    t = now();
    if (readable(e, 0)) {
        n = T(select(0, &r, 0, 0, 0));
        P("15 timeout NULL with data there: ret %d err %d isset %d, %u ms", n, ev,
          FD_ISSET(e, &r), now() - t);
    }
    drain(e);
    FD_ZERO(&r);
    FD_SET(e, &r);
    tv.tv_sec = 0;
    tv.tv_usec = 300000;
    t = now();
    n = T(select(0, &r, 0, 0, &tv));
    P("15 timeout 300 ms, no data: ret %d err %d, elapsed %u ms", n, ev, now() - t);
    tv.tv_sec = 0;
    tv.tv_usec = 2000000;
    FD_ZERO(&r);
    FD_SET(e, &r);
    t = now();
    n = T(select(0, &r, 0, 0, &tv));
    P("15 tv_usec 2000000, no data: ret %d err %d, elapsed %u ms", n, ev, now() - t);
    tv.tv_sec = 1;
    tv.tv_usec = 0;
    FD_ZERO(&r);
    FD_SET(e, &r);
    t = now();
    n = T(select(0, &r, 0, 0, &tv));
    P("15 tv_sec 1, no data: ret %d err %d, elapsed %u ms", n, ev, now() - t);
    tv.tv_sec = 0;
    tv.tv_usec = 1000000;
    FD_ZERO(&r);
    FD_SET(e, &r);
    t = now();
    n = T(select(0, &r, 0, 0, &tv));
    P("15 tv_usec 1000000, no data: ret %d err %d, elapsed %u ms", n, ev, now() - t);
    closesocket(e);
    closesocket(w);
    closesocket(c);
}

/* A negative tv_sec, alone in its section: run 1 showed that it waits
   for at least the 20 s the section had. The section's limit (5 s) ends
   it, and its TIMEOUT line is the result. */
static void t15b(void)
{
    SOCKET e = udp();
    fd_set r;
    struct timeval tv;
    DWORD t;
    int n;
    bindp(e, INADDR_ANY, 0);
    tv.tv_sec = -1;
    tv.tv_usec = 0;
    FD_ZERO(&r);
    FD_SET(e, &r);
    t = now();
    n = T(select(0, &r, 0, 0, &tv));
    P("15b tv_sec -1: ret %d err %d, elapsed %u ms", n, ev, now() - t);
    closesocket(e);
}

/* ---- 16: blocking and asynchronous receives ---- */

static u_short t16_port;
static DWORD WINAPI late_sender(LPVOID p)
{
    SOCKET s = udp();
    Sleep(500);
    sendto(s, "late", 4, 0, 0, 0);
    {
        struct sockaddr_in a = sa(htonl(INADDR_LOOPBACK), t16_port);
        sendto(s, "late datagram", 13, 0, (struct sockaddr *)&a, sizeof a);
    }
    closesocket(s);
    return 0;
}

static const char *evname(int e)
{
    switch (e) {
    case FD_READ: return "FD_READ";
    case FD_WRITE: return "FD_WRITE";
    case FD_OOB: return "FD_OOB";
    case FD_ACCEPT: return "FD_ACCEPT";
    case FD_CONNECT: return "FD_CONNECT";
    case FD_CLOSE: return "FD_CLOSE";
    }
    return "?";
}

static void show_events(const char *label, SOCKET s, DWORD t)
{
    int i;
    P("16 %s: %d messages", label, ngot);
    for (i = 0; i < ngot; i++)
        P("16   wParam==socket %d %s error %d at %u ms", got[i].w == (WPARAM)s,
          evname(WSAGETSELECTEVENT(got[i].l)), WSAGETSELECTERROR(got[i].l), got[i].t - t);
    ngot = 0;
}

static void t16(void)
{
    SOCKET s = udp(), c = udp(), a = udp();
    HANDLE th;
    DWORD t;
    int n;
    u_long v;
    HWND w;
    struct sockaddr_in f;
    int fl = sizeof f;
    bindp(s, INADDR_ANY, BASE(16));
    bindp(c, INADDR_ANY, 0);
    t16_port = BASE(16);
    th = CreateThread(0, 0, late_sender, 0, 0, &t);
    t = now();
    n = T(recvfrom(s, rbuf, sizeof rbuf, 0, (struct sockaddr *)&f, &fl));
    P("16 blocking recvfrom: %d err %d after %u ms (about 500 expected)", n, ev, now() - t);
    WaitForSingleObject(th, 5000);
    CloseHandle(th);
    v = 1;
    ioctlsocket(s, FIONBIO, &v);
    n = T(recvfrom(s, rbuf, sizeof rbuf, 0, 0, 0));
    P("16 nonblocking recvfrom with no data: %d err %d", n, ev);
    {
        int to = 300;
        v = 0;
        ioctlsocket(s, FIONBIO, &v);
        T(setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (char *)&to, 4));
        R("16 SO_RCVTIMEO 300");
        t = now();
        /* A guard: the section's time limit covers a recv that waits
           for ever. */
        n = T(recv(s, rbuf, sizeof rbuf, 0));
        P("16 blocking recv with SO_RCVTIMEO 300 and no data: %d err %d after %u ms", n, ev,
          now() - t);
    }

    w = make_window();
    ngot = 0;
    bindp(a, INADDR_ANY, BASE(16) + 1);
    t = now();
    T(WSAAsyncSelect(a, w, WM_SOCK, FD_READ | FD_WRITE));
    R("16 WSAAsyncSelect(FD_READ|FD_WRITE)");
    v = 0;
    T(ioctlsocket(a, FIONBIO, &v));
    R("16 FIONBIO off after WSAAsyncSelect");
    pump(500);
    show_events("after 500 ms", a, t);
    sendto_(c, sbuf, 11, 0, htonl(INADDR_LOOPBACK), BASE(16) + 1);
    pump(500);
    show_events("after one datagram", a, t);
    sendto_(c, sbuf, 12, 0, htonl(INADDR_LOOPBACK), BASE(16) + 1);
    pump(500);
    show_events("after a second datagram, no recv yet", a, t);
    n = T(recv(a, rbuf, sizeof rbuf, 0));
    P("16 recv: %d err %d", n, ev);
    pump(500);
    show_events("after the first recv (one datagram left)", a, t);
    n = T(recv(a, rbuf, sizeof rbuf, 0));
    P("16 recv: %d err %d", n, ev);
    pump(500);
    show_events("after the second recv (none left)", a, t);
    n = T(recv(a, rbuf, sizeof rbuf, 0));
    P("16 recv with none left: %d err %d", n, ev);
    pump(300);
    show_events("after that", a, t);
    sendto_(a, sbuf, 13, 0, htonl(INADDR_LOOPBACK), localport(c));
    R("16 sendto from the async socket");
    pump(300);
    show_events("after a sendto", a, t);
    T(WSAAsyncSelect(a, w, WM_SOCK, FD_READ));
    R("16 WSAAsyncSelect(FD_READ) again");
    pump(300);
    show_events("after re-selecting FD_READ", a, t);
    T(WSAAsyncSelect(a, w, 0, 0));
    R("16 WSAAsyncSelect(0,0)");
    v = 0;
    T(ioctlsocket(a, FIONBIO, &v));
    R("16 FIONBIO off after WSAAsyncSelect(0,0)");
    sendto_(c, sbuf, 14, 0, htonl(INADDR_LOOPBACK), BASE(16) + 1);
    pump(300);
    show_events("after a datagram with no events selected", a, t);
    {
        SOCKET b = udp();
        ngot = 0;
        t = now();
        T(WSAAsyncSelect(b, w, WM_SOCK, FD_READ | FD_WRITE));
        R("16 WSAAsyncSelect on an unbound socket");
        pump(500);
        show_events("unbound socket after 500 ms", b, t);
        closesocket(b);
    }
    DestroyWindow(w);
    closesocket(s);
    closesocket(c);
    closesocket(a);
}

/* ---- 17: closed sockets and WSACleanup ---- */

static void t17(void)
{
    SOCKET s = udp();
    int n, i;
    struct sockaddr_in a = sa(htonl(INADDR_LOOPBACK), 9);
    bindp(s, INADDR_ANY, 0);
    T(closesocket(s));
    R("17 closesocket");
    T(closesocket(s));
    R("17 closesocket again");
    T(sendto(s, sbuf, 4, 0, (struct sockaddr *)&a, sizeof a));
    R("17 sendto on closed");
    n = T(recv(s, rbuf, 10, 0));
    R("17 recv on closed");
    bindp(s, INADDR_ANY, 0);
    R("17 bind on closed");
    {
        struct sockaddr_in x;
        int l = sizeof x;
        T(getsockname(s, (struct sockaddr *)&x, &l));
        R("17 getsockname on closed");
    }
    {
        int one = 1;
        T(setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
        R("17 setsockopt on closed");
    }
    {
        u_long v;
        T(ioctlsocket(s, FIONREAD, &v));
        R("17 ioctlsocket on closed");
    }
    T(closesocket(INVALID_SOCKET));
    R("17 closesocket(INVALID_SOCKET)");
    for (i = 0; i < 4; i++) {
        T(WSACleanup());
        P("17 WSACleanup #%d: ret %d err %d", i + 1, rv, ev);
        s = T(socket(AF_INET, SOCK_DGRAM, 0));
        P("17   then socket(): %s err %d", s == INVALID_SOCKET ? "INVALID" : "ok", ev);
        if (s == INVALID_SOCKET)
            break;
        closesocket(s);
    }
    {
        char b[64];
        T(gethostname(b, sizeof b));
        R("17 gethostname after cleanup");
        T(gethostbyname("localhost"));
        P("17 gethostbyname after cleanup: %s err %d", rv ? "nonnull" : "NULL", ev);
        T(WSACleanup());
        R("17 WSACleanup once more");
        P("17 WSAGetLastError after cleanup works: %d", WSAGetLastError());
    }
}

/* ---- 18: follow-ups to sections 1-17 ---- */

/* Winsock is started again here, as section 17 ended it. */
static void t18start(void)
{
    WSADATA d;
    T(WSAStartup(0x0101, &d));
    R("18 WSAStartup(0101) again");
}

/* a: 1 if a datagram of n bytes sent to `to` reaches r within 500 ms. */
static int arrives(SOCKET s, SOCKET r, u_long to, u_short port, int n)
{
    int got = 0;
    drain(r);
    fill(sbuf, n, n);
    sendto_(s, sbuf, n, 0, to, port);
    if (rv != n)
        return -1;
    if (readable(r, 500)) {
        int k = recv(r, rbuf, sizeof rbuf, 0);
        got = k == n;
    }
    drain(r);
    return got;
}

static void bisect(const char *label, SOCKET s, SOCKET r, u_long to, u_short port)
{
    int lo = 9000, hi = 16384, a, b, steps = 0;
    a = arrives(s, r, to, port, lo);
    b = arrives(s, r, to, port, hi);
    P("18a %s: %d arrives %d, %d arrives %d", label, lo, a, hi, b);
    if (a != 1 || b != 0)
        return;
    while (hi - lo > 1) {
        int mid = lo + (hi - lo) / 2;
        int g = arrives(s, r, to, port, mid);
        steps++;
        if (g == 1)
            lo = mid;
        else
            hi = mid;
    }
    a = arrives(s, r, to, port, lo);
    b = arrives(s, r, to, port, hi);
    P("18a %s: largest that arrives %d (checked again: %d arrives %d, %d arrives %d), %d steps",
      label, lo, lo, a, hi, b, steps);
}

static void t18a(void)
{
    SOCKET s = udp(), r = udp();
    int v = 0xFF00, n = 4;
    u_short PR = BASE(18);
    bindp(s, INADDR_ANY, 0);
    bindp(r, INADDR_ANY, PR);
    getsockopt(r, SOL_SOCKET, SO_RCVBUF, (char *)&v, &n);
    P("18a receiver SO_RCVBUF %d", v);
    bisect("rcvbuf 8192, to 127.0.0.1", s, r, htonl(INADDR_LOOPBACK), PR);
    bisect("rcvbuf 8192, to own", s, r, own_addr, PR);
    v = 0xFF00;
    T(setsockopt(r, SOL_SOCKET, SO_RCVBUF, (char *)&v, 4));
    R("18a receiver SO_RCVBUF=0xFF00");
    bisect("rcvbuf FF00, to 127.0.0.1", s, r, htonl(INADDR_LOOPBACK), PR);
    bisect("rcvbuf FF00, to own", s, r, own_addr, PR);
    closesocket(s);
    closesocket(r);
}

/* b: the ports Windows hands out. */
static void t18b(void)
{
    SOCKET k[5], u;
    int i;
    for (i = 0; i < 5; i++) {
        k[i] = udp();
        bindp(k[i], INADDR_ANY, 0);
        P("18b socket %d bound to 0.0.0.0:0: ret %d err %d port %u", i + 1, rv, ev,
          localport(k[i]));
    }
    u = udp();
    sendto_(u, "x", 1, 0, htonl(INADDR_LOOPBACK), 9);
    P("18b unbound socket's first sendto: ret %d err %d, then port %u", rv, ev, localport(u));
    for (i = 0; i < 5; i++)
        closesocket(k[i]);
    closesocket(u);
    u = udp();
    bindp(u, INADDR_ANY, 0);
    P("18b a socket bound after closing those five: port %u", localport(u));
    closesocket(u);
}

/* c: WS2_32's WSAStartup with more versions. */
static void t18c(void)
{
    static const WORD vers[] = {0x0303, 0x0001, 0x0002, 0x0201};
    HMODULE ws2 = LoadLibraryA("WS2_32.DLL");
    startup_t st = ws2 ? (startup_t)GetProcAddress(ws2, "WSAStartup") : 0;
    cleanup_t cl = ws2 ? (cleanup_t)GetProcAddress(ws2, "WSACleanup") : 0;
    int i;
    if (!st || !cl) {
        P("18c WS2_32: no WSAStartup");
        return;
    }
    for (i = 0; i < 4; i++) {
        WSADATA d;
        int r;
        memset(&d, 0xCC, sizeof d);
        r = st(vers[i], &d);
        P("18c WS2_32 WSAStartup(%04X): ret %d wVersion %04X wHighVersion %04X iMaxSockets %u "
          "iMaxUdpDg %u",
          vers[i], r, d.wVersion, d.wHighVersion, d.iMaxSockets, d.iMaxUdpDg);
        if (r == 0)
            P("18c   WSACleanup: ret %d", cl());
    }
}

/* d: buffer sizes and time-outs. */
static SOCKET d_sock;
static DWORD d_done, d_ret, d_err;
static DWORD WINAPI d_recv(LPVOID p)
{
    d_ret = T(recv(d_sock, rbuf, sizeof rbuf, 0));
    d_err = ev;
    d_done = now();
    return 0;
}

static void t18d(void)
{
    SOCKET s = udp();
    int v, n;
    DWORD t, tid;
    HANDLE th;
    bindp(s, INADDR_ANY, 0);
    v = 0;
    T(setsockopt(s, SOL_SOCKET, SO_SNDBUF, (char *)&v, 4));
    n = 4;
    v = 0x55555555;
    getsockopt(s, SOL_SOCKET, SO_SNDBUF, (char *)&v, &n);
    P("18d setsockopt SO_SNDBUF=0: ret %d err %d, reads back %u", rv, ev, v);
    v = 1000000;
    T(setsockopt(s, SOL_SOCKET, SO_SNDBUF, (char *)&v, 4));
    n = 4;
    v = 0x55555555;
    getsockopt(s, SOL_SOCKET, SO_SNDBUF, (char *)&v, &n);
    P("18d setsockopt SO_SNDBUF=1000000: ret %d err %d, reads back %u", rv, ev, v);
    v = 0;
    T(setsockopt(s, SOL_SOCKET, SO_SNDBUF, (char *)&v, 4));
    fill(sbuf, 100, 1);
    sendto_(s, sbuf, 100, 0, htonl(INADDR_LOOPBACK), 9);
    P("18d sendto 100 bytes with SO_SNDBUF 0: ret %d err %d", rv, ev);

    v = 0;
    T(setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (char *)&v, 4));
    n = 4;
    v = 0x55555555;
    getsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (char *)&v, &n);
    P("18d setsockopt SO_RCVTIMEO=0: ret %d err %d, reads back %u", rv, ev, v);
    d_sock = s;
    d_done = 0;
    t = now();
    th = CreateThread(0, 0, d_recv, 0, 0, &tid);
    if (WaitForSingleObject(th, 2000) == WAIT_TIMEOUT) {
        P("18d blocking recv with SO_RCVTIMEO 0, no data: still waiting after 2 s (guard)");
        closesocket(s);
        if (WaitForSingleObject(th, 2000) == WAIT_OBJECT_0)
            P("18d   after closesocket from another thread: recv ret %d err %d after %u ms",
              (int)d_ret, d_err, d_done - t);
        else {
            P("18d   recv still blocked after closesocket");
            TerminateThread(th, 1);
        }
        s = INVALID_SOCKET;
    } else
        P("18d blocking recv with SO_RCVTIMEO 0, no data: ret %d err %d after %u ms",
          (int)d_ret, d_err, d_done - t);
    CloseHandle(th);
    if (s != INVALID_SOCKET)
        closesocket(s);
    s = udp();
    v = (int)0xFFFFFFFF;
    T(setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, (char *)&v, 4));
    n = 4;
    v = 0x55555555;
    getsockopt(s, SOL_SOCKET, SO_SNDTIMEO, (char *)&v, &n);
    P("18d setsockopt SO_SNDTIMEO=0xFFFFFFFF: ret %d err %d, reads back %08X", rv, ev, v);
    v = (int)0xFFFFFFFF;
    T(setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (char *)&v, 4));
    n = 4;
    v = 0x55555555;
    getsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (char *)&v, &n);
    P("18d setsockopt SO_RCVTIMEO=0xFFFFFFFF: ret %d err %d, reads back %08X", rv, ev, v);
    closesocket(s);
}

/* e: two sockets on one port. Logs which of a and b gets a datagram. */
static void who(const char *label, SOCKET a, const char *an, SOCKET b, const char *bn)
{
    int ga, gb;
    Sleep(300);
    ga = drain(a);
    gb = drain(b);
    P("18e %s: %s got %d, %s got %d", label, an, ga, bn, gb);
}

static void pair(const char *label, u_long first, u_long second, u_short p, int reuse)
{
    SOCKET a = udp(), b = udp(), s = udp();
    int one = 1;
    char l[160];
    const char *an = first == INADDR_ANY ? "0.0.0.0 socket"
                     : first == own_addr ? "own socket" : "127.0.0.1 socket";
    const char *bn = second == INADDR_ANY ? "0.0.0.0 socket"
                     : second == own_addr ? "own socket" : "127.0.0.1 socket";
    if (reuse) {
        setsockopt(a, SOL_SOCKET, SO_REUSEADDR, (char *)&one, 4);
        setsockopt(b, SOL_SOCKET, SO_REUSEADDR, (char *)&one, 4);
    }
    bindp(s, INADDR_ANY, 0);
    bindp(a, first, p);
    wsprintfA(l, "18e %s: bind %s:P first", label, ip(first));
    R(l);
    bindp(b, second, p);
    wsprintfA(l, "18e %s: bind %s:P second", label, ip(second));
    R(l);
    sendto_(s, "u", 1, 0, own_addr, p);
    wsprintfA(l, "%s, unicast to own:P", label);
    who(l, a, an, b, bn);
    sendto_(s, "u", 1, 0, htonl(INADDR_LOOPBACK), p);
    wsprintfA(l, "%s, unicast to 127.0.0.1:P", label);
    who(l, a, an, b, bn);
    closesocket(a);
    closesocket(b);
    closesocket(s);
}

static void t18e(void)
{
    pair("REUSEADDR, 0.0.0.0 then own", INADDR_ANY, own_addr, BASE(18) + 1, 1);
    pair("REUSEADDR, own then 0.0.0.0", own_addr, INADDR_ANY, BASE(18) + 2, 1);
    pair("no REUSEADDR, 0.0.0.0 then 127.0.0.1", INADDR_ANY, htonl(INADDR_LOOPBACK),
         BASE(18) + 3, 0);
    pair("no REUSEADDR, 0.0.0.0 then own", INADDR_ANY, own_addr, BASE(18) + 4, 0);
}

/* f: 127.255.255.255 and the subnet broadcast, with and without
   SO_BROADCAST. */
static void t18f(void)
{
    SOCKET s = udp(), r = udp();
    u_short PR = BASE(18) + 5;
    int k, v;
    bindp(s, INADDR_ANY, 0);
    bindp(r, INADDR_ANY, PR);
    for (k = 0; k < 2; k++) {
        char l[96];
        v = k;
        setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&v, 4);
        sendto_(s, sbuf, 20, 0, htonl(0x7FFFFFFF), PR);
        wsprintfA(l, "18f SO_BROADCAST %d: sendto 127.255.255.255", k);
        R(l);
        recv_log("18f   0.0.0.0 receiver", r, 500, localport(s));
        sendto_(s, sbuf, 21, 0, sub_bcast, PR);
        wsprintfA(l, "18f SO_BROADCAST %d: sendto subnet-bcast", k);
        R(l);
        recv_log("18f   0.0.0.0 receiver", r, 500, localport(s));
    }
    closesocket(s);
    closesocket(r);
}

/* g: reverse lookups. */
static void t18g(void)
{
    u_long a;
    DWORD t;
    struct hostent *h;
    a = dead_addr;
    t = now();
    h = (struct hostent *)T(gethostbyaddr((char *)&a, 4, AF_INET));
    show_host("18g gethostbyaddr(10.0.2.77, 4, AF_INET)", h);
    P("18g   took %u ms", now() - t);
    a = htonl(0x7F000002);
    t = now();
    h = (struct hostent *)T(gethostbyaddr((char *)&a, 4, AF_INET));
    show_host("18g gethostbyaddr(127.0.0.2, 4, AF_INET)", h);
    P("18g   took %u ms", now() - t);
    a = sub_bcast;
    t = now();
    h = (struct hostent *)T(gethostbyaddr((char *)&a, 4, AF_INET));
    show_host("18g gethostbyaddr(subnet-bcast, 4, AF_INET)", h);
    P("18g   took %u ms", now() - t);
    a = htonl(INADDR_LOOPBACK);
    h = (struct hostent *)T(gethostbyaddr((char *)&a, 3, 0));
    show_host("18g gethostbyaddr(127.0.0.1, 3, 0)", h);
    a = dead_addr;
    h = (struct hostent *)T(gethostbyaddr((char *)&a, 3, 0));
    show_host("18g gethostbyaddr(10.0.2.77, 3, 0)", h);
    h = (struct hostent *)T(gethostbyaddr((char *)&a, 4, 0));
    show_host("18g gethostbyaddr(10.0.2.77, 4, 0)", h);
}

/* h: SO_MAX_MSG_SIZE through WSOCK32. */
static void max_msg(const char *label)
{
    SOCKET s = udp();
    int v = 0x55555555, n = 4;
    T(getsockopt(s, SOL_SOCKET, W2_SO_MAX_MSG_SIZE, (char *)&v, &n));
    P("18h %s getsockopt SO_MAX_MSG_SIZE: ret %d err %d optlen %d value %08X", label, rv, ev,
      n, v);
    closesocket(s);
}

static void t18h(void)
{
    WSADATA d;
    max_msg("WSOCK32 at 1.1:");
    T(WSAStartup(0x0202, &d));
    P("18h WSOCK32 WSAStartup(0202): ret %d wVersion %04X", rv, d.wVersion);
    max_msg("WSOCK32 with a 2.2 start too:");
    T(WSACleanup());
    T(WSACleanup());
    R("18h both WSACleanup");
    T(WSAStartup(0x0202, &d));
    P("18h WSOCK32 WSAStartup(0202) alone: ret %d wVersion %04X", rv, d.wVersion);
    max_msg("WSOCK32 at 2.2 alone:");
    T(WSACleanup());
    T(WSAStartup(0x0101, &d));
    R("18h WSOCK32 WSAStartup(0101) again");
}

/* i: SO_PROTOCOL_INFOA through WS2_32. WSAPROTOCOL_INFOA is 372 bytes:
   dwServiceFlags1..4, dwProviderFlags (20), ProviderId GUID (16),
   dwCatalogEntryId (4), ProtocolChain: ChainLen, ChainEntries[7] (32),
   iVersion, iAddressFamily, iMaxSockAddr, iMinSockAddr, iSocketType,
   iProtocol, iProtocolMaxOffset, iNetworkByteOrder, iSecurityScheme
   (36), dwMessageSize, dwProviderReserved (8), szProtocol[256]. */
#define PI_SIZE 372

static void t18i(void)
{
    HMODULE ws2 = LoadLibraryA("WS2_32.DLL");
    startup_t st = ws2 ? (startup_t)GetProcAddress(ws2, "WSAStartup") : 0;
    cleanup_t cl = ws2 ? (cleanup_t)GetProcAddress(ws2, "WSACleanup") : 0;
    socket_t so = ws2 ? (socket_t)GetProcAddress(ws2, "socket") : 0;
    getsockopt_t go = ws2 ? (getsockopt_t)GetProcAddress(ws2, "getsockopt") : 0;
    closesocket_t cs = ws2 ? (closesocket_t)GetProcAddress(ws2, "closesocket") : 0;
    lasterr_t le = ws2 ? (lasterr_t)GetProcAddress(ws2, "WSAGetLastError") : 0;
    static unsigned char pi[1024];
    static const int lens[] = {PI_SIZE, 100, 1024};
    WSADATA d;
    SOCKET w;
    int i, n, r;
    if (!st || !cl || !so || !go || !cs || !le || st(0x0202, &d) != 0) {
        P("18i WS2_32: not started");
        return;
    }
    w = so(AF_INET, SOCK_DGRAM, 0);
    for (i = 0; i < 3; i++) {
        n = lens[i];
        memset(pi, 0xAA, sizeof pi);
        r = go(w, SOL_SOCKET, W2_SO_PROTOCOL_INFOA, (char *)pi, &n);
        P("18i getsockopt SO_PROTOCOL_INFOA optlen %d: ret %d err %d optlen after %d, byte "
          "after the struct %02X",
          lens[i], r, r ? le() : 0, n, pi[PI_SIZE]);
    }
    n = PI_SIZE;
    memset(pi, 0xAA, sizeof pi);
    r = go(w, SOL_SOCKET, W2_SO_PROTOCOL_INFOA, (char *)pi, &n);
    if (r == 0) {
        DWORD *dw = (DWORD *)pi;
        unsigned char *g = pi + 20;
        DWORD *cat = (DWORD *)(pi + 36);
        int *chain = (int *)(pi + 40);
        int *iv = (int *)(pi + 72);
        P("18i dwServiceFlags1 %08X dwServiceFlags2 %08X dwServiceFlags3 %08X "
          "dwServiceFlags4 %08X dwProviderFlags %08X",
          dw[0], dw[1], dw[2], dw[3], dw[4]);
        P("18i ProviderId {%08X-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}", *(DWORD *)g,
          *(WORD *)(g + 4), *(WORD *)(g + 6), g[8], g[9], g[10], g[11], g[12], g[13], g[14],
          g[15]);
        P("18i dwCatalogEntryId %s", *cat ? "nonzero" : "0");
        P("18i ProtocolChain ChainLen %d, entries: %s %s %s %s %s %s %s, entry 0 == "
          "dwCatalogEntryId %d",
          chain[0], chain[1] ? "nonzero" : "0", chain[2] ? "nonzero" : "0",
          chain[3] ? "nonzero" : "0", chain[4] ? "nonzero" : "0", chain[5] ? "nonzero" : "0",
          chain[6] ? "nonzero" : "0", chain[7] ? "nonzero" : "0", (DWORD)chain[1] == *cat);
        P("18i iVersion %d iAddressFamily %d iMaxSockAddr %d iMinSockAddr %d iSocketType %d "
          "iProtocol %d",
          iv[0], iv[1], iv[2], iv[3], iv[4], iv[5]);
        P("18i iProtocolMaxOffset %d iNetworkByteOrder %d iSecurityScheme %d dwMessageSize "
          "%08X dwProviderReserved %08X",
          iv[6], iv[7], iv[8], (DWORD)iv[9], (DWORD)iv[10]);
        P("18i szProtocol \"%s\"", (char *)&iv[11]);
    }
    cs(w);
    cl();
}

/* j: sendto on a connected socket with odd address arguments. */
static void t18j(void)
{
    SOCKET c = udp(), r = udp();
    u_short PR = BASE(18) + 6;
    struct sockaddr_in a;
    bindp(r, INADDR_ANY, PR);
    a = sa(htonl(INADDR_LOOPBACK), PR);
    T(connect(c, (struct sockaddr *)&a, sizeof a));
    R("18j connect 127.0.0.1:PR");
    T(sendto(c, sbuf, 17, 0, 0, 16));
    R("18j connected: sendto NULL to, tolen 16");
    recv_log("18j   receiver", r, 500, localport(c));
    T(sendto(c, sbuf, 18, 0, (struct sockaddr *)&a, 0));
    R("18j connected: sendto the peer's address, tolen 0");
    recv_log("18j   receiver", r, 500, localport(c));
    {
        struct sockaddr_in o = sa(htonl(INADDR_LOOPBACK), PR + 1);
        T(sendto(c, sbuf, 19, 0, (struct sockaddr *)&o, 0));
        R("18j connected: sendto another address, tolen 0");
        recv_log("18j   receiver", r, 500, localport(c));
    }
    closesocket(c);
    closesocket(r);
}

/* k: database calls after the last WSACleanup. */
static void t18k(void)
{
    int i;
    struct in_addr in;
    char *s;
    for (i = 0; i < 6; i++) {
        T(WSACleanup());
        P("18k WSACleanup #%d: ret %d err %d", i + 1, rv, ev);
        if (rv)
            break;
    }
    T(gethostbyname("localhost"));
    P("18k gethostbyname(\"localhost\"): %s err %d", rv ? "nonnull" : "NULL", ev);
    T(getservbyname("echo", "udp"));
    P("18k getservbyname(\"echo\",\"udp\"): %s err %d", rv ? "nonnull" : "NULL", ev);
    T(getprotobyname("udp"));
    P("18k getprotobyname(\"udp\"): %s err %d", rv ? "nonnull" : "NULL", ev);
    T(inet_addr("1.2.3.4"));
    P("18k inet_addr(\"1.2.3.4\"): %08X err %d", rv, ev);
    in.s_addr = htonl(0x01020304);
    WSASetLastError(0);
    s = inet_ntoa(in);
    ev = WSAGetLastError();
    P("18k inet_ntoa(1.2.3.4): %s \"%s\" err %d", s ? "nonnull" : "NULL", S(s), ev);
}

/* ---- 19: with the network cable unplugged ---- */

/* Whether the command line has /linkdown. */
static int asked_link_down(void)
{
    const char *c = GetCommandLineA();
    const char *word = "/linkdown";
    int i;
    for (; *c; c++) {
        for (i = 0; word[i] && c[i] == word[i]; i++)
            ;
        if (!word[i])
            return 1;
    }
    return 0;
}

/* Section 19 is for a machine whose network cable is unplugged: 86Box
   started with the link down, or the link pulled while 19u waits. The
   addresses of SLiRP's network are written out, since the own address
   may not be on it then. */

static void dotted(char *b, u_long a)
{
    unsigned char *c = (unsigned char *)&a;
    wsprintfA(b, "%d.%d.%d.%d", c[0], c[1], c[2], c[3]);
}

static void t19a(void)
{
    WSADATA d;
    char buf[256], b[32];
    struct hostent *h;
    int i;
    memset(&d, 0xCC, sizeof d);
    d.szDescription[0] = d.szSystemStatus[0] = 0;
    T(WSAStartup(0x0101, &d));
    R("19a WSAStartup(0101)");
    if (rv == 0)
        show_wsadata("19a WSAStartup(0101)", &d);
    memset(buf, 0, sizeof buf);
    T(gethostname(buf, sizeof buf));
    if (!own_name[0])
        lstrcpyA(own_name, buf);
    P("19a gethostname: ret %d err %d len %d", rv, ev, lstrlenA(buf));
    h = (struct hostent *)T(gethostbyname(buf));
    if (!h)
        P("19a gethostbyname(own name): NULL err %d", ev);
    else {
        P("19a gethostbyname(own name): h_name \"%s\" h_length %d", nm(h->h_name), h->h_length);
        for (i = 0; h->h_addr_list[i] && i < 8; i++) {
            u_long a = *(u_long *)h->h_addr_list[i];
            dotted(b, a);
            P("19a   address %s", b);
            if (i == 0) {
                own_addr = a;
                sub_bcast = a | htonl(0xFF);
            }
        }
    }
    h = (struct hostent *)T(gethostbyname("localhost"));
    if (h)
        P("19a gethostbyname(localhost): first address %s",
          (dotted(b, *(u_long *)h->h_addr_list[0]), b));
    else
        P("19a gethostbyname(localhost): NULL err %d", ev);
}

static void t19b(void)
{
    SOCKET s, o;
    s = T(socket(AF_INET, SOCK_DGRAM, 0));
    P("19b socket: %s err %d", s == INVALID_SOCKET ? "INVALID" : "ok", ev);
    bindp(s, INADDR_ANY, 0);
    R("19b bind 0.0.0.0:0");
    show_name("19b getsockname", s, 0);
    o = udp();
    bindp(o, own_addr, 0);
    R("19b bind own:0");
    show_name("19b getsockname own:0", o, 0);
    closesocket(s);
    closesocket(o);
}

static void t19c(void)
{
    struct target {
        const char *name;
        u_long addr;
    } tg[8];
    int n = 0, i, one = 1;
    SOCKET s = udp(), r = udp();
    u_short PR = BASE(19);
    tg[n].name = "10.0.2.77 (no host)";
    tg[n++].addr = inet_addr("10.0.2.77");
    tg[n].name = "10.0.2.2 (gateway)";
    tg[n++].addr = inet_addr("10.0.2.2");
    tg[n].name = "255.255.255.255";
    tg[n++].addr = INADDR_BROADCAST;
    tg[n].name = "10.0.2.255";
    tg[n++].addr = inet_addr("10.0.2.255");
    if (sub_bcast != inet_addr("10.0.2.255")) {
        tg[n].name = "own address | 0.0.0.255";
        tg[n++].addr = sub_bcast;
    }
    if ((own_addr & htonl(0xFFFF0000)) == inet_addr("169.254.0.0")) {
        tg[n].name = "169.254.255.255";
        tg[n++].addr = inet_addr("169.254.255.255");
    }
    tg[n].name = "own address";
    tg[n++].addr = own_addr;
    tg[n].name = "127.0.0.1";
    tg[n++].addr = htonl(INADDR_LOOPBACK);
    bindp(s, INADDR_ANY, 0);
    R("19c bind sender 0.0.0.0:0");
    bindp(r, INADDR_ANY, PR);
    R("19c bind receiver 0.0.0.0:PR");
    T(setsockopt(s, SOL_SOCKET, SO_BROADCAST, (char *)&one, 4));
    R("19c SO_BROADCAST on the sender");
    fill(sbuf, 64, 19);
    for (i = 0; i < n; i++) {
        char l[96];
        DWORD t = now();
        sendto_(s, sbuf, 40 + i, 0, tg[i].addr, PR);
        P("19c sendto %s: ret %d err %d, took %u ms", tg[i].name, rv, ev, now() - t);
        wsprintfA(l, "19c   receiver after %s", tg[i].name);
        recv_log(l, r, 1000, localport(s));
    }
    P("19c anything for the sender: %s", readable(s, 1000) ? "yes" : "no");
    closesocket(s);
    closesocket(r);
}

static void burst_gateway(const char *label, SOCKET s)
{
    int i, ok = 0, wb = 0, other = 0, lasterr = 0;
    DWORD t = now();
    for (i = 0; i < 50; i++) {
        sendto_(s, sbuf, 100, 0, inet_addr("10.0.2.2"), BASE(19) + 1);
        if (rv == 100)
            ok++;
        else if (ev == WSAEWOULDBLOCK)
            wb++;
        else {
            other++;
            lasterr = ev;
        }
    }
    P("19d %s: 50 sendto to 10.0.2.2: %d ok, %d WSAEWOULDBLOCK, %d other (last err %d), %u ms",
      label, ok, wb, other, lasterr, now() - t);
}

static void t19d(void)
{
    SOCKET s = udp(), b = udp();
    u_long on = 1;
    bindp(s, INADDR_ANY, 0);
    fill(sbuf, 100, 19);
    burst_gateway("blocking", s);
    bindp(b, INADDR_ANY, 0);
    ioctlsocket(b, FIONBIO, &on);
    burst_gateway("nonblocking", b);
    P("19d anything for the senders: blocking %s, nonblocking %s",
      readable(s, 500) ? "yes" : "no", readable(b, 500) ? "yes" : "no");
    closesocket(s);
    closesocket(b);
}

/* 19u: waits until the network stops answering. A DNS query goes to
   SLiRP's server 10.0.2.3 every 2 s; two misses in a row count as the
   link being down. With the link down from power-on this ends at once.
   On a machine started with the link up, a visible window says that the
   probe waits, so the link can be pulled from 86Box's menu meanwhile. */
static void t19u(void)
{
    static const unsigned char q[] = {0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 9, 'l', 'o',
                                      'c', 'a', 'l', 'h', 'o', 's', 't', 0, 0, 1, 0, 1};
    SOCKET s = udp();
    HWND w;
    DWORD t = now();
    int miss = 0, polls = 0, answered = 0;
    bindp(s, INADDR_ANY, 0);
    w = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "wsudp 19: waiting for the link to go down",
                        WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 520, 120, 0, 0, 0, 0);
    while (miss < 2 && now() - t < 600000) {
        sendto_(s, (const char *)q, sizeof q, 0, inet_addr("10.0.2.3"), 53);
        if (polls == 0)
            P("19u first DNS query: ret %d err %d", rv, ev);
        polls++;
        if (readable(s, 2000)) {
            drain(s);
            answered++;
            miss = 0;
            if (answered == 1)
                P("19u DNS answered on poll %d", polls);
        } else
            miss++;
        pump(10);
    }
    P("19u link %s after %d polls, %d answered", miss >= 2 ? "down" : "still up", polls,
      answered);
    if (w)
        DestroyWindow(w);
    closesocket(s);
}

static void t19(void)
{
    WSADATA d;
    T(WSAStartup(0x0101, &d));
    R("19 WSAStartup(0101) after 18k's WSACleanup");
    t19u();
    t19a();
    t19b();
    t19c();
    t19d();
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
    DWORD id, start = now();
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
    P("%s: section took %u ms", name, now() - start);
}

void start(void)
{
    WSADATA d;
    InitializeCriticalSection(&logcs);
    CreateDirectoryA("C:\\PRB", 0);
    logf = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, 0);
    timeBeginPeriod(1);
    QueryPerformanceFrequency(&qpf);
    t0 = now();
    P("wsudp: Winsock UDP probe");
    P("GetVersion %08X", GetVersion());
    T(WSAStartup(0x0101, &d));
    R("main WSAStartup(0101)");
    if (rv == 0)
        P("main: wVersion %04X wHighVersion %04X", d.wVersion, d.wHighVersion);
    run("1 WSAStartup", t1, 20000);
    run("2 host names", t2, 20000);
    run("3 result buffers", t3, 20000);
    run("4 protocols and services", t4, 20000);
    run("5 WSACancelAsyncRequest", t5, 30000);
    run("6 bind", t6, 20000);
    run("7 socket options", t7, 20000);
    run("8 ioctlsocket", t8, 20000);
    run("9 loopback traffic", t9, 30000);
    run("10 datagram sizes", t10, 30000);
    run("11 broadcasts", t11, 30000);
    run("12 ARP to a missing host", t12, 180000);
    run("13 connected UDP", t13, 30000);
    run("14 shutdown", t14, 20000);
    run("15 select", t15, 20000);
    run("15b select with tv_sec -1", t15b, 5000);
    run("16 blocking and async receives", t16, 30000);
    run("17 closed sockets and WSACleanup", t17, 20000);
    run("18 start again", t18start, 20000);
    run("18a loopback size limit", t18a, 120000);
    run("18b ports", t18b, 20000);
    run("18c WS2_32 versions", t18c, 20000);
    run("18d buffer sizes and time-outs", t18d, 20000);
    run("18e two sockets on one port", t18e, 30000);
    run("18f loopback and subnet broadcasts", t18f, 20000);
    run("18g gethostbyaddr", t18g, 60000);
    run("18h SO_MAX_MSG_SIZE through WSOCK32", t18h, 20000);
    run("18i SO_PROTOCOL_INFOA", t18i, 20000);
    run("18j sendto on a connected socket", t18j, 20000);
    run("18k after the last WSACleanup", t18k, 20000);
    /* Section 19 waits for the link to go down, so it runs only when
       the command line asks for it with /linkdown. */
    if (asked_link_down())
        run("19 link down", t19, 700000);
    P("total %u ms", now() - t0);
    P("done");
    CloseHandle(logf);
    ExitProcess(0);
}
