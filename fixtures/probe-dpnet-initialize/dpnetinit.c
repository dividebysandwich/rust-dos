/* Probes IDirectPlay8{LobbiedApplication,Peer,Client,Server}::Initialize
 * on Windows 98 SE (DirectX 8.0a / 9.0c) and on rust-dos's built-in
 * DPNET.DLL. Writes C:\DPNETI\DPNETI.TXT and exits.
 *
 * No C runtime: built with Visual Studio 2019's x86 compiler (/NODEFAULTLIB)
 * and subsystem version set to 4.0 by ../probe-kernel32-win98/subsys.py.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#ifndef CLSCTX_INPROC_SERVER
#define CLSCTX_INPROC_SERVER 1
#endif

typedef struct {
    DWORD d1;
    WORD d2, d3;
    BYTE d4[8];
} G;

static const G CLSID_LOBBIED = {0x667955AD, 0x6B3B, 0x43CA, {0xB9,0x49,0xBC,0x69,0xB5,0xBA,0xFF,0x7F}};
static const G IID_LOBBIED   = {0x819074A3, 0x016C, 0x11D3, {0xAE,0x14,0x00,0x60,0x97,0xB0,0x14,0x11}};
static const G CLSID_PEER    = {0x286F484D, 0x375E, 0x4458, {0xA2,0x72,0xB1,0x38,0xE2,0xF8,0x0A,0x6A}};
static const G IID_PEER      = {0x5102DACF, 0x241B, 0x11D3, {0xAE,0xA7,0x00,0x60,0x97,0xB0,0x14,0x11}};
static const G CLSID_CLIENT  = {0x743F1DC6, 0x5ABA, 0x429F, {0x8B,0xDF,0xC5,0x4D,0x03,0x25,0x3D,0xC2}};
static const G IID_CLIENT    = {0x5102DACD, 0x241B, 0x11D3, {0xAE,0xA7,0x00,0x60,0x97,0xB0,0x14,0x11}};
static const G CLSID_SERVER  = {0xDA825E1B, 0x6830, 0x43D7, {0x83,0x5D,0x0B,0x5A,0xD8,0x29,0x56,0xA2}};
static const G IID_SERVER    = {0x5102DACE, 0x241B, 0x11D3, {0xAE,0xA7,0x00,0x60,0x97,0xB0,0x14,0x11}};

typedef HRESULT (WINAPI *CoInitFn)(LPVOID);
typedef void (WINAPI *CoUninitFn)(void);
typedef HRESULT (WINAPI *CoCreateFn)(const G *, void *, DWORD, const G *, void **);
typedef ULONG (WINAPI *ReleaseFn)(void *);
typedef HRESULT (WINAPI *LobbiedInitFn)(void *, void *, void *, DWORD *, DWORD);
typedef HRESULT (WINAPI *PeerInitFn)(void *, void *, void *, DWORD);
typedef HRESULT (WINAPI *CloseFn)(void *, DWORD);

static HANDLE g_log = INVALID_HANDLE_VALUE;
static char g_buf[16384];
static DWORD g_len = 0;

static void puts_log(const char *s) {
    while (*s && g_len + 1 < sizeof(g_buf)) {
        g_buf[g_len++] = *s++;
    }
}

static void puthex(DWORD v) {
    static const char hex[] = "0123456789ABCDEF";
    char tmp[11];
    int i;
    tmp[0] = '0';
    tmp[1] = 'x';
    for (i = 0; i < 8; i++) {
        tmp[2 + i] = hex[(v >> (28 - i * 4)) & 0xF];
    }
    tmp[10] = 0;
    puts_log(tmp);
}

static void flush_log(void) {
    DWORD written = 0;
    if (g_log != INVALID_HANDLE_VALUE && g_len > 0) {
        WriteFile(g_log, g_buf, g_len, &written, NULL);
        g_len = 0;
    }
}

static HRESULT WINAPI msg_handler(void *ctx, DWORD msg, void *buf) {
    (void)ctx;
    (void)msg;
    (void)buf;
    return 0;
}

/* Minimal fs:[0] SEH wrapper without CRT. */
typedef EXCEPTION_DISPOSITION (__cdecl *SehHandlerFn)(
    EXCEPTION_RECORD *, void *, CONTEXT *, void *);

