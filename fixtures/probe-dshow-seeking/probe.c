/*
 * Probe IMediaSeeking and IMediaPosition on AMMultiMediaStream and
 * IGraphBuilder::RenderFile graphs on Windows 98 SE (quartz.dll + amstream.dll).
 *
 * Build with build.cmd (x86 MSVC, no CRT, PE subsystem 4.0).
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>

int _fltused = 1;
static HANDLE g_log;

static void my_zero(void *p, DWORD n) {
    volatile BYTE *b = (volatile BYTE *)p;
    DWORD i;
    for (i = 0; i < n; i++) b[i] = 0;
}

static void my_fill(void *p, DWORD n, BYTE v) {
    volatile BYTE *b = (volatile BYTE *)p;
    DWORD i;
    for (i = 0; i < n; i++) b[i] = v;
}

static void my_copy(void *dst, const void *src, DWORD n) {
    volatile BYTE *d = (volatile BYTE *)dst;
    const BYTE *s = (const BYTE *)src;
    DWORD i;
    for (i = 0; i < n; i++) d[i] = s[i];
}

static void log_str(const char *s) {
    DWORD n = 0, w = 0;
    while (s[n]) n++;
    WriteFile(g_log, s, n, &w, NULL);
}

static void log_line(const char *s) {
    log_str(s);
    log_str("\r\n");
    FlushFileBuffers(g_log);
}

static void log_hex32(DWORD v) {
    static const char hx[] = "0123456789ABCDEF";
    char b[9];
    int i;
    for (i = 0; i < 8; i++) b[i] = hx[(v >> (28 - i * 4)) & 0xF];
    b[8] = 0;
    log_str(b);
}

static void log_i64(LONGLONG v) {
    DWORD hi = (DWORD)((ULONGLONG)v >> 32);
    DWORD lo = (DWORD)(ULONGLONG)v;
    if (v >= -2147483647LL && v <= 2147483647LL) {
        char buf[32];
        wsprintfA(buf, "%ld", (long)v);
        log_str(buf);
    } else {
        log_str("0x");
        log_hex32(hi);
        log_hex32(lo);
    }
}

static void log_guid(const GUID *g) {
    log_hex32(g->Data1);
}

static void log_hr(const char *label, HRESULT hr) {
    log_str(label);
    log_str(" hr=");
    log_hex32((DWORD)hr);
    log_str("\r\n");
}

static void log_hr_i64(const char *label, HRESULT hr, LONGLONG v) {
    log_str(label);
    log_str(" hr=");
    log_hex32((DWORD)hr);
    log_str(" val=");
    log_i64(v);
    log_str("\r\n");
}

static void log_double_ms(const char *label, HRESULT hr, double d) {
    double k = 1000.0;
    long ms = 0;
    __asm {
        fld d
        fmul k
        fistp ms
    }
    log_hr_i64(label, hr, (LONGLONG)ms);
}

static void log_hr_guid(const char *label, HRESULT hr, const GUID *g) {
    log_str(label);
    log_str(" hr=");
    log_hex32((DWORD)hr);
    log_str(" d1=");
    log_guid(g);
    log_str("\r\n");
}

/* GUIDs */
static const GUID P_CLSID_FilterGraph =
    {0xE436EBB3, 0x524F, 0x11CE, {0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}};
static const GUID P_IID_IGraphBuilder =
    {0x56A868A9, 0x0AD4, 0x11CE, {0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}};
static const GUID P_IID_IMediaControl =
    {0x56A868B1, 0x0AD4, 0x11CE, {0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}};
static const GUID P_IID_IMediaPosition =
    {0x56A868B2, 0x0AD4, 0x11CE, {0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}};
static const GUID P_IID_IMediaSeeking =
    {0x36B73880, 0xC2C8, 0x11CF, {0x8B, 0x46, 0x00, 0x80, 0x5F, 0x6C, 0xEF, 0x60}};

static const GUID P_CLSID_AMMultiMediaStream =
    {0x49C47CE5, 0x9BA4, 0x11D0, {0x82, 0x12, 0x00, 0xC0, 0x4F, 0xC3, 0x2C, 0x45}};
static const GUID P_IID_IAMMultiMediaStream =
    {0xBEBE595C, 0x9A6F, 0x11D0, {0x8F, 0xDE, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D}};
static const GUID P_MSPID_PrimaryVideo =
    {0xA35FF56A, 0x9FDA, 0x11D0, {0x8F, 0xDF, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D}};
static const GUID P_MSPID_PrimaryAudio =
    {0xA35FF56B, 0x9FDA, 0x11D0, {0x8F, 0xDF, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0x9D}};

static const GUID P_TIME_FORMAT_NONE =
    {0x00000000, 0x0000, 0x0000, {0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00}};
