/* Parts A and B of the second probe: global memory and DDE messages
 * between two processes. The poster drives every case. The peer is a
 * window of another process, or (B8) of the poster's own. Commands go to
 * it with SendMessage, which returns only when the peer has done them,
 * so the log's order is the order things happened in.
 */
#include "oleprb.h"
#include "oleprb2.h"
#include <dde.h>
#include <string.h>

#define M_CMD (WM_USER + 200)    /* to the peer: wParam CMD_*, lParam a value */
#define M_HOLD (WM_USER + 201)   /* to the peer: waits for an event */
#define M_PACKED (WM_USER + 202) /* to the peer: lParam is a packed value */

#define M_SYNC (WM_USER + 203)   /* to the peer: signals an event */

#define CMD_BLOCK 1 /* look at ctl's block */
#define CMD_LOOK 2  /* look at the handle lParam */
#define CMD_FREE 3  /* free the handle lParam */
#define CMD_MARK 4  /* change the byte after the pattern */
#define CMD_SEEN 5  /* is the byte changed? */
#define CMD_END 6

#define SMALL 64
#define LARGE 100000
#define MARK 0x5A

/* A DDE data block: the DDEDATA, DDEPOKE or DDEADVISE words, then the
 * pattern and the byte the other end changes.
 */
struct block {
    WORD flags;
    WORD format;
    DWORD pattern;
    BYTE mark;
    BYTE rest[SMALL - 9];
};

static HWND poster;
static DWORD last_msg; /* the last DDE reply the poster got */

static int same(const BYTE *at, DWORD pattern)
{
    return !IsBadReadPtr(at, 4) && *(const DWORD *)at == pattern;
}

/* Logs what this process sees of a handle: its flags and size, and
 * whether the pattern is at `offset` in what GlobalLock gives. `GlobalFlags`
 * of a handle that isn't one is 8000h.
 */
static void look(const char *who, DWORD h, DWORD offset, DWORD pattern)
{
    DWORD flags, size, error;
    BYTE *at;
    SetLastError(0);
    flags = GlobalFlags((HGLOBAL)h);
    error = GetLastError();
    say("%s: handle %08lX GlobalFlags %08lX error %lu", (DWORD)who, h, flags,
        error);
    if (flags == GMEM_INVALID_HANDLE) {
        say("%s: not a block here, not locked", (DWORD)who, 0, 0, 0);
        return;
    }
    SetLastError(0);
    size = GlobalSize((HGLOBAL)h);
    say("%s: GlobalSize %lu error %lu", (DWORD)who, size, GetLastError(), 0);
    SetLastError(0);
    at = (BYTE *)GlobalLock((HGLOBAL)h);
    error = GetLastError();
    if (at == NULL) {
        say("%s: GlobalLock failed, error %lu", (DWORD)who, error, 0, 0);
        return;
    }
    say("%s: GlobalLock %08lX pattern there %d", (DWORD)who, (DWORD)at,
        same(at + offset, pattern), 0);
    GlobalUnlock((HGLOBAL)h);
}

/* The poster's and the peer's view of one handle. */
static void both(DWORD h)
{
    look("poster", h, ctl->offset, ctl->pattern);
    SendMessageA(ctl->peer, M_CMD, CMD_LOOK, h);
}

static void free_it(const char *who, DWORD h)
{
    HGLOBAL r;
    SetLastError(0);
    r = GlobalFree((HGLOBAL)h);
    say("%s: GlobalFree of %08lX gave %08lX error %lu", (DWORD)who, h,
        (DWORD)r, GetLastError());
}

/* Writes the mark in a handle's block, or tells whether it is there. */
static void mark(const char *who, DWORD h, int write)
{
    struct block *b = NULL;
    if (GlobalFlags((HGLOBAL)h) != GMEM_INVALID_HANDLE)
        b = (struct block *)GlobalLock((HGLOBAL)h);
    if (b == NULL || IsBadWritePtr(b, sizeof *b)) {
        say("%s: no block to mark or check (%08lX)", (DWORD)who, h, 0, 0);
        return;
    }
    if (write)
        b->mark = MARK;
    say(write ? "%s: marks %08lX" : "%s: mark in %08lX seen %d", (DWORD)who, h,
        b->mark == MARK, 0);
    GlobalUnlock((HGLOBAL)h);
}