typedef struct {
    void *prev;
    SehHandlerFn handler;
} SehRec;

static DWORD g_saved_esp;
static DWORD g_saved_ebp;
static DWORD g_resume_eip;
static DWORD g_exc_code;
static int g_faulted;

static EXCEPTION_DISPOSITION __cdecl seh_handler(
    EXCEPTION_RECORD *rec, void *frame, CONTEXT *ctx, void *disp)
{
    (void)frame;
    (void)disp;
    g_faulted = 1;
    g_exc_code = rec->ExceptionCode;
    ctx->Eip = g_resume_eip;
    ctx->Esp = g_saved_esp;
    ctx->Ebp = g_saved_ebp;
    return ExceptionContinueExecution;
}

static HRESULT call_lobbied_init(LobbiedInitFn fn, void *obj, void *ctx, void *pfn, DWORD *ph, DWORD flags, int *faulted, DWORD *exc) {
    SehRec rec;
    volatile HRESULT hr = 0;
    void *prev;
    g_faulted = 0;
    g_exc_code = 0;
    rec.handler = seh_handler;
    __asm {
        mov eax, fs:[0]
        mov prev, eax
        mov rec.prev, eax
        lea eax, rec
        mov fs:[0], eax
        mov g_saved_esp, esp
        mov g_saved_ebp, ebp
        mov g_resume_eip, offset l_after
    }
    hr = fn(obj, ctx, pfn, ph, flags);
l_after:
    __asm {
        mov eax, prev
        mov fs:[0], eax
    }
    *faulted = g_faulted;
    *exc = g_exc_code;
    return hr;
}

static HRESULT call_peer_init(PeerInitFn fn, void *obj, void *ctx, void *pfn, DWORD flags, int *faulted, DWORD *exc) {
    SehRec rec;
    volatile HRESULT hr = 0;
    void *prev;
    g_faulted = 0;
    g_exc_code = 0;
    rec.handler = seh_handler;
    __asm {
        mov eax, fs:[0]
        mov prev, eax
        mov rec.prev, eax
        lea eax, rec
        mov fs:[0], eax
        mov g_saved_esp, esp
        mov g_saved_ebp, ebp
        mov g_resume_eip, offset p_after
    }
    hr = fn(obj, ctx, pfn, flags);
p_after:
    __asm {
        mov eax, prev
        mov fs:[0], eax
    }
    *faulted = g_faulted;
    *exc = g_exc_code;
    return hr;
}

static void log_hr(const char *label, HRESULT hr, int faulted, DWORD exc) {
    puts_log(label);
    if (faulted) {
        puts_log(" FAULT=");
        puthex(exc);
    } else {
        puts_log(" HR=");
        puthex((DWORD)hr);
    }
}

static void log_probe_ptr(const char *name, void *ptr) {
    puts_log("ptr ");
    puts_log(name);
    puts_log(" badW=");
    puts_log(IsBadWritePtr(ptr, 4) ? "1" : "0");
    puts_log(" badC=");
    puts_log(IsBadCodePtr((FARPROC)ptr) ? "1" : "0");
    puts_log("\r\n");
}

static void test_lobbied_stays_uninit(
    CoCreateFn co_create,
    const char *name,
    void *pfn,
    DWORD *ph,
    DWORD flags)
{
    void *obj = NULL;
    void **vt;
    HRESULT hr1, hr2;
    int faulted = 0;
    DWORD exc = 0;
    DWORD h = 0x5A5A5A5A;
    hr1 = co_create(&CLSID_LOBBIED, NULL, CLSCTX_INPROC_SERVER, &IID_LOBBIED, &obj);
    if (hr1 != 0 || !obj) {
        log_hr(name, hr1, 0, 0);
        puts_log(" (create failed)\r\n");
        return;
    }
    vt = *(void ***)obj;
    hr1 = call_lobbied_init((LobbiedInitFn)vt[3], obj, NULL, pfn, ph, flags, &faulted, &exc);
    log_hr(name, hr1, faulted, exc);
    if (!faulted) {
        hr2 = call_lobbied_init((LobbiedInitFn)vt[3], obj, NULL, msg_handler, &h, 0, &faulted, &exc);
        log_hr(" then", hr2, faulted, exc);
        puts_log(" h=");
        puthex(h);
        if (!faulted && hr2 == 0) {
            ((CloseFn)vt[9])(obj, 0);
        }
    }
    puts_log("\r\n");
    ((ReleaseFn)vt[2])(obj);
}