static const GUID P_TIME_FORMAT_FRAME =
    {0x7B785570, 0x8C82, 0x11CF, {0xBC, 0x0C, 0x00, 0xAA, 0x00, 0xAC, 0x74, 0xF6}};
static const GUID P_TIME_FORMAT_BYTE =
    {0x7B785571, 0x8C82, 0x11CF, {0xBC, 0x0C, 0x00, 0xAA, 0x00, 0xAC, 0x74, 0xF6}};
static const GUID P_TIME_FORMAT_MEDIA_TIME =
    {0x7B785574, 0x8C82, 0x11CF, {0xBC, 0x0C, 0x00, 0xAA, 0x00, 0xAC, 0x74, 0xF6}};
static const GUID P_TIME_FORMAT_FAKE =
    {0x12345678, 0x9ABC, 0xDEF0, {0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88}};

/* Minimal COM vtable helpers */
typedef HRESULT (STDMETHODCALLTYPE *fn_QI)(void *, const GUID *, void **);
typedef ULONG (STDMETHODCALLTYPE *fn_Rel)(void *);

static HRESULT com_qi(void *p, const GUID *iid, void **out) {
    void **vt = *(void ***)p;
    *out = NULL;
    return ((fn_QI)vt[0])(p, iid, out);
}

static ULONG com_rel(void *p) {
    void **vt;
    if (!p) return 0;
    vt = *(void ***)p;
    return ((fn_Rel)vt[2])(p);
}

/* IAMMultiMediaStream vtable indices:
   0..2 IUnknown
   3 GetInformation, 4 GetMediaStream, 5 EnumMediaStreams, 6 GetState, 7 SetState,
   8 GetTime, 9 GetDuration, 10 Seek, 11 GetEndOfStreamEventHandle,
   12 Initialize, 13 GetFilterGraph, 14 GetFilter, 15 AddMediaStream, 16 OpenFile, 17 OpenMoniker, 18 Render */
static HRESULT mms_init(void *p) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, DWORD, DWORD, void *);
    return ((F)(*(void ***)p)[12])(p, 0, 0, NULL);
}
static HRESULT mms_get_graph(void *p, void **g) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, void **);
    *g = NULL;
    return ((F)(*(void ***)p)[13])(p, g);
}
static HRESULT mms_add_stream(void *p, void *obj, const GUID *pid, DWORD flags) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, void *, const GUID *, DWORD, void **);
    return ((F)(*(void ***)p)[15])(p, obj, pid, flags, NULL);
}
static HRESULT mms_open_file(void *p, const WCHAR *path, DWORD flags) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, const WCHAR *, DWORD);
    return ((F)(*(void ***)p)[16])(p, path, flags);
}
static HRESULT mms_seek(void *p, LONGLONG t) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG);
    return ((F)(*(void ***)p)[10])(p, t);
}
static HRESULT mms_get_time(void *p, LONGLONG *t) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *);
    *t = -1;
    return ((F)(*(void ***)p)[8])(p, t);
}

/* IGraphBuilder::RenderFile is vtable index 13 */
static HRESULT graph_render_file(void *p, const WCHAR *path) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, const WCHAR *, const WCHAR *);
    return ((F)(*(void ***)p)[13])(p, path, NULL);
}

/* IMediaControl (inherits IDispatch: 0..6): 7 Run, 8 Pause, 9 Stop */
static HRESULT mc_run(void *p) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *);
    return ((F)(*(void ***)p)[7])(p);
}
static HRESULT mc_pause(void *p) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *);
    return ((F)(*(void ***)p)[8])(p);
}
static HRESULT mc_stop(void *p) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *);
    return ((F)(*(void ***)p)[9])(p);
}

/* IMediaPosition (inherits IDispatch: 0..6):
   7 get_Duration, 8 put_CurrentPosition, 9 get_CurrentPosition,
   10 get_StopTime, 11 put_StopTime */
static HRESULT mp_get_dur(void *p, double *out) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, double *);
    *out = -1.0;
    return ((F)(*(void ***)p)[7])(p, out);
}
static HRESULT mp_put_cur(void *p, double v) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, double);
    return ((F)(*(void ***)p)[8])(p, v);
}
static HRESULT mp_get_cur(void *p, double *out) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, double *);
    *out = -1.0;
    return ((F)(*(void ***)p)[9])(p, out);
}
static HRESULT mp_get_stop(void *p, double *out) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, double *);
    *out = -1.0;
    return ((F)(*(void ***)p)[10])(p, out);
}
static HRESULT mp_put_stop(void *p, double v) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, double);
    return ((F)(*(void ***)p)[11])(p, v);
}

/* IMediaSeeking (0..2 IUnknown):
   3 GetCapabilities, 4 CheckCapabilities, 5 IsFormatSupported,
   6 QueryPreferredFormat, 7 GetTimeFormat, 8 IsUsingTimeFormat,
   9 SetTimeFormat, 10 GetDuration, 11 GetStopPosition,
   12 GetCurrentPosition, 13 ConvertTimeFormat, 14 SetPositions,
   15 GetPositions, 16 GetAvailable */
