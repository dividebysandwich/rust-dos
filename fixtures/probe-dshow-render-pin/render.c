/* RENDER.EXE: IGraphBuilder::Render of an output pin of the program's own
 * source filter, as Soldiers of Anarchy plays its MP3 files: the pin has
 * IAsyncReader and offers MEDIATYPE_Stream, and the graph pulls the file
 * through it. Each case makes a graph, adds the source, renders its pin,
 * lists the filters that are in the graph then, and plays to the end. The
 * log has the calls that the graph makes on the pin. Writes
 * C:\PRB\RENDER.TXT. */
#define COBJMACROS
#define NO_DSHOW_STRSAFE
#include <windows.h>
#include <initguid.h>
#include <dshow.h>
#include <stdio.h>
#include <stdarg.h>
#include <stddef.h>

DEFINE_GUID(CLSID_Layer3, 0x38be3000, 0xdbf4, 0x11d0, 0x86, 0x0e, 0, 0xa0, 0x24, 0xcf, 0xef, 0x6d);
DEFINE_GUID(SUB_WAVE, 0xe436eb8b, 0x524f, 0x11ce, 0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70);
DEFINE_GUID(SUB_AVI, 0xe436eb88, 0x524f, 0x11ce, 0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70);
DEFINE_GUID(SUB_MPEG1AUDIO, 0xe436eb87, 0x524f, 0x11ce, 0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70);
DEFINE_GUID(SUB_PCM, 1, 0, 0x10, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71);
DEFINE_GUID(SUB_MP3, 0x55, 0, 0x10, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71);

#ifndef DSERR_ALLOCATED
#define DSERR_ALLOCATED 0x8878000A
#endif

static FILE *out;
static DWORD main_thread;
static int quiet;
static int part;

static void say(const char *fmt, ...) {
    va_list ap;
    if (quiet) return;
    va_start(ap, fmt);
    vfprintf(out, fmt, ap);
    va_end(ap);
    fprintf(out, "\n");
    fflush(out);
}

static const char *name_of(const GUID *g) {
    static char b[2][48];
    static int k;
    static const struct {
        const GUID *g;
        const char *n;
    } names[] = {
        {&IID_IUnknown, "IUnknown"}, {&IID_IPin, "IPin"}, {&IID_IAsyncReader, "IAsyncReader"},
        {&IID_IBaseFilter, "IBaseFilter"}, {&IID_IMediaFilter, "IMediaFilter"},
        {&IID_IPersist, "IPersist"}, {&IID_IMemInputPin, "IMemInputPin"},
        {&IID_IMediaSeeking, "IMediaSeeking"}, {&IID_IMediaPosition, "IMediaPosition"},
        {&IID_IStreamBuilder, "IStreamBuilder"}, {&IID_IFileSourceFilter, "IFileSourceFilter"},
        {&IID_IQualityControl, "IQualityControl"}, {&IID_IReferenceClock, "IReferenceClock"},
        {&IID_IAMovieSetup, "IAMovieSetup"}, {&IID_IBasicAudio, "IBasicAudio"},
        {&IID_IPersistStream, "IPersistStream"}, {&IID_IVideoWindow, "IVideoWindow"},
        {&IID_IBasicVideo, "IBasicVideo"}, {&GUID_NULL, "NULL"},
        {&MEDIATYPE_Stream, "Stream"}, {&MEDIATYPE_Audio, "Audio"}, {&MEDIATYPE_Video, "Video"},
        {&SUB_WAVE, "WAVE"}, {&SUB_AVI, "Avi"}, {&SUB_MPEG1AUDIO, "MPEG1Audio"},
        {&SUB_PCM, "PCM"}, {&SUB_MP3, "0055"}, {&FORMAT_WaveFormatEx, "WaveFormatEx"},
        {&FORMAT_None, "None"},
    };
    unsigned i;
    if (!g) return "0";
    for (i = 0; i < sizeof names / sizeof *names; i++)
        if (IsEqualGUID(g, names[i].g)) return names[i].n;
    k ^= 1;
    sprintf(b[k], "%08lX-%04X-%04X", g->Data1, g->Data2, g->Data3);
    return b[k];
}

static void type_text(const AM_MEDIA_TYPE *t, char *b) {
    if (!t) strcpy(b, "no type");
    else
        sprintf(b, "%s/%s, %s, fixed %d, temporal %d, size %lu, %lu bytes of format",
                name_of(&t->majortype), name_of(&t->subtype), name_of(&t->formattype),
                t->bFixedSizeSamples, t->bTemporalCompression, t->lSampleSize, t->cbFormat);
}

/* The source: a filter, its pin and the reader of the pin. */
typedef struct {
    IBaseFilter f;
    IPin p;
    IAsyncReader r;
    LONG refs;
    AM_MEDIA_TYPE type;
    WAVEFORMATEX wf;
    unsigned char *data;
    LONG size, more; /* more: what Length says above it */
    IPin *peer;
    IMemInputPin *input;
    IFilterGraph *graph;
    FILTER_STATE state;
    IReferenceClock *clock;
    int reader, allocator_asked, reads, other_thread, flushing, asks_type;
    HRESULT connect_result;
    IMediaSample *queued[32];
    DWORD_PTR user[32];
    int nq;
    HANDLE wake;
} Source;

#define FROM(field, x) ((Source *)((char *)(x)-offsetof(Source, field)))
#define LOG(...)                                            \
    do {                                                    \
        if (GetCurrentThreadId() == main_thread) say(__VA_ARGS__); \
    } while (0)

static HRESULT query(Source *s, REFIID iid, void **o) {
    *o = NULL;
    if (IsEqualGUID(iid, &IID_IBaseFilter) || IsEqualGUID(iid, &IID_IMediaFilter) ||
        IsEqualGUID(iid, &IID_IPersist))
        *o = &s->f;
    else if (IsEqualGUID(iid, &IID_IPin)) *o = &s->p;
    else if (IsEqualGUID(iid, &IID_IAsyncReader) && s->reader) *o = &s->r;
    if (!*o) return E_NOINTERFACE;
    s->refs++;
    return S_OK;
}