static void test_lobbied_case(
    CoCreateFn co_create,
    const char *name,
    void *pfn,
    DWORD *ph,
    int check_ph,
    DWORD flags,
    int pre_init,
    DWORD pre_init_flags)
{
    void *obj = NULL;
    void **vt;
    HRESULT hr;
    int faulted = 0;
    DWORD exc = 0;
    hr = co_create(&CLSID_LOBBIED, NULL, CLSCTX_INPROC_SERVER, &IID_LOBBIED, &obj);
    if (hr != 0 || !obj) {
        log_hr(name, hr, 0, 0);
        puts_log(" (create failed)\r\n");
        return;
    }
    vt = *(void ***)obj;
    if (pre_init) {
        DWORD tmp = 0x11111111;
        call_lobbied_init((LobbiedInitFn)vt[3], obj, NULL, msg_handler, &tmp, pre_init_flags, &faulted, &exc);
        if (faulted) {
            puts_log(name);
            puts_log(" (pre-init faulted)\r\n");
            ((ReleaseFn)vt[2])(obj);
            return;
        }
    }
    if (check_ph) {
        *ph = 0x5A5A5A5A;
    }
    hr = call_lobbied_init((LobbiedInitFn)vt[3], obj, NULL, pfn, ph, flags, &faulted, &exc);
    log_hr(name, hr, faulted, exc);
    if (check_ph) {
        puts_log(" h=");
        puthex(*ph);
    }
    puts_log("\r\n");
    if (!faulted && (hr == 0 || pre_init)) {
        ((CloseFn)vt[9])(obj, 0);
    }
    ((ReleaseFn)vt[2])(obj);
}

static void test_session_iface(
    CoCreateFn co_create,
    const char *prefix,
    const G *clsid,
    const G *iid,
    int close_slot,
    void *res_page)
{
    static const struct {
        const char *label;
        int pfn_kind; /* 0=valid, 1=null, 2=0x1000, 3=res_page, 4=0x200000 */
        DWORD flags;
        int pre_init;
        DWORD pre_init_flags;
    } cases[] = {
        {"pfn=NULL flags=0", 1, 0, 0, 0},
        {"pfn=NULL flags=1", 1, 1, 0, 0},
        {"pfn=0x1000 flags=0", 2, 0, 0, 0},
        {"pfn=0x1000 flags=1", 2, 1, 0, 0},
        {"pfn=res flags=0", 3, 0, 0, 0},
        {"pfn=res flags=1", 3, 1, 0, 0},
        {"pfn=0x200000 flags=0", 4, 0, 0, 0},
        {"pfn=ok flags=2", 0, 2, 0, 0},
        {"pfn=ok flags=3", 0, 3, 0, 0},
        {"pfn=NULL flags=2", 1, 2, 0, 0},
        {"pfn=ok flags=0", 0, 0, 0, 0},
        {"pfn=ok flags=1", 0, 1, 0, 0},
        {"init2 pfn=ok flags=0", 0, 0, 1, 0},
        {"init2 pfn=ok flags=1", 0, 1, 1, 0},
        {"init2 pfn=ok flags=2", 0, 2, 1, 0},
        {"init2 pfn=NULL flags=0", 1, 0, 1, 0},
        {"init2 pfn=0x1000 flags=0", 2, 0, 1, 0},
        {"init2 pfn=res flags=0", 3, 0, 1, 0},
        {"init2f1 pfn=ok flags=0", 0, 0, 1, 1},
        {"init2f1 pfn=ok flags=1", 0, 1, 1, 1},
        {"init2f1 pfn=ok flags=2", 0, 2, 1, 1},
        {"init2f1 pfn=NULL flags=0", 1, 0, 1, 1},
        {"init2f1 pfn=res flags=0", 3, 0, 1, 1},
    };
    int i;
    for (i = 0; i < (int)(sizeof(cases) / sizeof(cases[0])); i++) {
        void *obj = NULL;
        void **vt;
        void *pfn = (cases[i].pfn_kind == 0) ? (void *)msg_handler
                  : (cases[i].pfn_kind == 1) ? NULL
                  : (cases[i].pfn_kind == 2) ? (void *)0x1000
                  : (cases[i].pfn_kind == 3) ? res_page
                  : (void *)0x00200000;
        int faulted = 0;
        DWORD exc = 0;
        HRESULT hr = co_create(clsid, NULL, CLSCTX_INPROC_SERVER, iid, &obj);
        if (hr != 0 || !obj) {
            puts_log(prefix);
            puts_log(" ");
            log_hr(cases[i].label, hr, 0, 0);
            puts_log(" (create failed)\r\n");
            continue;
        }
        vt = *(void ***)obj;
        if (cases[i].pre_init) {
            call_peer_init((PeerInitFn)vt[3], obj, NULL, msg_handler, cases[i].pre_init_flags, &faulted, &exc);
        }
        hr = call_peer_init((PeerInitFn)vt[3], obj, NULL, pfn, cases[i].flags, &faulted, &exc);
        puts_log(prefix);
        puts_log(" ");
        log_hr(cases[i].label, hr, faulted, exc);
        puts_log("\r\n");
        if (!faulted && (hr == 0 || cases[i].pre_init)) {
            ((CloseFn)vt[close_slot])(obj, 0);
        }
        ((ReleaseFn)vt[2])(obj);
    }
}