static HRESULT ms_get_caps(void *p, DWORD *c) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, DWORD *);
    *c = 0;
    return ((F)(*(void ***)p)[3])(p, c);
}
static HRESULT ms_is_supported(void *p, const GUID *g) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, const GUID *);
    return ((F)(*(void ***)p)[5])(p, g);
}
static HRESULT ms_pref_fmt(void *p, GUID *g) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, GUID *);
    my_zero(g, sizeof(*g));
    return ((F)(*(void ***)p)[6])(p, g);
}
static HRESULT ms_get_fmt(void *p, GUID *g) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, GUID *);
    my_zero(g, sizeof(*g));
    return ((F)(*(void ***)p)[7])(p, g);
}
static HRESULT ms_is_using(void *p, const GUID *g) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, const GUID *);
    return ((F)(*(void ***)p)[8])(p, g);
}
static HRESULT ms_set_fmt(void *p, const GUID *g) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, const GUID *);
    return ((F)(*(void ***)p)[9])(p, g);
}
static HRESULT ms_get_dur(void *p, LONGLONG *v) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *);
    *v = -1;
    return ((F)(*(void ***)p)[10])(p, v);
}
static HRESULT ms_get_stop(void *p, LONGLONG *v) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *);
    *v = -1;
    return ((F)(*(void ***)p)[11])(p, v);
}
static HRESULT ms_get_cur(void *p, LONGLONG *v) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *);
    *v = -1;
    return ((F)(*(void ***)p)[12])(p, v);
}
static HRESULT ms_convert(void *p, LONGLONG *dst, const GUID *to, LONGLONG src, const GUID *from) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *, const GUID *, LONGLONG, const GUID *);
    *dst = -1;
    return ((F)(*(void ***)p)[13])(p, dst, to, src, from);
}
static HRESULT ms_set_pos(void *p, LONGLONG *cur, DWORD cf, LONGLONG *stop, DWORD sf) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *, DWORD, LONGLONG *, DWORD);
    return ((F)(*(void ***)p)[14])(p, cur, cf, stop, sf);
}
static HRESULT ms_get_avail(void *p, LONGLONG *e, LONGLONG *l) {
    typedef HRESULT (STDMETHODCALLTYPE *F)(void *, LONGLONG *, LONGLONG *);
    *e = -1; *l = -1;
    return ((F)(*(void ***)p)[16])(p, e, l);
}

/* Synthetic AVI and WAV generators */
static void put32le(BYTE *b, DWORD v) {
    b[0] = (BYTE)v; b[1] = (BYTE)(v >> 8);
    b[2] = (BYTE)(v >> 16); b[3] = (BYTE)(v >> 24);
}
static void put16le(BYTE *b, WORD v) {
    b[0] = (BYTE)v; b[1] = (BYTE)(v >> 8);
}

typedef struct {
    BYTE *buf;
    DWORD len;
    DWORD cap;
} Buf;

static void buf_append(Buf *b, const void *data, DWORD n) {
    if (b->len + n > b->cap) return;
    my_copy(b->buf + b->len, data, n);
    b->len += n;
}
static void buf_u32(Buf *b, DWORD v) {
    BYTE t[4];
    put32le(t, v);
    buf_append(b, t, 4);
}
static void buf_chunk(Buf *b, const char *id, const void *data, DWORD n) {
    buf_append(b, id, 4);
    buf_u32(b, n);
    buf_append(b, data, n);
    if (n & 1) { BYTE z = 0; buf_append(b, &z, 1); }
}

static void write_file_bytes(const char *path, const void *data, DWORD n) {
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (h != INVALID_HANDLE_VALUE) {
        DWORD w = 0;
        WriteFile(h, data, n, &w, NULL);
        CloseHandle(h);
    }
}