static HRESULT __stdcall f_qi(IBaseFilter *t, REFIID iid, void **o) {
    Source *s = FROM(f, t);
    if (IsEqualGUID(iid, &IID_IUnknown)) { *o = t; s->refs++; return S_OK; }
    return query(s, iid, o);
}
static ULONG __stdcall f_add(IBaseFilter *t) { return ++FROM(f, t)->refs; }
static ULONG __stdcall f_rel(IBaseFilter *t) { return --FROM(f, t)->refs; }
static HRESULT __stdcall f_clsid(IBaseFilter *t, CLSID *c) { memset(c, 0x11, 16); return S_OK; }
static HRESULT __stdcall f_stop(IBaseFilter *t) { LOG("    filter Stop"); FROM(f, t)->state = State_Stopped; return S_OK; }
static HRESULT __stdcall f_pause(IBaseFilter *t) { LOG("    filter Pause"); FROM(f, t)->state = State_Paused; return S_OK; }
static HRESULT __stdcall f_run(IBaseFilter *t, REFERENCE_TIME x) { LOG("    filter Run"); FROM(f, t)->state = State_Running; return S_OK; }
static HRESULT __stdcall f_state(IBaseFilter *t, DWORD ms, FILTER_STATE *o) { *o = FROM(f, t)->state; return S_OK; }
static HRESULT __stdcall f_setclock(IBaseFilter *t, IReferenceClock *c) {
    LOG("    filter SetSyncSource(%s)", c ? "a clock" : "0");
    if (c) IReferenceClock_AddRef(c);
    if (FROM(f, t)->clock) IReferenceClock_Release(FROM(f, t)->clock);
    FROM(f, t)->clock = c;
    return S_OK;
}
static HRESULT __stdcall f_getclock(IBaseFilter *t, IReferenceClock **c) {
    *c = FROM(f, t)->clock;
    if (*c) IReferenceClock_AddRef(*c);
    return S_OK;
}

typedef struct {
    IEnumPins e;
    LONG refs;
    Source *s;
    ULONG at;
} Pins;
static HRESULT __stdcall ep_qi(IEnumPins *t, REFIID iid, void **o) {
    *o = NULL;
    if (!IsEqualGUID(iid, &IID_IUnknown) && !IsEqualGUID(iid, &IID_IEnumPins)) return E_NOINTERFACE;
    ((Pins *)t)->refs++;
    *o = t;
    return S_OK;
}
static ULONG __stdcall ep_add(IEnumPins *t) { return ++((Pins *)t)->refs; }
static ULONG __stdcall ep_rel(IEnumPins *t) {
    ULONG n = --((Pins *)t)->refs;
    if (!n) free(t);
    return n;
}
static HRESULT __stdcall ep_next(IEnumPins *t, ULONG n, IPin **o, ULONG *got) {
    Pins *e = (Pins *)t;
    ULONG k = 0;
    if (n && e->at == 0) {
        o[0] = &e->s->p;
        e->s->refs++;
        e->at = 1;
        k = 1;
    }
    if (got) *got = k;
    return k == n ? S_OK : S_FALSE;
}
static HRESULT __stdcall ep_skip(IEnumPins *t, ULONG n) { ((Pins *)t)->at += n; return S_OK; }
static HRESULT __stdcall ep_reset(IEnumPins *t) { ((Pins *)t)->at = 0; return S_OK; }
static HRESULT __stdcall ep_clone(IEnumPins *t, IEnumPins **o) { return E_NOTIMPL; }
static IEnumPinsVtbl ep_vt = {ep_qi, ep_add, ep_rel, ep_next, ep_skip, ep_reset, ep_clone};

static HRESULT __stdcall f_pins(IBaseFilter *t, IEnumPins **o) {
    Pins *e = calloc(1, sizeof *e);
    e->e.lpVtbl = &ep_vt;
    e->refs = 1;
    e->s = FROM(f, t);
    *o = &e->e;
    return S_OK;
}
static HRESULT __stdcall f_find(IBaseFilter *t, LPCWSTR id, IPin **o) { *o = NULL; return VFW_E_NOT_FOUND; }
static HRESULT __stdcall f_info(IBaseFilter *t, FILTER_INFO *i) {
    lstrcpyW(i->achName, L"Source");
    i->pGraph = FROM(f, t)->graph;
    if (i->pGraph) IFilterGraph_AddRef(i->pGraph);
    return S_OK;
}
static HRESULT __stdcall f_join(IBaseFilter *t, IFilterGraph *g, LPCWSTR n) { FROM(f, t)->graph = g; return S_OK; }
static HRESULT __stdcall f_vendor(IBaseFilter *t, LPWSTR *o) { return E_NOTIMPL; }
static IBaseFilterVtbl f_vt = {f_qi, f_add, f_rel, f_clsid, f_stop, f_pause, f_run, f_state,
                               f_setclock, f_getclock, f_pins, f_find, f_info, f_join, f_vendor};

