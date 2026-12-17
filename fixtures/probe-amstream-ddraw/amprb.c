/*
 * Win32 probe for AMSTREAM.DLL guest COM IDirectDraw wrapper behaviour
 * (issue #4380 / PR #4381). Writes C:\AMPRB\AMPRB.TXT and ends with "done".
 *
 * No CRT: linked with kernel32.lib ole32.lib ddraw.lib and subsystem 4.0.
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <ddraw.h>

/* ---- minimal logging helpers ---- */
static HANDLE g_log = INVALID_HANDLE_VALUE;

static void log_str(const char *s) {
    DWORD n = 0, written = 0;
    while (s[n]) n++;
    if (g_log != INVALID_HANDLE_VALUE && n > 0)
        WriteFile(g_log, s, n, &written, NULL);
}

static void log_hex(unsigned int v) {
    static const char hex[] = "0123456789ABCDEF";
    char buf[9];
    int i;
    for (i = 7; i >= 0; i--) {
        buf[i] = hex[v & 0xF];
        v >>= 4;
    }
    buf[8] = 0;
    log_str(buf);
}

static void log_u32(unsigned int v) {
    char buf[16];
    int i = 0, j;
    if (v == 0) { log_str("0"); return; }
    while (v > 0) { buf[i++] = (char)('0' + (v % 10)); v /= 10; }
    for (j = i - 1; j >= 0; j--) {
        char c[2]; c[0] = buf[j]; c[1] = 0; log_str(c);
    }
}

static void log_guid(const GUID *g) {
    static const char hex[] = "0123456789ABCDEF";
    char b[3];
    int i;
    if (!g) { log_str("NULL"); return; }
    log_str("{");
    log_hex(g->Data1);
    log_str("-");
    b[0] = hex[(g->Data2 >> 12) & 0xF]; b[1] = hex[(g->Data2 >> 8) & 0xF]; b[2] = 0; log_str(b);
    b[0] = hex[(g->Data2 >> 4) & 0xF];  b[1] = hex[g->Data2 & 0xF]; log_str(b);
    log_str("-");
    b[0] = hex[(g->Data3 >> 12) & 0xF]; b[1] = hex[(g->Data3 >> 8) & 0xF]; log_str(b);
    b[0] = hex[(g->Data3 >> 4) & 0xF];  b[1] = hex[g->Data3 & 0xF]; log_str(b);
    log_str("-");
    for (i = 0; i < 8; i++) {
        if (i == 2) log_str("-");
        b[0] = hex[(g->Data4[i] >> 4) & 0xF]; b[1] = hex[g->Data4[i] & 0xF]; log_str(b);
    }
    log_str("}");
}

static void log_nl(void) {
    log_str("\r\n");
    if (g_log != INVALID_HANDLE_VALUE) FlushFileBuffers(g_log);
}

static int guid_eq(const GUID *a, const GUID *b) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    int i;
    for (i = 0; i < 16; i++) if (x[i] != y[i]) return 0;
    return 1;
}

static void zero_mem(void *p, unsigned int n) {
    unsigned char *b = (unsigned char *)p;
    unsigned int i;
    for (i = 0; i < n; i++) b[i] = 0;
}

/* ---- GUIDs ---- */
static const GUID MY_CLSID_AMMultiMediaStream =
    {0x49C47CE5, 0x9BA4, 0x11D0, {0x82, 0x12, 0x00, 0xC0, 0x4F, 0xC3, 0x2C, 0x45}};
static const GUID MY_IID_IAMMultiMediaStream =
    {0xBEBE595C, 0x9A6F, 0x11D0, {0x8F, 0xDE, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D}};
static const GUID MY_IID_IDirectDrawMediaStream =
    {0xF4104FCE, 0x9A70, 0x11D0, {0x8F, 0xDE, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D}};
static const GUID MY_MSPID_PrimaryVideo =
    {0xA35FF56A, 0x9FDA, 0x11D0, {0x8F, 0xDF, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D}};