/* Write a tiny uncompressed 16x16 24-bit AVI with `nframes` at `fps` fps, optionally with 22050Hz 8-bit mono PCM. */
static void make_avi(const char *path, DWORD fps, DWORD nframes, BOOL with_audio) {
    static BYTE storage[65536];
    static BYTE hdrl[1024];
    static BYTE movi[32768];
    static BYTE idx1[1024];
    Buf b = {storage, 0, sizeof(storage)};
    Buf hb = {hdrl, 0, sizeof(hdrl)};
    Buf mb = {movi, 0, sizeof(movi)};
    Buf ib = {idx1, 0, sizeof(idx1)};
    BYTE avih[56];
    BYTE strh_v[56];
    BYTE bih[40];
    BYTE strl_v[256];
    Buf sv = {strl_v, 0, sizeof(strl_v)};
    BYTE frame[16 * 16 * 3];
    DWORD i;

    my_zero(avih, sizeof(avih));
    put32le(avih + 0, 1000000 / fps); /* dwMicroSecPerFrame */
    put32le(avih + 12, 0x10);         /* AVIF_HASINDEX */
    put32le(avih + 16, nframes);      /* dwTotalFrames */
    put32le(avih + 24, with_audio ? 2 : 1); /* dwStreams */
    put32le(avih + 32, 16);           /* dwWidth */
    put32le(avih + 36, 16);           /* dwHeight */

    my_zero(strh_v, sizeof(strh_v));
    my_copy(strh_v + 0, "vids", 4);
    put32le(strh_v + 20, 1);          /* dwScale */
    put32le(strh_v + 24, fps);        /* dwRate */
    put32le(strh_v + 32, nframes);    /* dwLength */
    put32le(strh_v + 36, sizeof(frame));

    my_zero(bih, sizeof(bih));
    put32le(bih + 0, 40);
    put32le(bih + 4, 16);
    put32le(bih + 8, 16);
    put16le(bih + 12, 1);
    put16le(bih + 14, 24);
    put32le(bih + 20, sizeof(frame));

    buf_append(&sv, "strl", 4);
    buf_chunk(&sv, "strh", strh_v, sizeof(strh_v));
    buf_chunk(&sv, "strf", bih, sizeof(bih));

    buf_append(&hb, "hdrl", 4);
    buf_chunk(&hb, "avih", avih, sizeof(avih));
    buf_chunk(&hb, "LIST", sv.buf, sv.len);

    if (with_audio) {
        BYTE strh_a[56];
        BYTE wfx[18];
        BYTE strl_a[256];
        Buf sa = {strl_a, 0, sizeof(strl_a)};
        DWORD aud_bytes = (22050 * nframes) / fps;
        my_zero(strh_a, sizeof(strh_a));
        my_copy(strh_a + 0, "auds", 4);
        put32le(strh_a + 20, 1);      /* dwScale */
        put32le(strh_a + 24, 22050);  /* dwRate */
        put32le(strh_a + 32, aud_bytes);
        put32le(strh_a + 44, 1);      /* dwSampleSize */

        my_zero(wfx, sizeof(wfx));
        put16le(wfx + 0, 1);          /* PCM */
        put16le(wfx + 2, 1);          /* mono */
        put32le(wfx + 4, 22050);      /* nSamplesPerSec */
        put32le(wfx + 8, 22050);      /* nAvgBytesPerSec */
        put16le(wfx + 12, 1);         /* nBlockAlign */
        put16le(wfx + 14, 8);         /* wBitsPerSample */

        buf_append(&sa, "strl", 4);
        buf_chunk(&sa, "strh", strh_a, sizeof(strh_a));
        buf_chunk(&sa, "strf", wfx, sizeof(wfx));
        buf_chunk(&hb, "LIST", sa.buf, sa.len);
    }

    buf_append(&mb, "movi", 4);
    my_fill(frame, sizeof(frame), 0x80);
    for (i = 0; i < nframes; i++) {
        DWORD off = mb.len;
        buf_chunk(&mb, "00db", frame, sizeof(frame));
        buf_append(&ib, "00db", 4);
        buf_u32(&ib, 0x10);
        buf_u32(&ib, off);
        buf_u32(&ib, sizeof(frame));
    }
    if (with_audio) {
        static BYTE pcm[12000];
        DWORD aud_bytes = (22050 * nframes) / fps;
        DWORD off = mb.len;
        my_fill(pcm, aud_bytes, 0x80);
        buf_chunk(&mb, "01wb", pcm, aud_bytes);
        buf_append(&ib, "01wb", 4);
        buf_u32(&ib, 0x10);
        buf_u32(&ib, off);
        buf_u32(&ib, aud_bytes);
    }

    buf_append(&b, "RIFF", 4);
    buf_u32(&b, 0); /* patched below */
    buf_append(&b, "AVI ", 4);
    buf_chunk(&b, "LIST", hb.buf, hb.len);
    buf_chunk(&b, "LIST", mb.buf, mb.len);
    buf_chunk(&b, "idx1", ib.buf, ib.len);
    put32le(b.buf + 4, b.len - 8);
    write_file_bytes(path, b.buf, b.len);
}

static void make_wav(const char *path) {
    static BYTE wav[12000];
    DWORD data_len = 11025; /* 0.5 s at 22050 Hz 8-bit mono */
    Buf b = {wav, 0, sizeof(wav)};
    BYTE fmt[16];
    static BYTE pcm[11025];
    my_zero(fmt, sizeof(fmt));
    put16le(fmt + 0, 1);
    put16le(fmt + 2, 1);
    put32le(fmt + 4, 22050);
    put32le(fmt + 8, 22050);
    put16le(fmt + 12, 1);
    put16le(fmt + 14, 8);
    my_fill(pcm, data_len, 0x80);
    buf_append(&b, "RIFF", 4);
    buf_u32(&b, 0);
    buf_append(&b, "WAVE", 4);
    buf_chunk(&b, "fmt ", fmt, sizeof(fmt));
    buf_chunk(&b, "data", pcm, data_len);
    put32le(b.buf + 4, b.len - 8);
    write_file_bytes(path, b.buf, b.len);
}