typedef struct {
    IEnumMediaTypes e;
    LONG refs;
    Source *s;
    ULONG at;
} Types;
static void copy_type(AM_MEDIA_TYPE *to, const AM_MEDIA_TYPE *t) {
    *to = *t;
    if (t->cbFormat) {
        to->pbFormat = CoTaskMemAlloc(t->cbFormat);
        memcpy(to->pbFormat, t->pbFormat, t->cbFormat);
    }
}
static HRESULT __stdcall et_qi(IEnumMediaTypes *t, REFIID iid, void **o) {
    *o = NULL;
    if (!IsEqualGUID(iid, &IID_IUnknown) && !IsEqualGUID(iid, &IID_IEnumMediaTypes)) return E_NOINTERFACE;
    ((Types *)t)->refs++;
    *o = t;
    return S_OK;
}
static ULONG __stdcall et_add(IEnumMediaTypes *t) { return ++((Types *)t)->refs; }
static ULONG __stdcall et_rel(IEnumMediaTypes *t) {
    ULONG n = --((Types *)t)->refs;
    if (!n) free(t);
    return n;
}
static HRESULT __stdcall et_next(IEnumMediaTypes *t, ULONG n, AM_MEDIA_TYPE **o, ULONG *got) {
    Types *e = (Types *)t;
    ULONG k = 0;
    if (n && e->at == 0) {
        o[0] = CoTaskMemAlloc(sizeof **o);
        copy_type(o[0], &e->s->type);
        e->at = 1;
        k = 1;
    }
    if (got) *got = k;
    return k == n ? S_OK : S_FALSE;
}
static HRESULT __stdcall et_skip(IEnumMediaTypes *t, ULONG n) { ((Types *)t)->at += n; return S_OK; }
static HRESULT __stdcall et_reset(IEnumMediaTypes *t) { ((Types *)t)->at = 0; return S_OK; }
static HRESULT __stdcall et_clone(IEnumMediaTypes *t, IEnumMediaTypes **o) { return E_NOTIMPL; }
static IEnumMediaTypesVtbl et_vt = {et_qi, et_add, et_rel, et_next, et_skip, et_reset, et_clone};

static HRESULT __stdcall p_qi(IPin *t, REFIID iid, void **o) {
    Source *s = FROM(p, t);
    HRESULT hr;
    if (IsEqualGUID(iid, &IID_IUnknown)) { *o = t; s->refs++; return S_OK; }
    hr = query(s, iid, o);
    LOG("    pin QueryInterface(%s) = %lX", name_of(iid), hr);
    return hr;
}
static ULONG __stdcall p_add(IPin *t) { return ++FROM(p, t)->refs; }
static ULONG __stdcall p_rel(IPin *t) { return --FROM(p, t)->refs; }

/* IPin::Connect as the base classes do it: the peer's ReceiveConnection
   with the pin's type, and its IMemInputPin where the pin pushes. */
static HRESULT __stdcall p_connect(IPin *t, IPin *peer, const AM_MEDIA_TYPE *mt) {
    Source *s = FROM(p, t);
    PIN_INFO i;
    FILTER_INFO fi;
    PIN_DIRECTION d = 9;
    CLSID c;
    char b[200], who[200];
    HRESULT hr;
    memset(&i, 0, sizeof i);
    memset(&fi, 0, sizeof fi);
    memset(&c, 0, sizeof c);
    IPin_QueryPinInfo(peer, &i);
    IPin_QueryDirection(peer, &d);
    if (i.pFilter) {
        IBaseFilter_QueryFilterInfo(i.pFilter, &fi);
        IBaseFilter_GetClassID(i.pFilter, &c);
        if (fi.pGraph) IFilterGraph_Release(fi.pGraph);
        IBaseFilter_Release(i.pFilter);
    }
    sprintf(who, "\"%ls\" of \"%ls\" %08lX, direction %d", i.achName, fi.achName, c.Data1, d);
    type_text(mt, b);
    LOG("    pin Connect(%s; %s)", who, b);
    if (s->peer) return VFW_E_ALREADY_CONNECTED;
    s->allocator_asked = 0;
    hr = IPin_ReceiveConnection(peer, t, &s->type);
    LOG("      ReceiveConnection = %lX", hr);
    if (FAILED(hr)) return s->connect_result = hr;
    if (!s->reader) {
        IMemAllocator *a = NULL;
        ALLOCATOR_PROPERTIES want = {4, 4608, 4, 0}, got;
        hr = IPin_QueryInterface(peer, &IID_IMemInputPin, (void **)&s->input);
        if (SUCCEEDED(hr)) hr = IMemInputPin_GetAllocator(s->input, &a);
        LOG("      GetAllocator = %lX", hr);
        if (SUCCEEDED(hr)) hr = IMemAllocator_SetProperties(a, &want, &got);
        if (SUCCEEDED(hr)) hr = IMemInputPin_NotifyAllocator(s->input, a, FALSE);
        LOG("      NotifyAllocator = %lX", hr);
        if (a) IMemAllocator_Release(a);
        if (FAILED(hr)) { IPin_Disconnect(peer); return hr; }
    }
    s->peer = peer;
    IPin_AddRef(peer);
    return S_OK;
}
static HRESULT __stdcall p_receive(IPin *t, IPin *peer, const AM_MEDIA_TYPE *mt) { LOG("    pin ReceiveConnection"); return E_UNEXPECTED; }
static HRESULT __stdcall p_disconnect(IPin *t) {
    Source *s = FROM(p, t);
    LOG("    pin Disconnect = %lX", s->peer ? S_OK : S_FALSE);
    if (!s->peer) return S_FALSE;
    if (s->input) IMemInputPin_Release(s->input);
    s->input = NULL;
    IPin_Release(s->peer);
    s->peer = NULL;
    return S_OK;
}
static HRESULT __stdcall p_connected(IPin *t, IPin **o) {
    Source *s = FROM(p, t);
    *o = s->peer;
    LOG("    pin ConnectedTo = %lX", s->peer ? S_OK : VFW_E_NOT_CONNECTED);
    if (!s->peer) return VFW_E_NOT_CONNECTED;
    IPin_AddRef(s->peer);
    return S_OK;
}
static HRESULT __stdcall p_ctype(IPin *t, AM_MEDIA_TYPE *o) {
    Source *s = FROM(p, t);
    LOG("    pin ConnectionMediaType");
    if (!s->peer) return VFW_E_NOT_CONNECTED;
    copy_type(o, &s->type);
    return S_OK;
}
static HRESULT __stdcall p_info(IPin *t, PIN_INFO *i) {
    Source *s = FROM(p, t);
    i->pFilter = &s->f;
    s->refs++;
    i->dir = PINDIR_OUTPUT;
    lstrcpyW(i->achName, L"Output");
    return S_OK;
}
static HRESULT __stdcall p_dir(IPin *t, PIN_DIRECTION *o) { *o = PINDIR_OUTPUT; return S_OK; }
static HRESULT __stdcall p_id(IPin *t, LPWSTR *o) {
    *o = CoTaskMemAlloc(20);
    lstrcpyW(*o, L"Output");
    return S_OK;
}
static HRESULT __stdcall p_accept(IPin *t, const AM_MEDIA_TYPE *mt) {
    Source *s = FROM(p, t);
    LOG("    pin QueryAccept");
    return IsEqualGUID(&mt->majortype, &s->type.majortype) && IsEqualGUID(&mt->subtype, &s->type.subtype) ? S_OK : S_FALSE;
}
static HRESULT __stdcall p_types(IPin *t, IEnumMediaTypes **o) {
    Types *e = calloc(1, sizeof *e);
    LOG("    pin EnumMediaTypes");
    e->e.lpVtbl = &et_vt;
    e->refs = 1;
    e->s = FROM(p, t);
    *o = &e->e;
    return S_OK;
}
static HRESULT __stdcall p_internal(IPin *t, IPin **o, ULONG *n) { LOG("    pin QueryInternalConnections"); return E_NOTIMPL; }
static HRESULT __stdcall p_eos(IPin *t) { return S_OK; }
static HRESULT __stdcall p_bf(IPin *t) { return S_OK; }
static HRESULT __stdcall p_ef(IPin *t) { return S_OK; }
static HRESULT __stdcall p_seg(IPin *t, REFERENCE_TIME a, REFERENCE_TIME b, double r) { return S_OK; }
static IPinVtbl p_vt = {p_qi, p_add, p_rel, p_connect, p_receive, p_disconnect, p_connected, p_ctype, p_info,
                        p_dir, p_id, p_accept, p_types, p_internal, p_eos, p_bf, p_ef, p_seg};