static const GUID MY_IID_IUnknown =
    {0x00000000, 0x0000, 0x0000, {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID MY_IID_IDirectDraw =
    {0x6C14DB80, 0xA733, 0x11CE, {0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60}};

/* ---- Minimal COM vtables for IAMMultiMediaStream & IDirectDrawMediaStream ---- */
typedef struct IAMMMS IAMMMS;
typedef struct {
    HRESULT (STDMETHODCALLTYPE *QueryInterface)(IAMMMS*, REFIID, void**);
    ULONG   (STDMETHODCALLTYPE *AddRef)(IAMMMS*);
    ULONG   (STDMETHODCALLTYPE *Release)(IAMMMS*);
    HRESULT (STDMETHODCALLTYPE *GetInformation)(IAMMMS*, DWORD*, DWORD*);
    HRESULT (STDMETHODCALLTYPE *GetMediaStream)(IAMMMS*, const GUID*, void**);
    HRESULT (STDMETHODCALLTYPE *EnumMediaStreams)(IAMMMS*, long, void**);
    HRESULT (STDMETHODCALLTYPE *GetState)(IAMMMS*, DWORD*);
    HRESULT (STDMETHODCALLTYPE *SetState)(IAMMMS*, DWORD);
    HRESULT (STDMETHODCALLTYPE *GetTime)(IAMMMS*, LONGLONG*);
    HRESULT (STDMETHODCALLTYPE *GetDuration)(IAMMMS*, LONGLONG*);
    HRESULT (STDMETHODCALLTYPE *Seek)(IAMMMS*, LONGLONG);
    HRESULT (STDMETHODCALLTYPE *GetEndOfStreamEventHandle)(IAMMMS*, HANDLE*);
    HRESULT (STDMETHODCALLTYPE *Initialize)(IAMMMS*, DWORD, DWORD, void*);
    HRESULT (STDMETHODCALLTYPE *GetFilterGraph)(IAMMMS*, void**);
    HRESULT (STDMETHODCALLTYPE *GetFilter)(IAMMMS*, void**);
    HRESULT (STDMETHODCALLTYPE *AddMediaStream)(IAMMMS*, IUnknown*, const GUID*, DWORD, void**);
    HRESULT (STDMETHODCALLTYPE *OpenFile)(IAMMMS*, LPCWSTR, DWORD);
} IAMMMS_Vtbl;
struct IAMMMS { IAMMMS_Vtbl *vt; };

typedef struct IDDMS IDDMS;
typedef struct {
    HRESULT (STDMETHODCALLTYPE *QueryInterface)(IDDMS*, REFIID, void**);
    ULONG   (STDMETHODCALLTYPE *AddRef)(IDDMS*);
    ULONG   (STDMETHODCALLTYPE *Release)(IDDMS*);
    HRESULT (STDMETHODCALLTYPE *GetMultiMediaStream)(IDDMS*, void**);
    HRESULT (STDMETHODCALLTYPE *GetInformation)(IDDMS*, GUID*, DWORD*);
    HRESULT (STDMETHODCALLTYPE *SetSameFormat)(IDDMS*, void*, DWORD);
    HRESULT (STDMETHODCALLTYPE *AllocateSample)(IDDMS*, DWORD, void**);
    HRESULT (STDMETHODCALLTYPE *CreateSharedSample)(IDDMS*, void*, DWORD, void**);
    HRESULT (STDMETHODCALLTYPE *SendEndOfStream)(IDDMS*, DWORD);
    HRESULT (STDMETHODCALLTYPE *GetFormat)(IDDMS*, DDSURFACEDESC*, void**, DDSURFACEDESC*, DWORD*);
    HRESULT (STDMETHODCALLTYPE *SetFormat)(IDDMS*, const DDSURFACEDESC*, void*);
    HRESULT (STDMETHODCALLTYPE *GetDirectDraw)(IDDMS*, IDirectDraw**);
    HRESULT (STDMETHODCALLTYPE *SetDirectDraw)(IDDMS*, IDirectDraw*);
    HRESULT (STDMETHODCALLTYPE *CreateSample)(IDDMS*, IDirectDrawSurface*, const RECT*, DWORD, void**);
    HRESULT (STDMETHODCALLTYPE *GetTimePerFrame)(IDDMS*, LONGLONG*);
} IDDMS_Vtbl;
struct IDDMS { IDDMS_Vtbl *vt; };

/* ---- Logging guest COM IDirectDraw wrapper ---- */
typedef struct DDWrap DDWrap;
struct DDWrap {
    void **vt;
    const char *name;
    ULONG refs;
    int mode; /* 0 = normal IDirectDraw wrapper, 1 = E_FAIL, 2 = S_OK+NULL, 3 = E_NOINTERFACE */
    IDirectDraw *real_dd;
};

static HRESULT STDMETHODCALLTYPE wrap_qi(DDWrap *self, REFIID riid, void **ppv) {
    log_str("  ["); log_str(self->name); log_str(".QI] iid="); log_guid(riid);
    if (self->mode == 1) {
        if (ppv) *ppv = NULL;
        log_str(" -> E_FAIL\r\n");
        return E_FAIL;
    }
    if (self->mode == 2) {
        if (ppv) *ppv = NULL;
        log_str(" -> S_OK(NULL)\r\n");
        return S_OK;
    }
    if (self->mode == 3) {
        if (ppv) *ppv = NULL;
        log_str(" -> E_NOINTERFACE\r\n");
        return E_NOINTERFACE;
    }
    if (guid_eq(riid, &MY_IID_IUnknown) || guid_eq(riid, &MY_IID_IDirectDraw)) {
        self->refs++;
        if (ppv) *ppv = self;
        log_str(" -> S_OK refs="); log_u32(self->refs); log_nl();
        return S_OK;
    }
    if (ppv) *ppv = NULL;
    log_str(" -> E_NOINTERFACE\r\n");
    return E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE wrap_addref(DDWrap *self) {
    self->refs++;
    log_str("  ["); log_str(self->name); log_str(".AddRef] refs="); log_u32(self->refs); log_nl();
    return self->refs;
}

static ULONG STDMETHODCALLTYPE wrap_release(DDWrap *self) {
    if (self->refs > 0) self->refs--;
    log_str("  ["); log_str(self->name); log_str(".Release] refs="); log_u32(self->refs); log_nl();
    return self->refs;
}

static HRESULT STDMETHODCALLTYPE wrap_compact(DDWrap *s) { return s->real_dd->lpVtbl->Compact(s->real_dd); }
static HRESULT STDMETHODCALLTYPE wrap_create_clipper(DDWrap *s, DWORD f, LPDIRECTDRAWCLIPPER *o, IUnknown *u) { return s->real_dd->lpVtbl->CreateClipper(s->real_dd, f, o, u); }
static HRESULT STDMETHODCALLTYPE wrap_create_palette(DDWrap *s, DWORD f, LPPALETTEENTRY p, LPDIRECTDRAWPALETTE *o, IUnknown *u) { return s->real_dd->lpVtbl->CreatePalette(s->real_dd, f, p, o, u); }
static HRESULT STDMETHODCALLTYPE wrap_dup_surf(DDWrap *s, LPDIRECTDRAWSURFACE a, LPDIRECTDRAWSURFACE *b) { return s->real_dd->lpVtbl->DuplicateSurface(s->real_dd, a, b); }
static HRESULT STDMETHODCALLTYPE wrap_enum_modes(DDWrap *s, DWORD a, LPDDSURFACEDESC b, LPVOID c, LPDDENUMMODESCALLBACK d) { return s->real_dd->lpVtbl->EnumDisplayModes(s->real_dd, a, b, c, d); }
static HRESULT STDMETHODCALLTYPE wrap_enum_surfs(DDWrap *s, DWORD a, LPDDSURFACEDESC b, LPVOID c, LPDDENUMSURFACESCALLBACK d) { return s->real_dd->lpVtbl->EnumSurfaces(s->real_dd, a, b, c, d); }
static HRESULT STDMETHODCALLTYPE wrap_flip_gdi(DDWrap *s) { return s->real_dd->lpVtbl->FlipToGDISurface(s->real_dd); }
static HRESULT STDMETHODCALLTYPE wrap_get_fourcc(DDWrap *s, LPDWORD a, LPDWORD b) { return s->real_dd->lpVtbl->GetFourCCCodes(s->real_dd, a, b); }
static HRESULT STDMETHODCALLTYPE wrap_get_gdi(DDWrap *s, LPDIRECTDRAWSURFACE *a) { return s->real_dd->lpVtbl->GetGDISurface(s->real_dd, a); }
static HRESULT STDMETHODCALLTYPE wrap_get_freq(DDWrap *s, LPDWORD a) { return s->real_dd->lpVtbl->GetMonitorFrequency(s->real_dd, a); }
static HRESULT STDMETHODCALLTYPE wrap_get_scan(DDWrap *s, LPDWORD a) { return s->real_dd->lpVtbl->GetScanLine(s->real_dd, a); }
static HRESULT STDMETHODCALLTYPE wrap_get_vblank(DDWrap *s, LPBOOL a) { return s->real_dd->lpVtbl->GetVerticalBlankStatus(s->real_dd, a); }
static HRESULT STDMETHODCALLTYPE wrap_init_dd(DDWrap *s, GUID *a) { return s->real_dd->lpVtbl->Initialize(s->real_dd, a); }
static HRESULT STDMETHODCALLTYPE wrap_restore(DDWrap *s) { return s->real_dd->lpVtbl->RestoreDisplayMode(s->real_dd); }
static HRESULT STDMETHODCALLTYPE wrap_set_coop(DDWrap *s, HWND a, DWORD b) { return s->real_dd->lpVtbl->SetCooperativeLevel(s->real_dd, a, b); }
static HRESULT STDMETHODCALLTYPE wrap_set_mode(DDWrap *s, DWORD a, DWORD b, DWORD c) { return s->real_dd->lpVtbl->SetDisplayMode(s->real_dd, a, b, c); }
static HRESULT STDMETHODCALLTYPE wrap_wait_vb(DDWrap *s, DWORD a, HANDLE b) { return s->real_dd->lpVtbl->WaitForVerticalBlank(s->real_dd, a, b); }

static HRESULT STDMETHODCALLTYPE wrap_create_surface(
    DDWrap *self, LPDDSURFACEDESC desc, LPDIRECTDRAWSURFACE *out, IUnknown *unk
) {
    HRESULT hr;
    log_str("  ["); log_str(self->name); log_str(".CreateSurface] unk="); log_hex((unsigned int)unk);
    if (desc) {
        log_str(" size="); log_u32(desc->dwSize);
        log_str(" flags="); log_hex(desc->dwFlags);
        log_str(" w="); log_u32(desc->dwWidth);
        log_str(" h="); log_u32(desc->dwHeight);
        log_str(" caps="); log_hex(desc->ddsCaps.dwCaps);
        log_str(" pf_flags="); log_hex(desc->ddpfPixelFormat.dwFlags);
        log_str(" pf_bpp="); log_u32(desc->ddpfPixelFormat.dwRGBBitCount);
    }
    hr = self->real_dd->lpVtbl->CreateSurface(self->real_dd, desc, out, unk);
    log_str(" -> hr="); log_hex((unsigned int)hr); log_nl();
    return hr;
}

static HRESULT STDMETHODCALLTYPE wrap_get_caps(DDWrap *self, LPDDCAPS hal, LPDDCAPS hel) {
    HRESULT hr = self->real_dd->lpVtbl->GetCaps(self->real_dd, hal, hel);
    log_str("  ["); log_str(self->name); log_str(".GetCaps] -> hr="); log_hex((unsigned int)hr); log_nl();
    return hr;
}

static HRESULT STDMETHODCALLTYPE wrap_get_display_mode(DDWrap *self, LPDDSURFACEDESC desc) {
    HRESULT hr = self->real_dd->lpVtbl->GetDisplayMode(self->real_dd, desc);
    log_str("  ["); log_str(self->name); log_str(".GetDisplayMode] -> hr="); log_hex((unsigned int)hr); log_nl();
    return hr;
}

static void *g_vt[24];

static void init_vt(void) {
    g_vt[0]  = (void *)wrap_qi;
    g_vt[1]  = (void *)wrap_addref;
    g_vt[2]  = (void *)wrap_release;
    g_vt[3]  = (void *)wrap_compact;
    g_vt[4]  = (void *)wrap_create_clipper;
    g_vt[5]  = (void *)wrap_create_palette;
    g_vt[6]  = (void *)wrap_create_surface;
    g_vt[7]  = (void *)wrap_dup_surf;
    g_vt[8]  = (void *)wrap_enum_modes;
    g_vt[9]  = (void *)wrap_enum_surfs;
    g_vt[10] = (void *)wrap_flip_gdi;
    g_vt[11] = (void *)wrap_get_caps;
    g_vt[12] = (void *)wrap_get_display_mode;
    g_vt[13] = (void *)wrap_get_fourcc;
    g_vt[14] = (void *)wrap_get_gdi;
    g_vt[15] = (void *)wrap_get_freq;
    g_vt[16] = (void *)wrap_get_scan;
    g_vt[17] = (void *)wrap_get_vblank;
    g_vt[18] = (void *)wrap_init_dd;
    g_vt[19] = (void *)wrap_restore;
    g_vt[20] = (void *)wrap_set_coop;
    g_vt[21] = (void *)wrap_set_mode;
    g_vt[22] = (void *)wrap_wait_vb;
}

/* ---- Write a tiny 32x32 24-bit 2-frame uncompressed AVI to C:\AMPRB\CLIP.AVI ---- */
static void put32(unsigned char *p, unsigned int v) {
    p[0] = (unsigned char)(v & 0xFF);
    p[1] = (unsigned char)((v >> 8) & 0xFF);
    p[2] = (unsigned char)((v >> 16) & 0xFF);
    p[3] = (unsigned char)((v >> 24) & 0xFF);
}
static void put16(unsigned char *p, unsigned short v) {
    p[0] = (unsigned char)(v & 0xFF);
    p[1] = (unsigned char)((v >> 8) & 0xFF);
}
static void put4(unsigned char *p, const char *s) {
    p[0] = (unsigned char)s[0]; p[1] = (unsigned char)s[1];
    p[2] = (unsigned char)s[2]; p[3] = (unsigned char)s[3];
}

static void write_clip_avi(void) {
    /* 32x32x3 = 3072 bytes per frame, 2 frames */
    static unsigned char buf[256 + 2 * (8 + 3072)];
    unsigned int pos = 0, hdrl_sz_pos, strl_sz_pos, movi_sz_pos;
    int f, i;
    HANDLE h;
    DWORD w = 0;

    zero_mem(buf, sizeof(buf));
    put4(buf + pos, "RIFF"); pos += 4;
    pos += 4; /* riff size */
    put4(buf + pos, "AVI "); pos += 4;

    /* LIST hdrl */
    put4(buf + pos, "LIST"); pos += 4;
    hdrl_sz_pos = pos; pos += 4;
    put4(buf + pos, "hdrl"); pos += 4;

    /* avih (56 bytes) */
    put4(buf + pos, "avih"); pos += 4;
    put32(buf + pos, 56); pos += 4;
    put32(buf + pos, 40000);      /* dwMicroSecPerFrame (25 fps) */
    put32(buf + pos + 16, 2);     /* dwTotalFrames */
    put32(buf + pos + 24, 1);     /* dwStreams */
    put32(buf + pos + 28, 3072);  /* dwSuggestedBufferSize */
    put32(buf + pos + 32, 32);    /* dwWidth */
    put32(buf + pos + 36, 32);    /* dwHeight */
    pos += 56;

    /* LIST strl */
    put4(buf + pos, "LIST"); pos += 4;
    strl_sz_pos = pos; pos += 4;
    put4(buf + pos, "strl"); pos += 4;

    /* strh (56 bytes) */
    put4(buf + pos, "strh"); pos += 4;
    put32(buf + pos, 56); pos += 4;
    put4(buf + pos, "vids");
    put4(buf + pos + 4, "DIB ");
    put32(buf + pos + 20, 1);     /* dwScale */
    put32(buf + pos + 24, 25);    /* dwRate */
    put32(buf + pos + 32, 2);     /* dwLength */
    put32(buf + pos + 36, 3072);  /* dwSuggestedBufferSize */
    put16(buf + pos + 52, 32);    /* rcFrame.right */
    put16(buf + pos + 54, 32);    /* rcFrame.bottom */
    pos += 56;

    /* strf (BITMAPINFOHEADER, 40 bytes) */
    put4(buf + pos, "strf"); pos += 4;
    put32(buf + pos, 40); pos += 4;
    put32(buf + pos, 40);         /* biSize */
    put32(buf + pos + 4, 32);     /* biWidth */
    put32(buf + pos + 8, 32);     /* biHeight */
    put16(buf + pos + 12, 1);     /* biPlanes */
    put16(buf + pos + 14, 24);    /* biBitCount */
    put32(buf + pos + 20, 3072);  /* biSizeImage */
    pos += 40;

    put32(buf + strl_sz_pos, pos - strl_sz_pos - 4);
    put32(buf + hdrl_sz_pos, pos - hdrl_sz_pos - 4);

    /* LIST movi */
    put4(buf + pos, "LIST"); pos += 4;
    movi_sz_pos = pos; pos += 4;
    put4(buf + pos, "movi"); pos += 4;
    for (f = 0; f < 2; f++) {
        put4(buf + pos, "00db"); pos += 4;
        put32(buf + pos, 3072); pos += 4;
        for (i = 0; i < 32 * 32; i++) {
            buf[pos + i * 3 + 0] = (f == 1) ? 0xFF : 0x00;
            buf[pos + i * 3 + 1] = 0x00;
            buf[pos + i * 3 + 2] = (f == 0) ? 0xFF : 0x00;
        }
        pos += 3072;
    }
    put32(buf + movi_sz_pos, pos - movi_sz_pos - 4);
    put32(buf + 4, pos - 8);

    h = CreateFileA("C:\\AMPRB\\CLIP.AVI", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (h != INVALID_HANDLE_VALUE) {
        WriteFile(h, buf, pos, &w, NULL);
        CloseHandle(h);
    }
}

void __stdcall start(void) {
    HRESULT hr;
    IDirectDraw *real_dd = NULL;
    IAMMMS *mms = NULL;
    IUnknown *stream = NULL;
    IDDMS *ddstream = NULL;
    IDirectDraw *out_dd = NULL;
    IUnknown *sample1 = NULL, *sample2 = NULL;
    DDWrap bad_fail, bad_null, bad_noif, w1, w2;
    DDSURFACEDESC fmt;
    static const WCHAR wpath[] = L"C:\\AMPRB\\CLIP.AVI";

    CreateDirectoryA("C:\\AMPRB", NULL);
    g_log = CreateFileA("C:\\AMPRB\\AMPRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    log_str("GetVersion "); log_hex(GetVersion()); log_nl();

    write_clip_avi();
    init_vt();

    hr = CoInitialize(NULL);
    log_str("CoInitialize hr="); log_hex((unsigned int)hr); log_nl();

    hr = DirectDrawCreate(NULL, &real_dd, NULL);
    log_str("DirectDrawCreate hr="); log_hex((unsigned int)hr); log_nl();
    if (SUCCEEDED(hr) && real_dd) {
        hr = real_dd->lpVtbl->SetCooperativeLevel(real_dd, NULL, DDSCL_NORMAL);
        log_str("SetCooperativeLevel hr="); log_hex((unsigned int)hr); log_nl();
    }

    bad_fail.vt = g_vt; bad_fail.name = "BAD_FAIL"; bad_fail.refs = 1; bad_fail.mode = 1; bad_fail.real_dd = real_dd;
    bad_null.vt = g_vt; bad_null.name = "BAD_NULL"; bad_null.refs = 1; bad_null.mode = 2; bad_null.real_dd = real_dd;
    bad_noif.vt = g_vt; bad_noif.name = "BAD_NOIF"; bad_noif.refs = 1; bad_noif.mode = 3; bad_noif.real_dd = real_dd;
    w1.vt = g_vt; w1.name = "W1"; w1.refs = 1; w1.mode = 0; w1.real_dd = real_dd;
    w2.vt = g_vt; w2.name = "W2"; w2.refs = 1; w2.mode = 0; w2.real_dd = real_dd;

    hr = CoCreateInstance(&MY_CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER, &MY_IID_IAMMultiMediaStream, (void **)&mms);
    log_str("CoCreateInstance(MMS) hr="); log_hex((unsigned int)hr); log_nl();
    if (FAILED(hr) || !mms) goto finish;

    hr = mms->vt->Initialize(mms, 0, 0, NULL);
    log_str("Initialize hr="); log_hex((unsigned int)hr); log_nl();

    /* A1: AddMediaStream error cases (each on a fresh MMS instance) */
    log_str("--- A1: AddMediaStream error cases ---\r\n");
    {
        IAMMMS *m1 = NULL;
        hr = CoCreateInstance(&MY_CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER, &MY_IID_IAMMultiMediaStream, (void **)&m1);
        if (SUCCEEDED(hr) && m1) {
            m1->vt->Initialize(m1, 0, 0, NULL);
            hr = m1->vt->AddMediaStream(m1, (IUnknown *)&bad_fail, &MY_MSPID_PrimaryVideo, 0, NULL);
            log_str("A1.fail hr="); log_hex((unsigned int)hr); log_nl();
            m1->vt->Release(m1);
        }
    }
    {
        IAMMMS *m2 = NULL;
        hr = CoCreateInstance(&MY_CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER, &MY_IID_IAMMultiMediaStream, (void **)&m2);
        if (SUCCEEDED(hr) && m2) {
            m2->vt->Initialize(m2, 0, 0, NULL);
            hr = m2->vt->AddMediaStream(m2, (IUnknown *)&bad_noif, &MY_MSPID_PrimaryVideo, 0, NULL);
            log_str("A1.noif hr="); log_hex((unsigned int)hr); log_nl();
            m2->vt->Release(m2);
        }
    }

    /* A2: AddMediaStream with W1 + duplicate check */
    log_str("--- A2: AddMediaStream(W1) + duplicate ---\r\n");
    hr = mms->vt->AddMediaStream(mms, (IUnknown *)&w1, &MY_MSPID_PrimaryVideo, 0, NULL);
    log_str("A2.add hr="); log_hex((unsigned int)hr); log_str(" w1.refs="); log_u32(w1.refs); log_nl();

    hr = mms->vt->AddMediaStream(mms, (IUnknown *)&w2, &MY_MSPID_PrimaryVideo, 0, NULL);
    log_str("A2.dup hr="); log_hex((unsigned int)hr); log_str(" w2.refs="); log_u32(w2.refs); log_nl();

    /* OpenFile + GetMediaStream + QI(IDirectDrawMediaStream) */
    hr = mms->vt->OpenFile(mms, wpath, 0);
    log_str("OpenFile hr="); log_hex((unsigned int)hr); log_nl();

    hr = mms->vt->GetMediaStream(mms, &MY_MSPID_PrimaryVideo, (void **)&stream);
    log_str("GetMediaStream hr="); log_hex((unsigned int)hr); log_nl();
    if (FAILED(hr) || !stream) goto finish;

    hr = stream->lpVtbl->QueryInterface(stream, &MY_IID_IDirectDrawMediaStream, (void **)&ddstream);
    log_str("QI(DDStream) hr="); log_hex((unsigned int)hr); log_nl();
    if (FAILED(hr) || !ddstream) goto finish;

    /* A3: GetDirectDraw & SetDirectDraw */
    log_str("--- A3: GetDirectDraw & SetDirectDraw ---\r\n");
    hr = ddstream->vt->GetDirectDraw(ddstream, NULL);
    log_str("A3.get_null hr="); log_hex((unsigned int)hr); log_nl();

    out_dd = NULL;
    hr = ddstream->vt->GetDirectDraw(ddstream, &out_dd);
    log_str("A3.get hr="); log_hex((unsigned int)hr);
    log_str(" same="); log_u32(out_dd == (IDirectDraw *)&w1 ? 1 : 0);
    log_str(" w1.refs="); log_u32(w1.refs); log_nl();
    if (out_dd) out_dd->lpVtbl->Release(out_dd);

    hr = ddstream->vt->SetDirectDraw(ddstream, (IDirectDraw *)&w2);
    log_str("A3.set_w2 hr="); log_hex((unsigned int)hr);
    log_str(" w1.refs="); log_u32(w1.refs);
    log_str(" w2.refs="); log_u32(w2.refs); log_nl();

    hr = ddstream->vt->SetDirectDraw(ddstream, NULL);
    log_str("A3.set_null hr="); log_hex((unsigned int)hr);
    log_str(" w2.refs="); log_u32(w2.refs); log_nl();

    out_dd = (IDirectDraw *)0xDEADBEEF;
    hr = ddstream->vt->GetDirectDraw(ddstream, &out_dd);
    log_str("A3.get_after_null hr="); log_hex((unsigned int)hr);
    log_str(" is_null="); log_u32(out_dd == NULL ? 1 : 0); log_nl();
    if (out_dd && out_dd != (IDirectDraw *)0xDEADBEEF) out_dd->lpVtbl->Release(out_dd);

    hr = ddstream->vt->SetDirectDraw(ddstream, (IDirectDraw *)&w1);
    log_str("A3.set_w1 hr="); log_hex((unsigned int)hr);
    log_str(" w1.refs="); log_u32(w1.refs); log_nl();

    /* A4: CreateSample(NULL) before & after SetFormat + SetDirectDraw while samples > 0 */
    log_str("--- A4: CreateSample(NULL) & SetDirectDraw with samples ---\r\n");
    hr = ddstream->vt->CreateSample(ddstream, NULL, NULL, 0, (void **)&sample1);
    log_str("A4.sample_before_setfmt hr="); log_hex((unsigned int)hr); log_nl();

    hr = ddstream->vt->SetDirectDraw(ddstream, (IDirectDraw *)&w1);
    log_str("A4.set_same_with_sample hr="); log_hex((unsigned int)hr);
    log_str(" w1.refs="); log_u32(w1.refs); log_nl();

    hr = ddstream->vt->SetDirectDraw(ddstream, (IDirectDraw *)&w2);
    log_str("A4.set_diff_with_sample hr="); log_hex((unsigned int)hr);
    log_str(" w1.refs="); log_u32(w1.refs);
    log_str(" w2.refs="); log_u32(w2.refs); log_nl();

    /* Note: SetDirectDraw(NULL) with samples > 0 crashes Win98SE AMSTREAM.DLL
     * (NULL deref in QueryInterface(IID_IUnknown)), so it is omitted here. */

    if (sample1) { sample1->lpVtbl->Release(sample1); sample1 = NULL; }

    zero_mem(&fmt, sizeof(fmt));
    fmt.dwSize = sizeof(fmt);
    fmt.dwFlags = DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    fmt.dwWidth = 32;
    fmt.dwHeight = 32;
    fmt.ddpfPixelFormat.dwSize = sizeof(DDPIXELFORMAT);
    fmt.ddpfPixelFormat.dwFlags = DDPF_RGB;
    fmt.ddpfPixelFormat.dwRGBBitCount = 16;
    fmt.ddpfPixelFormat.dwRBitMask = 0xF800;
    fmt.ddpfPixelFormat.dwGBitMask = 0x07E0;
    fmt.ddpfPixelFormat.dwBBitMask = 0x001F;
    hr = ddstream->vt->SetFormat(ddstream, &fmt, NULL);
    log_str("A4.set_format hr="); log_hex((unsigned int)hr); log_nl();

    hr = ddstream->vt->CreateSample(ddstream, NULL, NULL, 0, (void **)&sample2);
    log_str("A4.sample_after_setfmt hr="); log_hex((unsigned int)hr); log_nl();
    if (sample2) { sample2->lpVtbl->Release(sample2); sample2 = NULL; }

    /* A5: Release lifetime */
    log_str("--- A5: Release lifetime ---\r\n");
    ddstream->vt->Release(ddstream); ddstream = NULL;
    log_str("A5.after_ddstream w1.refs="); log_u32(w1.refs); log_nl();
    stream->lpVtbl->Release(stream); stream = NULL;
    log_str("A5.after_stream w1.refs="); log_u32(w1.refs); log_nl();
    mms->vt->Release(mms); mms = NULL;
    log_str("A5.after_mms w1.refs="); log_u32(w1.refs); log_nl();

finish:
    if (real_dd) real_dd->lpVtbl->Release(real_dd);
    CoUninitialize();
    log_str("done\r\n");
    if (g_log != INVALID_HANDLE_VALUE) CloseHandle(g_log);
    ExitProcess(0);
}