void start(void) {
    HMODULE ole;
    CoInitFn co_init;
    CoUninitFn co_uninit;
    CoCreateFn co_create;
    DWORD *ro_page;
    DWORD *res_page;
    DWORD old_prot = 0;
    DWORD h = 0;
    HRESULT hr;

    CreateDirectoryA("C:\\DPNETI", NULL);
    g_log = CreateFileA("C:\\DPNETI\\DPNETI.TXT", GENERIC_WRITE, 0, NULL,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);

    puts_log("GetVersion=");
    puthex(GetVersion());
    puts_log("\r\n");

    ole = LoadLibraryA("OLE32.DLL");
    if (!ole) {
        puts_log("LoadLibrary(OLE32.DLL) failed\r\n");
        puts_log("done\r\n");
        flush_log();
        ExitProcess(1);
    }
    co_init = (CoInitFn)GetProcAddress(ole, "CoInitialize");
    co_uninit = (CoUninitFn)GetProcAddress(ole, "CoUninitialize");
    co_create = (CoCreateFn)GetProcAddress(ole, "CoCreateInstance");

    hr = co_init(NULL);
    puts_log("CoInitialize HR=");
    puthex((DWORD)hr);
    puts_log("\r\n");

    ro_page = (DWORD *)VirtualAlloc(NULL, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (ro_page) {
        ro_page[0] = 0x5A5A5A5A;
        VirtualProtect(ro_page, 4096, PAGE_READONLY, &old_prot);
    }
    res_page = (DWORD *)VirtualAlloc(NULL, 4096, MEM_RESERVE, PAGE_NOACCESS);

    log_probe_ptr("0x1000", (void *)0x1000);
    log_probe_ptr("0x200000", (void *)0x00200000);
    log_probe_ptr("ro", ro_page);
    log_probe_ptr("res", res_page);

    /* Fresh Lobbied cases */
    test_lobbied_case(co_create, "lobbied pfn=ok ph=rw flags=0", msg_handler, &h, 1, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=rw flags=1", msg_handler, &h, 1, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=NULL flags=0", msg_handler, NULL, 0, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=NULL flags=1", msg_handler, NULL, 0, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=0x1000 flags=0", msg_handler, (DWORD *)0x1000, 0, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=0x1000 flags=1", msg_handler, (DWORD *)0x1000, 0, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=res flags=0", msg_handler, res_page, 0, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=res flags=1", msg_handler, res_page, 0, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=res flags=2", msg_handler, res_page, 0, 2, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=0x200000 flags=0", msg_handler, (DWORD *)0x00200000, 0, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=0x200000 flags=1", msg_handler, (DWORD *)0x00200000, 0, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=0x200000 flags=2", msg_handler, (DWORD *)0x00200000, 0, 2, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=ro flags=0", msg_handler, ro_page, 0, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=ro flags=1", msg_handler, ro_page, 0, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=NULL ph=rw flags=0", NULL, &h, 1, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=NULL ph=rw flags=1", NULL, &h, 1, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=0x1000 ph=rw flags=0", (void *)0x1000, &h, 1, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=0x1000 ph=rw flags=1", (void *)0x1000, &h, 1, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=res ph=rw flags=0", res_page, &h, 1, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=res ph=rw flags=1", res_page, &h, 1, 1, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=0x200000 ph=rw flags=0", (void *)0x00200000, &h, 1, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=rw flags=2", msg_handler, &h, 1, 2, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=rw flags=3", msg_handler, &h, 1, 3, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=NULL ph=rw flags=2", NULL, &h, 1, 2, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=0x1000 flags=2", msg_handler, (DWORD *)0x1000, 0, 2, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=NULL ph=0x1000 flags=0", NULL, (DWORD *)0x1000, 0, 0, 0, 0);
    test_lobbied_case(co_create, "lobbied pfn=ok ph=ro flags=2", msg_handler, ro_page, 0, 2, 0, 0);

    /* Confirm failing Initialize leaves the object uninitialized */
    test_lobbied_stays_uninit(co_create, "lobbied_after pfn=ok ph=ro flags=0", msg_handler, ro_page, 0);
    test_lobbied_stays_uninit(co_create, "lobbied_after pfn=ok ph=res flags=0", msg_handler, res_page, 0);

    /* Already-initialized Lobbied cases (first init flags=0) */
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=rw flags=0", msg_handler, &h, 1, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=rw flags=1", msg_handler, &h, 1, 1, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=rw flags=2", msg_handler, &h, 1, 2, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=NULL ph=rw flags=0", NULL, &h, 1, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=0x1000 ph=rw flags=0", (void *)0x1000, &h, 1, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=res ph=rw flags=0", res_page, &h, 1, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=0x1000 flags=0", msg_handler, (DWORD *)0x1000, 0, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=res flags=0", msg_handler, res_page, 0, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=0x200000 flags=0", msg_handler, (DWORD *)0x00200000, 0, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=ro flags=0", msg_handler, ro_page, 0, 0, 1, 0);
    test_lobbied_case(co_create, "lobbied2 pfn=ok ph=NULL flags=0", msg_handler, NULL, 0, 0, 1, 0);

    /* Already-initialized Lobbied cases (first init flags=1) */
    test_lobbied_case(co_create, "lobbied2f1 pfn=ok ph=rw flags=0", msg_handler, &h, 1, 0, 1, 1);
    test_lobbied_case(co_create, "lobbied2f1 pfn=ok ph=rw flags=1", msg_handler, &h, 1, 1, 1, 1);
    test_lobbied_case(co_create, "lobbied2f1 pfn=ok ph=rw flags=2", msg_handler, &h, 1, 2, 1, 1);
    test_lobbied_case(co_create, "lobbied2f1 pfn=NULL ph=rw flags=0", NULL, &h, 1, 0, 1, 1);
    test_lobbied_case(co_create, "lobbied2f1 pfn=ok ph=ro flags=0", msg_handler, ro_page, 0, 0, 1, 1);
    test_lobbied_case(co_create, "lobbied2f1 pfn=ok ph=res flags=0", msg_handler, res_page, 0, 0, 1, 1);

    /* Peer, Client, Server cases */
    test_session_iface(co_create, "peer", &CLSID_PEER, &IID_PEER, 24, res_page);
    test_session_iface(co_create, "client", &CLSID_CLIENT, &IID_CLIENT, 14, res_page);
    test_session_iface(co_create, "server", &CLSID_SERVER, &IID_SERVER, 23, res_page);

    puts_log("done\r\n");
    flush_log();
    if (g_log != INVALID_HANDLE_VALUE) {
        CloseHandle(g_log);
    }
    co_uninit();
    ExitProcess(0);
}