static void probe_seeking_basic(const char *tag, void *graph) {
    void *ms = NULL;
    void *mp = NULL;
    DWORD caps = 0;
    GUID g;
    LONGLONG v = 0, e = 0, l = 0;
    double d = 0.0;
    HRESULT hr;

    log_str("--- "); log_line(tag);
    hr = com_qi(graph, &P_IID_IMediaSeeking, &ms);
    log_hr("QI(IMediaSeeking)", hr);
    if (SUCCEEDED(hr) && ms) {
        hr = ms_get_caps(ms, &caps);
        log_str("GetCapabilities hr="); log_hex32((DWORD)hr);
        log_str(" caps="); log_hex32(caps); log_str("\r\n");

        log_hr("IsFormatSupported(MEDIA_TIME)", ms_is_supported(ms, &P_TIME_FORMAT_MEDIA_TIME));
        log_hr("IsFormatSupported(FRAME)", ms_is_supported(ms, &P_TIME_FORMAT_FRAME));
        log_hr("IsFormatSupported(BYTE)", ms_is_supported(ms, &P_TIME_FORMAT_BYTE));
        log_hr("IsFormatSupported(NONE)", ms_is_supported(ms, &P_TIME_FORMAT_NONE));
        log_hr("IsFormatSupported(FAKE)", ms_is_supported(ms, &P_TIME_FORMAT_FAKE));

        hr = ms_pref_fmt(ms, &g);
        log_hr_guid("QueryPreferredFormat", hr, &g);
        hr = ms_get_fmt(ms, &g);
        log_hr_guid("GetTimeFormat", hr, &g);
        log_hr("IsUsingTimeFormat(MEDIA_TIME)", ms_is_using(ms, &P_TIME_FORMAT_MEDIA_TIME));
        log_hr("IsUsingTimeFormat(FRAME)", ms_is_using(ms, &P_TIME_FORMAT_FRAME));

        hr = ms_get_dur(ms, &v);
        log_hr_i64("GetDuration(default)", hr, v);
        hr = ms_get_avail(ms, &e, &l);
        log_str("GetAvailable(default) hr="); log_hex32((DWORD)hr);
        log_str(" e="); log_i64(e); log_str(" l="); log_i64(l); log_str("\r\n");

        com_rel(ms);
    }

    hr = com_qi(graph, &P_IID_IMediaPosition, &mp);
    log_hr("QI(IMediaPosition)", hr);
    if (SUCCEEDED(hr) && mp) {
        hr = mp_get_dur(mp, &d);
        log_double_ms("IMediaPosition::get_Duration(ms)", hr, d);
        com_rel(mp);
    }
}