static HRESULT __stdcall r_qi(IAsyncReader *t, REFIID iid, void **o) { return p_qi(&FROM(r, t)->p, iid, o); }
static ULONG __stdcall r_add(IAsyncReader *t) { return ++FROM(r, t)->refs; }
static ULONG __stdcall r_rel(IAsyncReader *t) { return --FROM(r, t)->refs; }
static HRESULT __stdcall r_alloc(IAsyncReader *t, IMemAllocator *pref, ALLOCATOR_PROPERTIES *p, IMemAllocator **o) {
    ALLOCATOR_PROPERTIES got;
    HRESULT hr = S_OK;
    LOG("    reader RequestAllocator(%s)", pref ? "one preferred" : "0");
    FROM(r, t)->allocator_asked = 1;
    *o = pref;
    if (pref) IMemAllocator_AddRef(pref);
    else hr = CoCreateInstance(&CLSID_MemoryAllocator, 0, CLSCTX_INPROC_SERVER, &IID_IMemAllocator, (void **)o);
    if (SUCCEEDED(hr)) {
        if (!p->cbAlign) p->cbAlign = 1;
        hr = IMemAllocator_SetProperties(*o, p, &got);
    }
    return hr;
}
static LONG copy(Source *s, LONGLONG at, LONG n, BYTE *b) {
    if (at >= s->size) return 0;
    if (n > s->size - at) n = s->size - (LONG)at;
    memcpy(b, s->data + at, n);
    return n;
}
static void note(Source *s) {
    s->reads++;
    if (GetCurrentThreadId() != main_thread) s->other_thread = 1;
}
static HRESULT __stdcall r_request(IAsyncReader *t, IMediaSample *m, DWORD_PTR u) {
    Source *s = FROM(r, t);
    note(s);
    if (s->flushing || s->nq == 32) return VFW_E_WRONG_STATE;
    s->queued[s->nq] = m;
    s->user[s->nq++] = u;
    SetEvent(s->wake);
    return S_OK;
}
static HRESULT aligned(Source *s, IMediaSample *m) {
    REFERENCE_TIME a, b;
    BYTE *p;
    LONG n, got;
    IMediaSample_GetTime(m, &a, &b);
    IMediaSample_GetPointer(m, &p);
    n = (LONG)((b - a) / 10000000);
    got = copy(s, a / 10000000, n, p);
    IMediaSample_SetActualDataLength(m, got);
    return got == n ? S_OK : S_FALSE;
}
static HRESULT __stdcall r_wait(IAsyncReader *t, DWORD ms, IMediaSample **o, DWORD_PTR *u) {
    Source *s = FROM(r, t);
    HRESULT hr;
    int i;
    *o = NULL;
    if (!s->nq) WaitForSingleObject(s->wake, ms);
    if (!s->nq) return s->flushing ? VFW_E_WRONG_STATE : VFW_E_TIMEOUT;
    *o = s->queued[0];
    *u = s->user[0];
    for (i = 1; i < s->nq; i++) {
        s->queued[i - 1] = s->queued[i];
        s->user[i - 1] = s->user[i];
    }
    s->nq--;
    hr = aligned(s, *o);
    return hr;
}
static HRESULT __stdcall r_aligned(IAsyncReader *t, IMediaSample *m) { note(FROM(r, t)); return aligned(FROM(r, t), m); }
static HRESULT __stdcall r_sync(IAsyncReader *t, LONGLONG at, LONG n, BYTE *b) {
    Source *s = FROM(r, t);
    LONG got = copy(s, at, n, b);
    if (!s->reads) LOG("    reader SyncRead, the first read");
    note(s);
    return got == n ? S_OK : S_FALSE;
}
static HRESULT __stdcall r_length(IAsyncReader *t, LONGLONG *a, LONGLONG *b) {
    LOG("    reader Length");
    *a = *b = FROM(r, t)->size + FROM(r, t)->more;
    return S_OK;
}
static HRESULT __stdcall r_bf(IAsyncReader *t) { LOG("    reader BeginFlush"); FROM(r, t)->flushing = 1; SetEvent(FROM(r, t)->wake); return S_OK; }
static HRESULT __stdcall r_ef(IAsyncReader *t) { LOG("    reader EndFlush"); FROM(r, t)->flushing = 0; return S_OK; }
static IAsyncReaderVtbl r_vt = {r_qi, r_add, r_rel, r_alloc, r_request, r_wait, r_aligned, r_sync, r_length, r_bf, r_ef};