static DWORD make_block(DWORD kind, WORD flags)
{
    struct block *b;
    HGLOBAL h = GlobalAlloc(kind | GMEM_ZEROINIT, sizeof *b);
    b = (struct block *)GlobalLock(h);
    if (b == NULL) {
        say("GlobalAlloc or GlobalLock failed, error %lu", GetLastError(), 0,
            0, 0);
        return 0;
    }
    b->flags = flags;
    b->format = CF_TEXT;
    b->pattern = GetCurrentProcessId() ^ (ctl->seq << 24) ^ 0x00A5C396;
    ctl->pattern = b->pattern;
    ctl->offset = (DWORD)((BYTE *)&b->pattern - (BYTE *)b);
    GlobalUnlock(h);
    ctl->handle = (DWORD)h;
    ctl->got = 0;
    return (DWORD)h;
}

/* Logs a DDE message's lParam: its raw value, and what UnpackDDElParam
 * gives for it.
 */
static void unpack(const char *who, UINT msg, LPARAM lp, UINT *lo, UINT *hi)
{
    UINT l = 0xDEAD, h = 0xDEAD;
    BOOL ok;
    SetLastError(0);
    ok = UnpackDDElParam(msg, lp, &l, &h);
    say("%s: message %03lX lParam %08lX", (DWORD)who, msg, (DWORD)lp, 0);
    say("%s: UnpackDDElParam gave %d, low %08lX high %08lX", (DWORD)who, ok,
        l, h);
    *lo = l;
    *hi = h;
}

static void atom(const char *who, const char *what, UINT a)
{
    char name[100];
    if (a && GlobalGetAtomNameA((ATOM)a, name, sizeof name))
        say("%s: %s atom %04lX \"%s\"", (DWORD)who, (DWORD)what, a,
            (DWORD)name);
    else
        say("%s: %s atom %04lX has no name", (DWORD)who, (DWORD)what, a, 0);
}

/* Posts a DDE message with its lParam packed, and logs both. */
static void post(HWND to, HWND from, UINT msg, UINT lo, UINT hi)
{
    LPARAM lp = PackDDElParam(msg, lo, hi);
    BOOL ok;
    SetLastError(0);
    ok = PostMessageA(to, msg, (WPARAM)from, lp);
    say("posts %03lX, lParam %08lX, PostMessage gave %d error %lu", msg,
        (DWORD)lp, ok, GetLastError());
}

/* The peer's side of a DDE message: looks at it, marks its block, and
 * answers as ctl->reply says. It frees nothing: the poster tells it to.
 */
static void received(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    UINT lo, hi;
    DWORD h;
    WORD status = ctl->reply ? 0x8000 : 0;
    unpack("peer", msg, lp, &lo, &hi);
    switch (msg) {
    case WM_DDE_EXECUTE:
        h = hi;
        break;
    case WM_DDE_REQUEST:
        atom("peer", "item", hi);
        if (!ctl->reply) {
            post((HWND)wp, w, WM_DDE_ACK, 0, hi);
            return;
        }
        h = make_block(GMEM_MOVEABLE | GMEM_DDESHARE, (WORD)ctl->flags);
        say("peer: answers with data %08lX, flags %04lX", h, ctl->flags, 0,
            0);
        post((HWND)wp, w, WM_DDE_DATA, h, hi);
        return;
    case WM_DDE_ACK:
        atom("peer", "item", hi);
        say("peer: ACK status %04lX", lo, 0, 0, 0);
        FreeDDElParam(msg, lp);
        ctl->replied++;
        return;
    default: /* POKE, ADVISE */
        h = lo;
        atom("peer", "item", hi);
        break;
    }
    ctl->got = h;
    say("peer: data handle %08lX, the poster's %08lX", h, ctl->handle, 0, 0);
    look("peer", h, ctl->offset, ctl->pattern);
    mark("peer", h, 1);
    if (msg == WM_DDE_EXECUTE) {
        post((HWND)wp, w, WM_DDE_ACK, status, h);
    } else {
        LPARAM again = ReuseDDElParam(lp, msg, WM_DDE_ACK, status, hi);
        say("peer: ReuseDDElParam gave %08lX", (DWORD)again, 0, 0, 0);
        PostMessageA((HWND)wp, WM_DDE_ACK, (WPARAM)w, again);
    }
}