static void probe_frame_ops(const char *tag, void *graph, void *mms) {
    void *ms = NULL, *mp = NULL, *mc = NULL;
    GUID g;
    LONGLONG cur = 0, stop = 0, v = 0, e = 0, l = 0;
    double d = 0.0;
    HRESULT hr;

    log_str("=== FRAME_OPS "); log_line(tag);
    com_qi(graph, &P_IID_IMediaSeeking, &ms);
    com_qi(graph, &P_IID_IMediaPosition, &mp);
    com_qi(graph, &P_IID_IMediaControl, &mc);
    if (!ms) { log_line("no IMediaSeeking"); goto done; }

    log_hr("SetTimeFormat(BYTE)", ms_set_fmt(ms, &P_TIME_FORMAT_BYTE));
    log_hr("SetTimeFormat(NONE)", ms_set_fmt(ms, &P_TIME_FORMAT_NONE));
    log_hr("SetTimeFormat(FAKE)", ms_set_fmt(ms, &P_TIME_FORMAT_FAKE));

    hr = ms_set_fmt(ms, &P_TIME_FORMAT_FRAME);
    log_hr("SetTimeFormat(FRAME)", hr);
    if (SUCCEEDED(hr)) {
        hr = ms_get_fmt(ms, &g);
        log_hr_guid("GetTimeFormat(after FRAME)", hr, &g);
        hr = ms_pref_fmt(ms, &g);
        log_hr_guid("QueryPreferredFormat(after FRAME)", hr, &g);
        log_hr("IsUsingTimeFormat(FRAME)", ms_is_using(ms, &P_TIME_FORMAT_FRAME));
        log_hr("IsUsingTimeFormat(MEDIA_TIME)", ms_is_using(ms, &P_TIME_FORMAT_MEDIA_TIME));

        hr = ms_get_dur(ms, &v); log_hr_i64("GetDuration(FRAME)", hr, v);
        hr = ms_get_cur(ms, &v); log_hr_i64("GetCurrentPosition(start)", hr, v);
        hr = ms_get_stop(ms, &v); log_hr_i64("GetStopPosition(start)", hr, v);
        hr = ms_get_avail(ms, &e, &l);
        log_str("GetAvailable(FRAME) hr="); log_hex32((DWORD)hr);
        log_str(" e="); log_i64(e); log_str(" l="); log_i64(l); log_str("\r\n");

        /* Seek absolute frame 6 with AM_SEEKING_ReturnTime (0x08 | 0x01 = 0x09) */
        cur = 6;
        hr = ms_set_pos(ms, &cur, 0x09, NULL, 0);
        log_hr_i64("SetPositions(abs 6, ReturnTime) out_cur", hr, cur);
        hr = ms_get_cur(ms, &v); log_hr_i64("GetCurrentPosition(after abs 6)", hr, v);

        /* AM_SEEKING_NoPositioning | AM_SEEKING_ReturnTime (0x08) */
        cur = 9999;
        hr = ms_set_pos(ms, &cur, 0x08, NULL, 0);
        log_hr_i64("SetPositions(NoPos|ReturnTime) out_cur", hr, cur);

        /* Relative +2 */
        cur = 2;
        hr = ms_set_pos(ms, &cur, 0x02, NULL, 0);
        log_hr("SetPositions(rel +2)", hr);
        hr = ms_get_cur(ms, &v); log_hr_i64("GetCurrentPosition(after rel +2)", hr, v);

        /* Negative abs -5 + incremental stop +3 */
        cur = -5; stop = 3;
        hr = ms_set_pos(ms, &cur, 0x01, &stop, 0x03);
        log_hr("SetPositions(abs -5, inc stop +3)", hr);
        hr = ms_get_cur(ms, &v); log_hr_i64("GetCurrentPosition(after -5)", hr, v);
        hr = ms_get_stop(ms, &v); log_hr_i64("GetStopPosition(after inc +3)", hr, v);

        /* Past-end abs 999 */
        cur = 999;
        hr = ms_set_pos(ms, &cur, 0x01, NULL, 0);
        log_hr("SetPositions(abs 999)", hr);
        hr = ms_get_cur(ms, &v); log_hr_i64("GetCurrentPosition(after 999)", hr, v);

        /* Exact end abs 12 */
        cur = 12;
        hr = ms_set_pos(ms, &cur, 0x01, NULL, 0);
        log_hr("SetPositions(abs 12)", hr);
        hr = ms_get_cur(ms, &v); log_hr_i64("GetCurrentPosition(after 12)", hr, v);

        /* ConvertTimeFormat */
        hr = ms_convert(ms, &v, &P_TIME_FORMAT_MEDIA_TIME, 6, &P_TIME_FORMAT_FRAME);
        log_hr_i64("Convert(FRAME 6 -> MEDIA)", hr, v);
        hr = ms_convert(ms, &v, &P_TIME_FORMAT_MEDIA_TIME, 1, NULL);
        log_hr_i64("Convert(NULL 1 -> MEDIA)", hr, v);
        hr = ms_convert(ms, &v, &P_TIME_FORMAT_FRAME, 2400000, &P_TIME_FORMAT_MEDIA_TIME);
        log_hr_i64("Convert(MEDIA 2400000 -> FRAME)", hr, v);
        hr = ms_convert(ms, &v, &P_TIME_FORMAT_FRAME, 333333, &P_TIME_FORMAT_MEDIA_TIME);
        log_hr_i64("Convert(MEDIA 333333 -> FRAME)", hr, v);
        hr = ms_convert(ms, &v, &P_TIME_FORMAT_MEDIA_TIME, -10, &P_TIME_FORMAT_FRAME);
        log_hr_i64("Convert(FRAME -10 -> MEDIA)", hr, v);
        hr = ms_convert(ms, &v, &P_TIME_FORMAT_NONE, 6, &P_TIME_FORMAT_FRAME);
        log_hr_i64("Convert(FRAME 6 -> NONE)", hr, v);

        if (mp) {
            hr = mp_get_dur(mp, &d);
            log_double_ms("MP::get_Duration(ms, while FRAME)", hr, d);
            hr = mp_put_cur(mp, 0.24);
            log_hr("MP::put_CurrentPosition(0.24)", hr);
            hr = mp_get_cur(mp, &d);
            log_double_ms("MP::get_CurrentPosition(ms)", hr, d);
            hr = mp_put_stop(mp, 0.40);
            log_hr("MP::put_StopTime(0.40)", hr);
            hr = mp_get_stop(mp, &d);
            log_double_ms("MP::get_StopTime(ms)", hr, d);
        }

        if (mms) {
            hr = mms_seek(mms, 999999999LL);
            log_hr("MMS::Seek(999999999)", hr);
            hr = mms_get_time(mms, &v);
            log_hr_i64("MMS::GetTime(after big seek)", hr, v);
        }

        if (mc) {
            hr = mc_pause(mc);
            log_hr("MC::Pause", hr);
            log_hr("SetTimeFormat(MEDIA while paused)", ms_set_fmt(ms, &P_TIME_FORMAT_MEDIA_TIME));
            log_hr("SetTimeFormat(FRAME same while paused)", ms_set_fmt(ms, &P_TIME_FORMAT_FRAME));

            hr = mc_run(mc);
            log_hr("MC::Run", hr);
            log_hr("SetTimeFormat(MEDIA while running)", ms_set_fmt(ms, &P_TIME_FORMAT_MEDIA_TIME));
            log_hr("SetTimeFormat(FRAME same while running)", ms_set_fmt(ms, &P_TIME_FORMAT_FRAME));

            mc_stop(mc);
            log_hr("SetTimeFormat(MEDIA after stop)", ms_set_fmt(ms, &P_TIME_FORMAT_MEDIA_TIME));
        }
    }

done:
    com_rel(mc);
    com_rel(mp);
    com_rel(ms);
}