static void load(Source *s, const char *file) {
    FILE *f = fopen(file, "rb");
    if (!f) { say("  no file %s", file); s->data = calloc(1, 1); return; }
    fseek(f, 0, SEEK_END);
    s->size = ftell(f);
    rewind(f);
    s->data = malloc(s->size + 1);
    fread(s->data, 1, s->size, f);
    fclose(f);
}

static Source *source(const char *file, const GUID *major, const GUID *sub, int reader) {
    Source *s = calloc(1, sizeof *s);
    s->f.lpVtbl = &f_vt;
    s->p.lpVtbl = &p_vt;
    s->r.lpVtbl = &r_vt;
    s->refs = 1;
    s->reader = reader;
    s->wake = CreateEventA(0, 0, 0, 0);
    s->type.majortype = *major;
    s->type.subtype = *sub;
    s->type.bFixedSizeSamples = TRUE;
    s->type.lSampleSize = 1;
    if (file) load(s, file);
    return s;
}

static void audio_type(Source *s, WORD tag) {
    s->wf.wFormatTag = tag;
    s->wf.nChannels = 2;
    s->wf.nSamplesPerSec = 44100;
    s->wf.wBitsPerSample = tag == 1 ? 16 : 0;
    s->wf.nBlockAlign = tag == 1 ? 4 : 1;
    s->wf.nAvgBytesPerSec = tag == 1 ? 176400 : 16000;
    s->type.formattype = FORMAT_WaveFormatEx;
    s->type.cbFormat = sizeof s->wf;
    s->type.pbFormat = (BYTE *)&s->wf;
    s->type.lSampleSize = s->wf.nBlockAlign;
}

static void filters(IGraphBuilder *g) {
    IEnumFilters *e = NULL;
    IBaseFilter *f;
    if (IGraphBuilder_EnumFilters(g, &e) != S_OK) return;
    while (IEnumFilters_Next(e, 1, &f, 0) == S_OK) {
        FILTER_INFO i;
        CLSID c;
        IEnumPins *pins = NULL;
        IPin *p;
        char line[600];
        memset(&c, 0, sizeof c);
        IBaseFilter_QueryFilterInfo(f, &i);
        if (i.pGraph) IFilterGraph_Release(i.pGraph);
        IBaseFilter_GetClassID(f, &c);
        sprintf(line, "  filter \"%ls\" %08lX:", i.achName, c.Data1);
        quiet = 1;
        IBaseFilter_EnumPins(f, &pins);
        while (pins && IEnumPins_Next(pins, 1, &p, 0) == S_OK) {
            PIN_INFO pi;
            IPin *to = NULL;
            AM_MEDIA_TYPE mt;
            IPin_QueryPinInfo(p, &pi);
            if (pi.pFilter) IBaseFilter_Release(pi.pFilter);
            IPin_ConnectedTo(p, &to);
            sprintf(line + strlen(line), " %s \"%ls\"", pi.dir ? "out" : "in", pi.achName);
            if (to) {
                IPin_Release(to);
                memset(&mt, 0, sizeof mt);
                if (SUCCEEDED(IPin_ConnectionMediaType(p, &mt)))
                    sprintf(line + strlen(line), " %s/%s", name_of(&mt.majortype), name_of(&mt.subtype));
            } else
                strcat(line, " free");
            IPin_Release(p);
        }
        if (pins) IEnumPins_Release(pins);
        quiet = 0;
        say("%s", line);
        IBaseFilter_Release(f);
    }
    IEnumFilters_Release(e);
}

static void play(IGraphBuilder *g, Source *s) {
    IMediaControl *c = NULL;
    IMediaEventEx *ev = NULL;
    IMediaSeeking *sk = NULL;
    IBasicAudio *ba = NULL;
    LONGLONG d = -1;
    long code = 0, v = 1;
    HRESULT hr;
    IGraphBuilder_QueryInterface(g, &IID_IMediaControl, (void **)&c);
    IGraphBuilder_QueryInterface(g, &IID_IMediaEventEx, (void **)&ev);
    IGraphBuilder_QueryInterface(g, &IID_IMediaSeeking, (void **)&sk);
    IGraphBuilder_QueryInterface(g, &IID_IBasicAudio, (void **)&ba);
    hr = IMediaSeeking_GetDuration(sk, &d);
    say("  GetDuration = %lX, %ld ms", hr, (long)(d / 10000));
    hr = IBasicAudio_get_Volume(ba, &v);
    say("  get_Volume = %lX, %ld", hr, v);
    s->reads = 0;
    s->other_thread = 0;
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    say("  Render while it runs = %lX", IGraphBuilder_Render(g, &s->p));
    hr = IMediaEventEx_WaitForCompletion(ev, 20000, &code);
    say("  WaitForCompletion = %lX, event %ld; the source was read: %d, by another thread: %d", hr, code,
        s->reads > 0, s->other_thread);
    d = 0;
    hr = IMediaSeeking_SetPositions(sk, &d, AM_SEEKING_AbsolutePositioning, NULL, 0);
    say("  SetPositions(0) = %lX", hr);
    hr = IMediaEventEx_WaitForCompletion(ev, 20000, &code);
    say("  WaitForCompletion = %lX, event %ld", hr, code);
    say("  Stop = %lX", IMediaControl_Stop(c));
    IBasicAudio_Release(ba);
    IMediaSeeking_Release(sk);
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
}

#define ADD_LAYER3 1
#define NOT_ADDED 2
#define AGAIN 4
#define DONT_PLAY 8