static LRESULT CALLBACK peer_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    UINT lo, hi;
    ATOM app, topic;
    HANDLE go;
    switch (msg) {
    case M_CMD:
        switch (wp) {
        case CMD_BLOCK:
            say("peer: pointer %08lX readable %d, pattern there %d",
                ctl->address, !IsBadReadPtr((void *)ctl->address, 4),
                same((BYTE *)ctl->address + ctl->offset, ctl->pattern), 0);
            look("peer", ctl->handle, ctl->offset, ctl->pattern);
            break;
        case CMD_LOOK:
            look("peer", (DWORD)lp, ctl->offset, ctl->pattern);
            break;
        case CMD_FREE:
            free_it("peer", (DWORD)lp);
            break;
        case CMD_MARK:
            mark("peer", (DWORD)lp, 1);
            break;
        case CMD_SEEN:
            mark("peer", (DWORD)lp, 0);
            break;
        case CMD_END:
            PostQuitMessage(0);
            break;
        }
        return 1;
    case M_PACKED:
        unpack("peer, not a DDE message", WM_DDE_POKE, lp, &lo, &hi);
        return 1;
    case M_HOLD:
        go = CreateEventA(NULL, FALSE, FALSE, "OlePrbGo");
        if (WaitForSingleObject(go, WAIT_MS) != WAIT_OBJECT_0)
            put("TIMEOUT in the peer's wait");
        CloseHandle(go);
        return 1;
    case M_SYNC:
        signal_event("OlePrbSync");
        return 1;
    case WM_DDE_INITIATE:
        if ((HWND)wp == w)
            return 0;
        atom("peer", "application", LOWORD(lp));
        atom("peer", "topic", HIWORD(lp));
        app = GlobalAddAtomA("OlePrbApp");
        topic = GlobalAddAtomA("OlePrbTopic");
        SendMessageA((HWND)wp, WM_DDE_ACK, (WPARAM)w, MAKELONG(app, topic));
        return 0;
    case WM_DDE_EXECUTE:
    case WM_DDE_POKE:
    case WM_DDE_ADVISE:
    case WM_DDE_REQUEST:
    case WM_DDE_ACK:
        received(w, msg, wp, lp);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

static int initiating;
static UINT reply_lo, reply_hi;

static LRESULT CALLBACK poster_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    switch (msg) {
    case WM_DDE_ACK:
        if (initiating) {
            /* Sent, not posted: its atoms aren't packed. */
            say("poster: ACK sent from %08lX lParam %08lX", (DWORD)wp,
                (DWORD)lp, 0, 0);
            atom("poster", "application", LOWORD(lp));
            atom("poster", "topic", HIWORD(lp));
            GlobalDeleteAtom(LOWORD(lp));
            GlobalDeleteAtom(HIWORD(lp));
            return 0;
        }
        /* fall through */
    case WM_DDE_DATA:
        unpack("poster", msg, lp, &reply_lo, &reply_hi);
        FreeDDElParam(msg, lp);
        last_msg = msg;
        ctl->replied++;
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

/* Handles this thread's messages until ctl->replied passes `n`. */
static int pump(DWORD n)
{
    DWORD start = GetTickCount();
    MSG m;
    while (ctl->replied <= n) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        if (ctl->replied > n)
            break;
        if (GetTickCount() - start > WAIT_MS) {
            put("TIMEOUT waiting for a reply");
            return 0;
        }
        Sleep(10);
    }
    return 1;
}

static HWND window(const char *class, WNDPROC proc)
{
    WNDCLASSA c;
    memset(&c, 0, sizeof c);
    c.lpfnWndProc = proc;
    c.hInstance = GetModuleHandleA(NULL);
    c.lpszClassName = class;
    RegisterClassA(&c);
    return CreateWindowExA(0, class, class, WS_POPUP, 0, 0, 10, 10, NULL,
                           NULL, c.hInstance, NULL);
}

/* The peer process. */
int run_peer(void)
{
    MSG m;
    ctl->peer = window("OlePrbPeer", peer_proc);
    signal_event("OlePrbReady");
    while (GetMessageA(&m, NULL, 0, 0) > 0)
        DispatchMessageA(&m);
    return 0;
}

/* B7's poster: posts a POKE to the peer, and ends at once. */
int run_poker(void)
{
    HWND w = window("OlePrbPoker", poster_proc);
    DWORD h = make_block(GMEM_MOVEABLE | GMEM_DDESHARE, 0x2000);
    post(ctl->peer, w, WM_DDE_POKE, h, GlobalAddAtomA("OlePrbItem"));
    put("poker: ends");
    ExitProcess(0);
    return 0;
}

static void begin(const char *what)
{
    ctl->seq++;
    ctl->reply = REPLY_YES;
    ctl->flags = 0;
    ctl->handle = ctl->got = ctl->address = ctl->size = 0;
    say("== case %s", (DWORD)what, 0, 0, 0);
}

static void finish(void)
{
    put("== case end");
}

static void memory_case(const char *what, DWORD kind, DWORD size)
{
    HGLOBAL h;
    BYTE *at;
    begin(what);
    h = GlobalAlloc(kind | GMEM_ZEROINIT, size);
    at = (BYTE *)GlobalLock(h);
    if (at == NULL) {
        say("GlobalAlloc or GlobalLock failed, error %lu", GetLastError(), 0,
            0, 0);
        return;
    }
    ctl->pattern = GetCurrentProcessId() ^ (ctl->seq << 24) ^ 0x003C69A5;
    ctl->offset = size - 8;
    *(DWORD *)(at + ctl->offset) = ctl->pattern;
    ctl->handle = (DWORD)h;
    ctl->address = (DWORD)at;
    ctl->size = size;
    say("poster: handle %08lX address %08lX, %lu bytes", (DWORD)h, (DWORD)at,
        size, 0);
    /* Locked while the peer looks, so the block can't move. */
    SendMessageA(ctl->peer, M_CMD, CMD_BLOCK, 0);
    GlobalUnlock(h);
    GlobalFree(h);
    finish();
}

static void part_a(void)
{
    memory_case("A fixed, no DDESHARE, 64", GMEM_FIXED, SMALL);
    memory_case("A fixed, DDESHARE, 64", GMEM_FIXED | GMEM_DDESHARE, SMALL);
    memory_case("A moveable, no DDESHARE, 64", GMEM_MOVEABLE, SMALL);
    memory_case("A moveable, DDESHARE, 64", GMEM_MOVEABLE | GMEM_DDESHARE,
                SMALL);
    memory_case("A fixed, no DDESHARE, 100000", GMEM_FIXED, LARGE);
    memory_case("A fixed, DDESHARE, 100000", GMEM_FIXED | GMEM_DDESHARE,
                LARGE);
    memory_case("A moveable, no DDESHARE, 100000", GMEM_MOVEABLE, LARGE);
    memory_case("A moveable, DDESHARE, 100000",
                GMEM_MOVEABLE | GMEM_DDESHARE, LARGE);
}

/* After a reply: did the poster's block get the peer's mark? Then both
 * ends' view of each handle, the free that the documentation asks for,
 * and both ends' view again. `peer_frees` is who frees.
 */
static void after(DWORD h, int peer_frees)
{
    DWORD got = ctl->got;
    mark("poster", h, 0);
    both(h);
    if (got != h && got != 0)
        both(got);
    if (peer_frees)
        SendMessageA(ctl->peer, M_CMD, CMD_FREE, got);
    else
        free_it("poster", h);
    both(h);
    if (got != h && got != 0)
        both(got);
}

/* A message with a data block and the peer's ACK. */
static void data_case(const char *what, UINT msg, DWORD kind, WORD flags,
                      DWORD reply, int peer_frees)
{
    DWORD h, n;
    ATOM item;
    begin(what);
    ctl->reply = reply;
    h = make_block(kind, flags);
    n = ctl->replied;
    item = msg == WM_DDE_EXECUTE ? 0 : GlobalAddAtomA("OlePrbItem");
    say("poster: data handle %08lX flags %04lX, the peer answers %s", h,
        flags, (DWORD)(reply ? "yes" : "no"), 0);
    if (msg == WM_DDE_EXECUTE)
        post(ctl->peer, poster, msg, 0, h);
    else
        post(ctl->peer, poster, msg, h, item);
    if (!pump(n))
        return;
    say("poster: reply %03lX low %08lX high %08lX", last_msg, reply_lo,
        reply_hi, 0);
    after(h, peer_frees);
    finish();
}

/* A REQUEST: the peer answers with data, or a negative ACK. */
static void request_case(const char *what, DWORD reply, WORD flags)
{
    DWORD h, n;
    ATOM item;
    begin(what);
    ctl->reply = reply;
    ctl->flags = flags;
    n = ctl->replied;
    item = GlobalAddAtomA("OlePrbItem");
    post(ctl->peer, poster, WM_DDE_REQUEST, CF_TEXT, item);
    if (!pump(n))
        return;
    say("poster: reply %03lX low %08lX high %08lX", last_msg, reply_lo,
        reply_hi, 0);
    if (last_msg == WM_DDE_DATA) {
        h = reply_lo;
        say("poster: data handle %08lX, the peer's %08lX", h, ctl->handle, 0,
            0);
        look("poster", h, ctl->offset, ctl->pattern);
        mark("poster", h, 1);
        SendMessageA(ctl->peer, M_CMD, CMD_SEEN, ctl->handle);
        if (flags & 0x8000) {
            n = ctl->replied;
            post(ctl->peer, poster, WM_DDE_ACK, 0x8000, reply_hi);
            if (!pump(n))
                return;
        }
        both(h);
        if (ctl->handle != h)
            both(ctl->handle);
        /* fRelease: the receiver, here the poster, frees it. */
        if (flags & 0x2000)
            free_it("poster", h);
        else
            SendMessageA(ctl->peer, M_CMD, CMD_FREE, ctl->handle);
        both(h);
        if (ctl->handle != h)
            both(ctl->handle);
    }
    finish();
}

static void initiate_case(void)
{
    ATOM app, topic;
    begin("B1 INITIATE");
    app = GlobalAddAtomA("OlePrbApp");
    topic = GlobalAddAtomA("OlePrbTopic");
    say("poster: atoms %04lX %04lX", app, topic, 0, 0);
    initiating = 1;
    SendMessageA(ctl->peer, WM_DDE_INITIATE, (WPARAM)poster,
                 MAKELONG(app, topic));
    initiating = 0;
    GlobalDeleteAtom(app);
    GlobalDeleteAtom(topic);
    finish();
}

static void gone_case(void)
{
    HANDLE child, go;
    DWORD n;
    begin("B7 the poster ends before the peer reads its POKE");
    go = CreateEventA(NULL, FALSE, FALSE, "OlePrbGo");
    ResetEvent(go);
    n = ctl->replied;
    PostMessageA(ctl->peer, M_HOLD, 0, 0);
    child = start_self("K");
    if (child == NULL)
        return;
    if (WaitForSingleObject(child, WAIT_MS) != WAIT_OBJECT_0) {
        put("TIMEOUT: the poker didn't end");
        TerminateProcess(child, 95);
    }
    CloseHandle(child);
    put("poster: the poker has ended, the peer goes on");
    SetEvent(go);
    CloseHandle(go);
    /* Posted after the POKE, so the peer handles the POKE first. */
    reset_event("OlePrbSync");
    PostMessageA(ctl->peer, M_SYNC, 0, 0);
    wait_event("OlePrbSync", "the peer to read the POKE");
    say("poster: replies %lu before, %lu now (the poker's window is gone)", n,
        ctl->replied, 0, 0);
    finish();
}

static void pack_case(void)
{
    static const UINT msgs[] = {
        WM_DDE_INITIATE, WM_DDE_TERMINATE, WM_DDE_ADVISE, WM_DDE_UNADVISE,
        WM_DDE_ACK, WM_DDE_DATA, WM_DDE_REQUEST, WM_DDE_POKE,
        WM_DDE_EXECUTE};
    UINT lo, hi;
    LPARAM lp, again;
    BOOL freed;
    int i;
    begin("B9 the DDElParam functions, one process");
    for (i = 0; i < sizeof msgs / sizeof msgs[0]; i++) {
        SetLastError(0);
        lp = PackDDElParam(msgs[i], 0x1234, 0x5678);
        say("message %03lX: PackDDElParam gave %08lX error %lu", msgs[i],
            (DWORD)lp, GetLastError(), 0);
        unpack("poster", msgs[i], lp, &lo, &hi);
        /* Only a packed value is a block to look at. */
        if ((DWORD)lp > 0x10000 && (DWORD)lp != 0x56781234)
            look("packed", (DWORD)lp, 0, 0);
        again = ReuseDDElParam(lp, msgs[i], WM_DDE_ACK, 0x8000, 0x4321);
        say("ReuseDDElParam for an ACK gave %08lX", (DWORD)again, 0, 0, 0);
        unpack("poster", WM_DDE_ACK, again, &lo, &hi);
        SetLastError(0);
        freed = FreeDDElParam(WM_DDE_ACK, again);
        say("FreeDDElParam gave %d error %lu", freed, GetLastError(), 0, 0);
        if ((DWORD)again > 0x10000)
            look("freed", (DWORD)again, 0, 0);
    }
    finish();
}

static void packed_case(void)
{
    LPARAM lp;
    begin("B10 a packed lParam in a message that isn't DDE's");
    lp = PackDDElParam(WM_DDE_POKE, 0x1234, 0x5678);
    say("poster: packed %08lX", (DWORD)lp, 0, 0, 0);
    SendMessageA(ctl->peer, M_PACKED, 0, lp);
    FreeDDElParam(WM_DDE_POKE, lp);
    finish();
}

static void part_b(const char *where)
{
    DWORD shared = GMEM_MOVEABLE | GMEM_DDESHARE;
    say("-- part B, %s", (DWORD)where, 0, 0, 0);
    initiate_case();
    data_case("B2 EXECUTE, positive", WM_DDE_EXECUTE, shared, 0, REPLY_YES,
              0);
    data_case("B2 EXECUTE, negative", WM_DDE_EXECUTE, shared, 0, REPLY_NO,
              0);
    data_case("B3 POKE fRelease, positive", WM_DDE_POKE, shared, 0x2000,
              REPLY_YES, 1);
    data_case("B3 POKE fRelease, negative", WM_DDE_POKE, shared, 0x2000,
              REPLY_NO, 0);
    data_case("B3 POKE no fRelease, positive", WM_DDE_POKE, shared, 0,
              REPLY_YES, 0);
    data_case("B3 POKE no fRelease, negative", WM_DDE_POKE, shared, 0,
              REPLY_NO, 0);
    data_case("B4 ADVISE, positive", WM_DDE_ADVISE, shared, 0x8000,
              REPLY_YES, 1);
    data_case("B4 ADVISE, negative", WM_DDE_ADVISE, shared, 0x8000, REPLY_NO,
              0);
    request_case("B5 REQUEST, data with fRelease and fAckReq", REPLY_YES,
                 0xB000);
    request_case("B5 REQUEST, data with fRelease", REPLY_YES, 0x3000);
    request_case("B5 REQUEST, data with fAckReq", REPLY_YES, 0x9000);
    request_case("B5 REQUEST, negative", REPLY_NO, 0);
    data_case("B6 POKE fRelease, no DDESHARE, positive", WM_DDE_POKE,
              GMEM_MOVEABLE, 0x2000, REPLY_YES, 1);
    data_case("B6 POKE no fRelease, no DDESHARE, positive", WM_DDE_POKE,
              GMEM_MOVEABLE, 0, REPLY_YES, 0);
}

void run_dde(void)
{
    HANDLE peer;
    poster = window("OlePrbPoster", poster_proc);
    reset_event("OlePrbReady");
    peer = start_self("P");
    if (peer == NULL || !wait_event("OlePrbReady", "the peer"))
        return;
    part_a();
    part_b("two processes");
    gone_case();
    pack_case();
    packed_case();
    SendMessageA(ctl->peer, M_CMD, CMD_END, 0);
    if (WaitForSingleObject(peer, WAIT_MS) != WAIT_OBJECT_0) {
        put("TIMEOUT: the peer didn't end");
        TerminateProcess(peer, 96);
    }
    CloseHandle(peer);
    /* B8: the same in one process. */
    ctl->peer = window("OlePrbPeer", peer_proc);
    part_b("B8, one process");
    DestroyWindow(ctl->peer);
    DestroyWindow(poster);
}