static LONG WINAPI on_crash(EXCEPTION_POINTERS *ep) {
    log_str("CRASH code=");
    log_hex32(ep->ExceptionRecord->ExceptionCode);
    log_str(" addr=");
    log_hex32((DWORD)(ULONG_PTR)ep->ExceptionRecord->ExceptionAddress);
    log_str("\r\n");
    log_line("done");
    CloseHandle(g_log);
    ExitProcess(0);
    return EXCEPTION_EXECUTE_HANDLER;
}

void __stdcall start(void) {
    void *mms = NULL, *graph = NULL, *ms = NULL;
    GUID g;
    HRESULT hr;

    CreateDirectoryA("C:\\DSSEEK", NULL);
    g_log = CreateFileA("C:\\DSSEEK\\RESULTS.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                        NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (g_log == INVALID_HANDLE_VALUE) ExitProcess(1);
    SetUnhandledExceptionFilter(on_crash);

    make_avi("C:\\DSSEEK\\CLIP25.AVI", 25, 12, FALSE);
    make_avi("C:\\DSSEEK\\CLIP30.AVI", 30, 12, FALSE);
    make_avi("C:\\DSSEEK\\CLIPAV.AVI", 25, 12, TRUE);
    make_wav("C:\\DSSEEK\\TONE.WAV");

    CoInitialize(NULL);

    /* A. AMMultiMediaStream pre-OpenFile */
    hr = CoCreateInstance(&P_CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                          &P_IID_IAMMultiMediaStream, &mms);
    log_hr("A: CoCreateInstance(AMMultiMediaStream)", hr);
    if (SUCCEEDED(hr) && mms) {
        mms_init(mms);
        mms_add_stream(mms, NULL, &P_MSPID_PrimaryVideo, 0);
        mms_get_graph(mms, &graph);
        if (graph) {
            probe_seeking_basic("A: MMS pre-OpenFile", graph);
            com_rel(graph); graph = NULL;
        }
        /* B. AMMultiMediaStream video-only 25fps */
        hr = mms_open_file(mms, L"C:\\DSSEEK\\CLIP25.AVI", 0);
        log_hr("B: MMS OpenFile(CLIP25.AVI)", hr);
        mms_get_graph(mms, &graph);
        if (graph) {
            probe_seeking_basic("B: MMS video-only 25fps", graph);
            probe_frame_ops("B: MMS video-only 25fps", graph, mms);
            com_rel(graph); graph = NULL;
        }
        com_rel(mms); mms = NULL;
    }

    /* C. AMMultiMediaStream video+audio with AMMSF_ADDDEFAULTRENDERER */
    hr = CoCreateInstance(&P_CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                          &P_IID_IAMMultiMediaStream, &mms);
    if (SUCCEEDED(hr) && mms) {
        mms_init(mms);
        mms_add_stream(mms, NULL, &P_MSPID_PrimaryVideo, 0);
        mms_add_stream(mms, NULL, &P_MSPID_PrimaryAudio, 1); /* AMMSF_ADDDEFAULTRENDERER */
        hr = mms_open_file(mms, L"C:\\DSSEEK\\CLIPAV.AVI", 0);
        log_hr("C: MMS OpenFile(CLIPAV.AVI + default audio)", hr);
        mms_get_graph(mms, &graph);
        if (graph) {
            probe_seeking_basic("C: MMS video+audio", graph);
            if (SUCCEEDED(com_qi(graph, &P_IID_IMediaSeeking, &ms)) && ms) {
                log_hr("C: SetTimeFormat(FRAME)", ms_set_fmt(ms, &P_TIME_FORMAT_FRAME));
                com_rel(ms); ms = NULL;
            }
            com_rel(graph); graph = NULL;
        }
        com_rel(mms); mms = NULL;
    }

    /* D. AMMultiMediaStream 30fps rounding check */
    hr = CoCreateInstance(&P_CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                          &P_IID_IAMMultiMediaStream, &mms);
    if (SUCCEEDED(hr) && mms) {
        mms_init(mms);
        mms_add_stream(mms, NULL, &P_MSPID_PrimaryVideo, 0);
        hr = mms_open_file(mms, L"C:\\DSSEEK\\CLIP30.AVI", 0);
        log_hr("D: MMS OpenFile(CLIP30.AVI)", hr);
        mms_get_graph(mms, &graph);
        if (graph) {
            if (SUCCEEDED(com_qi(graph, &P_IID_IMediaSeeking, &ms)) && ms) {
                LONGLONG v = 0, cur = 1;
                log_hr("D: SetTimeFormat(FRAME)", ms_set_fmt(ms, &P_TIME_FORMAT_FRAME));
                hr = ms_convert(ms, &v, &P_TIME_FORMAT_MEDIA_TIME, 1, &P_TIME_FORMAT_FRAME);
                log_hr_i64("D: Convert(FRAME 1 @30fps -> MEDIA)", hr, v);
                hr = ms_convert(ms, &v, &P_TIME_FORMAT_FRAME, 333333, &P_TIME_FORMAT_MEDIA_TIME);
                log_hr_i64("D: Convert(MEDIA 333333 @30fps -> FRAME)", hr, v);
                hr = ms_convert(ms, &v, &P_TIME_FORMAT_FRAME, 333334, &P_TIME_FORMAT_MEDIA_TIME);
                log_hr_i64("D: Convert(MEDIA 333334 @30fps -> FRAME)", hr, v);
                hr = ms_set_pos(ms, &cur, 0x09, NULL, 0);
                log_hr_i64("D: SetPositions(abs 1 @30fps, ReturnTime)", hr, cur);
                com_rel(ms); ms = NULL;
            }
            com_rel(graph); graph = NULL;
        }
        com_rel(mms); mms = NULL;
    }

    /* E. FilterGraph::RenderFile (CLIP25.AVI, then TONE.WAV on same graph, then fresh TONE.WAV) */
    hr = CoCreateInstance(&P_CLSID_FilterGraph, NULL, CLSCTX_INPROC_SERVER,
                          &P_IID_IGraphBuilder, &graph);
    if (SUCCEEDED(hr) && graph) {
        hr = graph_render_file(graph, L"C:\\DSSEEK\\CLIP25.AVI");
        log_hr("E1: RenderFile(CLIP25.AVI)", hr);
        probe_seeking_basic("E1: RenderFile CLIP25.AVI", graph);
        if (SUCCEEDED(com_qi(graph, &P_IID_IMediaSeeking, &ms)) && ms) {
            LONGLONG v = 0, cur = 6;
            log_hr("E1: SetTimeFormat(FRAME)", ms_set_fmt(ms, &P_TIME_FORMAT_FRAME));
            hr = ms_get_dur(ms, &v); log_hr_i64("E1: GetDuration(FRAME)", hr, v);
            hr = ms_set_pos(ms, &cur, 0x09, NULL, 0);
            log_hr_i64("E1: SetPositions(abs 6, ReturnTime)", hr, cur);
            /* Render audio-only file into same graph */
            hr = graph_render_file(graph, L"C:\\DSSEEK\\TONE.WAV");
            log_hr("E1: RenderFile(TONE.WAV on same graph)", hr);
            hr = ms_get_fmt(ms, &g);
            log_hr_guid("E1: GetTimeFormat(after RenderFile TONE.WAV)", hr, &g);
            com_rel(ms); ms = NULL;
        }
        com_rel(graph); graph = NULL;
    }

    hr = CoCreateInstance(&P_CLSID_FilterGraph, NULL, CLSCTX_INPROC_SERVER,
                          &P_IID_IGraphBuilder, &graph);
    if (SUCCEEDED(hr) && graph) {
        hr = graph_render_file(graph, L"C:\\DSSEEK\\TONE.WAV");
        log_hr("E2: RenderFile(TONE.WAV fresh)", hr);
        probe_seeking_basic("E2: RenderFile TONE.WAV", graph);
        if (SUCCEEDED(com_qi(graph, &P_IID_IMediaSeeking, &ms)) && ms) {
            log_hr("E2: SetTimeFormat(FRAME on audio-only)", ms_set_fmt(ms, &P_TIME_FORMAT_FRAME));
            com_rel(ms); ms = NULL;
        }
        com_rel(graph); graph = NULL;
    }

    CoUninitialize();
    log_line("done");
    CloseHandle(g_log);
    ExitProcess(0);
}