/* What RenderFile says of a file that Render gets through a pin. */
static void file(const char *title, const WCHAR *name) {
    IGraphBuilder *g = NULL;
    say("%s", title);
    CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder, (void **)&g);
    say("  RenderFile = %lX", IGraphBuilder_RenderFile(g, name, NULL));
    say("  the graph's Release = %lu", IGraphBuilder_Release(g));
}

static void run(const char *title, Source *s, int flags) {
    IGraphBuilder *g = NULL;
    IBaseFilter *dec = NULL;
    HRESULT hr;
    say("%s", title);
    CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder, (void **)&g);
    if (!(flags & NOT_ADDED)) say("  AddFilter = %lX", IGraphBuilder_AddFilter(g, &s->f, L"Source"));
    if (flags & ADD_LAYER3) {
        hr = CoCreateInstance(&CLSID_Layer3, 0, CLSCTX_INPROC_SERVER, &IID_IBaseFilter, (void **)&dec);
        say("  decoder = %lX", hr);
        if (dec) {
            say("  AddFilter = %lX", IGraphBuilder_AddFilter(g, dec, L"Decoder"));
            IBaseFilter_Release(dec);
        }
    }
    hr = IGraphBuilder_Render(g, &s->p);
    say("  Render = %lX", hr);
    filters(g);
    if (flags & AGAIN) {
        say("  Render again = %lX", IGraphBuilder_Render(g, &s->p));
        filters(g);
    }
    if (SUCCEEDED(hr) && !(flags & DONT_PLAY)) play(g, s);
    if (flags & AGAIN) {
        IPin *peer = s->peer;
        say("  Disconnect of the pin = %lX", IGraphBuilder_Disconnect(g, &s->p));
        filters(g);
        if (peer) say("  Render once it is free = %lX", IGraphBuilder_Render(g, &s->p));
        filters(g);
    }
    say("  the graph's Release = %lu", IGraphBuilder_Release(g));
    say("  the source: %ld references, connected %d, in a graph %d", s->refs, s->peer != 0, s->graph != 0);
}

static void window(const char *when) {
    HWND w = FindWindowA(NULL, "ActiveMovie Window");
    say("  %s: a window %s, visible %d", when, w ? "exists" : "doesn't exist", w ? IsWindowVisible(w) : 0);
}

static void left(Source *s) {
    say("  the source: %ld references, connected %d, in a graph %d, state %d", s->refs, s->peer != 0, s->graph != 0, s->state);
}

static IGraphBuilder *with(Source *s, IMediaControl **c, IMediaEventEx **ev) {
    IGraphBuilder *g = NULL;
    CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder, (void **)&g);
    IGraphBuilder_AddFilter(g, &s->f, L"Source");
    IGraphBuilder_QueryInterface(g, &IID_IMediaControl, (void **)c);
    IGraphBuilder_QueryInterface(g, &IID_IMediaEventEx, (void **)ev);
    return g;
}

static void ends(IMediaEventEx *ev) {
    long code = 0;
    HRESULT hr = IMediaEventEx_WaitForCompletion(ev, 20000, &code);
    say("  WaitForCompletion = %lX, event %ld", hr, code);
}

static void duration(IGraphBuilder *g) {
    IMediaSeeking *sk = NULL;
    LONGLONG d = -1;
    HRESULT hr;
    IGraphBuilder_QueryInterface(g, &IID_IMediaSeeking, (void **)&sk);
    hr = IMediaSeeking_GetDuration(sk, &d);
    say("  GetDuration = %lX, %ld ms", hr, (long)(d / 10000));
    IMediaSeeking_Release(sk);
}

#define MP3 source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1)

/* What happens to a graph that plays through a pin, other than Stop. */
static void while_it_plays(void) {
    IMediaControl *c;
    IMediaEventEx *ev;
    IGraphBuilder *g;
    char answer[64];
    Source *s = MP3;
    say("a graph released while it runs");
    g = with(s, &c, &ev);
    say("  Render = %lX", IGraphBuilder_Render(g, &s->p));
    window("after Render");
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    Sleep(300);
    window("while it runs");
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
    say("  the graph's Release = %lu", IGraphBuilder_Release(g));
    left(s);

    say("the source removed while the graph runs");
    s = MP3;
    g = with(s, &c, &ev);
    say("  Render = %lX", IGraphBuilder_Render(g, &s->p));
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    say("  RemoveFilter = %lX", IGraphBuilder_RemoveFilter(g, &s->f));
    left(s);
    filters(g);
    say("  AddFilter = %lX", IGraphBuilder_AddFilter(g, &s->f, L"Source"));
    say("  Render again = %lX", IGraphBuilder_Render(g, &s->p));
    say("  Stop = %lX", IMediaControl_Stop(c));
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
    say("  the graph's Release = %lu", IGraphBuilder_Release(g));
    left(s);

    say("a free pin rendered while the graph runs");
    s = MP3;
    g = with(s, &c, &ev);
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    say("  Render = %lX", IGraphBuilder_Render(g, &s->p));
    filters(g);
    s->reads = 0;
    ends(ev);
    left(s);
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    ends(ev);
    say("  Stop = %lX", IMediaControl_Stop(c));
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    ends(ev);
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
    IGraphBuilder_Release(g);

    say("RenderFile after Render, and the source removed");
    s = MP3;
    g = with(s, &c, &ev);
    say("  Render = %lX", IGraphBuilder_Render(g, &s->p));
    say("  RenderFile = %lX", IGraphBuilder_RenderFile(g, L"C:\\PRB\\TONE.WAV", NULL));
    filters(g);
    say("  RemoveFilter = %lX", IGraphBuilder_RemoveFilter(g, &s->f));
    left(s);
    filters(g);
    duration(g);
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    ends(ev);
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
    IGraphBuilder_Release(g);

    say("Reconnect of the pin");
    s = MP3;
    g = with(s, &c, &ev);
    say("  Render = %lX", IGraphBuilder_Render(g, &s->p));
    say("  Reconnect = %lX", IGraphBuilder_Reconnect(g, &s->p));
    filters(g);
    duration(g);
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    say("  Reconnect while it runs = %lX", IGraphBuilder_Reconnect(g, &s->p));
    ends(ev);
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
    IGraphBuilder_Release(g);

    say("MCI's MPEGVideo with an MP3");
    say("  open = %lu", mciSendStringA("open C:\\PRB\\TONE.MP3 type mpegvideo alias m", NULL, 0, NULL));
    say("  play = %lu", mciSendStringA("play m", NULL, 0, NULL));
    Sleep(300);
    strcpy(answer, "");
    say("  status window handle = %lu", mciSendStringA("status m window handle", answer, sizeof answer, NULL));
    say("  the handle is %s, visible %d", atoi(answer) ? "a window" : "0", IsWindowVisible((HWND)atoi(answer)));
    window("while it plays");
    mciSendStringA("close m", NULL, 0, NULL);
}

/* Every event up to the play's end. */
static void events(IMediaEventEx *ev) {
    long code = 0;
    LONG_PTR a, b;
    HRESULT hr;
    while ((hr = IMediaEventEx_GetEvent(ev, &code, &a, &b, 20000)) == S_OK) {
        say("  event %ld: %lX %lX", code, (long)a, (long)b);
        IMediaEventEx_FreeEventParams(ev, code, a, b);
        if (code == EC_COMPLETE || code == EC_ERRORABORT) return;
    }
    say("  GetEvent = %lX", hr);
}

/* One stream alone, or two in one graph. */
static void plain(const char *title, Source *s, Source *second, int file_first, int reconnect) {
    IMediaControl *c;
    IMediaEventEx *ev;
    IGraphBuilder *g;
    say("%s", title);
    g = with(s, &c, &ev);
    if (file_first) say("  RenderFile = %lX", IGraphBuilder_RenderFile(g, L"C:\\PRB\\TONE.WAV", NULL));
    say("  Render = %lX", IGraphBuilder_Render(g, &s->p));
    if (second) {
        say("  AddFilter of a second = %lX", IGraphBuilder_AddFilter(g, &second->f, L"Second"));
        say("  Render of its pin = %lX", IGraphBuilder_Render(g, &second->p));
    }
    filters(g);
    duration(g);
    say("  Run = %lX", IMediaControl_Run(c) & ~1);
    if (reconnect) {
        Sleep(300);
        say("  Reconnect while it plays = %lX", IGraphBuilder_Reconnect(g, &s->p));
    }
    events(ev);
    say("  Stop = %lX", IMediaControl_Stop(c));
    IMediaEventEx_Release(ev);
    IMediaControl_Release(c);
    IGraphBuilder_Release(g);
}

/* The input pin of a filter of Windows', rendered. */
static void input_pin(void) {
    IGraphBuilder *g = NULL;
    IBaseFilter *dec = NULL;
    IPin *in = NULL, *o = NULL;
    say("pins that can't be rendered");
    CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder, (void **)&g);
    CoCreateInstance(&CLSID_Layer3, 0, CLSCTX_INPROC_SERVER, &IID_IBaseFilter, (void **)&dec);
    say("  Render(0) = %lX", IGraphBuilder_Render(g, NULL));
    if (dec) {
        IBaseFilter_FindPin(dec, L"In", &in);
        IBaseFilter_FindPin(dec, L"Out", &o);
        say("  an input pin, its filter not in the graph = %lX", IGraphBuilder_Render(g, in));
        IGraphBuilder_AddFilter(g, dec, L"Decoder");
        say("  an input pin = %lX", IGraphBuilder_Render(g, in));
        say("  an output pin that has no types yet = %lX", IGraphBuilder_Render(g, o));
        filters(g);
        IPin_Release(in);
        IPin_Release(o);
        IBaseFilter_Release(dec);
    }
    IGraphBuilder_Release(g);
}

/* A fault ends the log with its place. */
static LONG WINAPI fault(EXCEPTION_POINTERS *e) {
    MEMORY_BASIC_INFORMATION m = {0};
    char name[MAX_PATH] = "";
    DWORD *sp = (DWORD *)e->ContextRecord->Esp;
    int i;
    quiet = 0;
    say("fault %lX at %lX, address %lX, thread %s", e->ExceptionRecord->ExceptionCode, e->ContextRecord->Eip,
        (DWORD)e->ExceptionRecord->ExceptionInformation[1], GetCurrentThreadId() == main_thread ? "main" : "other");
    VirtualQuery((void *)e->ContextRecord->Eip, &m, sizeof m);
    GetModuleFileNameA(m.AllocationBase, name, MAX_PATH);
    say("  in %s", name);
    for (i = 0; i < 64; i++)
        if (sp[i] >= 0x400000 && sp[i] < 0x440000) say("  stack +%d: %lX", i * 4, sp[i]);
    if (!part) say("done");
    fclose(out);
    ExitProcess(1);
    return 1;
}

/* Whether the machine's sound opens, which decides what Render does. */
static void sound(void) {
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 2, 44100, 176400, 4, 16, 0};
    HWAVEOUT w = NULL;
    HMODULE ds = LoadLibraryA("DSOUND.DLL");
    HRESULT(WINAPI * create)(void *, IUnknown **, void *) = (void *)GetProcAddress(ds, "DirectSoundCreate");
    IUnknown *d = NULL;
    MMRESULT r;
    HRESULT hr;
    int tries = 0;
    say("sound devices: %u", waveOutGetNumDevs());
    /* Windows' start sound has the device at first. */
    for (r = MMSYSERR_ALLOCATED; r == MMSYSERR_ALLOCATED && tries < 90; tries++) {
        r = waveOutOpen(&w, WAVE_MAPPER, &f, 0, 0, 0);
        if (r == MMSYSERR_ALLOCATED) Sleep(1000);
    }
    say("  waveOutOpen = %u", r);
    if (!r) waveOutClose(w);
    for (hr = DSERR_ALLOCATED; hr == DSERR_ALLOCATED && tries < 90; tries++) {
        hr = create ? create(NULL, &d, NULL) : 1;
        if (hr == DSERR_ALLOCATED) Sleep(1000);
    }
    say("  DirectSoundCreate = %lX", hr);
    if (d) IUnknown_Release(d);
}

static void child(char *line) {
    STARTUPINFOA si = {sizeof si};
    PROCESS_INFORMATION pi;
    if (!CreateProcessA("C:\\PRB\\RENDER.EXE", line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) return;
    WaitForSingleObject(pi.hProcess, 60000);
}

int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
    Source *s;
    static const GUID unknown = {0x12345678, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};
    part = strstr(c, "sound") ? 1 : strstr(c, "pictures") ? 2 : 0;
    out = fopen("C:\\PRB\\RENDER.TXT", part ? "a" : "w");
    main_thread = GetCurrentThreadId();
    SetUnhandledExceptionFilter(fault);
    CoInitialize(NULL);
    if (part == 1) run("AVI whose sound no codec takes", source("C:\\PRB\\PICT.AVI", &MEDIATYPE_Stream, &SUB_AVI, 1), DONT_PLAY);
    if (part == 2) run("AVI whose pictures no codec takes, with sound", source("C:\\PRB\\PART.AVI", &MEDIATYPE_Stream, &SUB_AVI, 1), DONT_PLAY);
    if (part) {
        fclose(out);
        return 0;
    }
    sound();
    input_pin();
    run("MP3, Stream/MPEG1Audio", source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1), 0);
    run("MP3, Stream/MPEG1Audio, the decoder added", source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1), ADD_LAYER3 | AGAIN);
    run("MP3, Stream/NULL", source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &GUID_NULL, 1), DONT_PLAY);
    run("MP3, Stream/WAVE", source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_WAVE, 1), DONT_PLAY);
    run("WAV, Stream/WAVE", source("C:\\PRB\\TONE.WAV", &MEDIATYPE_Stream, &SUB_WAVE, 1), 0);
    run("WAV, Stream/MPEG1Audio", source("C:\\PRB\\TONE.WAV", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1), DONT_PLAY);
    run("AVI, Stream/Avi", source("C:\\PRB\\TEST.AVI", &MEDIATYPE_Stream, &SUB_AVI, 1), DONT_PLAY);
    run("AVI with sound, Stream/Avi", source("C:\\PRB\\BOTH.AVI", &MEDIATYPE_Stream, &SUB_AVI, 1), DONT_PLAY);
    run("AVI whose pictures no codec takes, alone", source("C:\\PRB\\NONE.AVI", &MEDIATYPE_Stream, &SUB_AVI, 1), DONT_PLAY);
    run("not a film, Stream/MPEG1Audio", source("C:\\PRB\\RENDER.EXE", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1), DONT_PLAY);
    s = source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1);
    s->size = 0;
    run("an empty file, Stream/MPEG1Audio", s, DONT_PLAY);
    run("MP3, Stream/MPEG1Audio, no IAsyncReader", source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 0), DONT_PLAY);
    run("a major type of the program's own", source("C:\\PRB\\TONE.MP3", &unknown, &unknown, 1), DONT_PLAY);
    run("the source not in the graph", source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1), NOT_ADDED | DONT_PLAY);
    s = source(NULL, &MEDIATYPE_Audio, &SUB_PCM, 0);
    audio_type(s, 1);
    run("a pin that pushes PCM", s, DONT_PLAY);
    s = source(NULL, &MEDIATYPE_Audio, &SUB_MP3, 0);
    audio_type(s, 0x55);
    run("a pin that pushes MP3", s, DONT_PLAY);
    s = source("C:\\PRB\\TONE.MP3", &MEDIATYPE_Stream, &SUB_MPEG1AUDIO, 1);
    s->more = 5000;
    run("MP3, shorter than Length says by 5000 bytes", s, 0);
    s = source("C:\\PRB\\TONE.WAV", &MEDIATYPE_Stream, &SUB_WAVE, 1);
    s->more = 5000;
    run("WAV, shorter than Length says by 5000 bytes", s, 0);
    while_it_plays();
#define WAV source("C:\\PRB\\TONE.WAV", &MEDIATYPE_Stream, &SUB_WAVE, 1)
    plain("WAV alone", WAV, NULL, 0, 0);
    plain("WAV, Reconnect while it plays", WAV, NULL, 0, 1);
    plain("RenderFile, then Render", MP3, NULL, 1, 0);
    plain("two pins in one graph", MP3, WAV, 0, 0);
    file("RenderFile, AVI with sound", L"C:\\PRB\\BOTH.AVI");
    file("RenderFile, AVI with A-law sound", L"C:\\PRB\\ALAW.AVI");
    file("RenderFile, AVI with u-law sound", L"C:\\PRB\\ULAW.AVI");
    file("RenderFile, AVI with TrueSpeech sound", L"C:\\PRB\\TRUE.AVI");
    file("RenderFile, AVI with GSM 6.10 sound", L"C:\\PRB\\GSM.AVI");
    file("RenderFile, AVI with MPEG layer I sound", L"C:\\PRB\\MPA1.AVI");
    file("RenderFile, AVI whose sound no codec takes", L"C:\\PRB\\PICT.AVI");
    file("RenderFile, AVI whose pictures no codec takes, with sound", L"C:\\PRB\\PART.AVI");
    file("RenderFile, AVI whose pictures no codec takes, alone", L"C:\\PRB\\NONE.AVI");
    /* Windows 98 SE can fault in these, so each has its own process. */
    fclose(out);
    child("render.exe sound");
    child("render.exe pictures");
    out = fopen("C:\\PRB\\RENDER.TXT", "a");
    say("done");
    fclose(out);
    return 0;
}
