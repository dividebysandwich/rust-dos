/*
 * IGraphBuilder::Render of an output pin of the program's own source
 * filter, which gives a file's bytes through IAsyncReader: what Windows 98
 * SE returned (fixtures/probe-dshow-render-pin). rust-dos's own test,
 * written with Wine's test framework.
 *
 * Copyright the rust-dos authors
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#define COBJMACROS

#include <stddef.h>

#include "wine/test.h"
#include "dshow.h"

/* A media type of the program's own. */
static const GUID unknown_type = {0x12345678, 1, 2, {3, 4, 5, 6, 7, 8, 9, 10}};

/* A tenth of a second of sound at 8000 samples a second. */
#define SAMPLES 800
static BYTE wav[44 + SAMPLES];

static void make_wav(void)
{
    static const BYTE start[44] = {
        'R', 'I', 'F', 'F', (36 + SAMPLES) & 255, (36 + SAMPLES) >> 8, 0, 0,
        'W', 'A', 'V', 'E', 'f', 'm', 't', ' ', 16, 0, 0, 0, 1, 0, 1, 0,
        0x40, 0x1F, 0, 0, 0x40, 0x1F, 0, 0, 1, 0, 8, 0,
        'd', 'a', 't', 'a', SAMPLES & 255, SAMPLES >> 8, 0, 0};
    int i;

    memcpy(wav, start, 44);
    for (i = 0; i < SAMPLES; i++)
        wav[44 + i] = i & 16 ? 0xC0 : 0x40;
}

/* The source: a filter, its output pin and the pin's reader, with one
 * count of references. */
typedef struct
{
    IBaseFilter f;
    IPin p;
    IAsyncReader r;
    LONG refs;
    AM_MEDIA_TYPE type;
    const BYTE *data;
    LONG size;
    IPin *peer;
    IFilterGraph *graph;
    FILTER_STATE state;
    IReferenceClock *clock;
    BOOL reader;
    int connects, reads, allocators;
    HRESULT received;
} Source;

#define FROM(field, x) ((Source *)((char *)(x) - offsetof(Source, field)))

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
static HRESULT __stdcall f_stop(IBaseFilter *t) { FROM(f, t)->state = State_Stopped; return S_OK; }
static HRESULT __stdcall f_pause(IBaseFilter *t) { FROM(f, t)->state = State_Paused; return S_OK; }
static HRESULT __stdcall f_run(IBaseFilter *t, REFERENCE_TIME x) { FROM(f, t)->state = State_Running; return S_OK; }
static HRESULT __stdcall f_state(IBaseFilter *t, DWORD ms, FILTER_STATE *o) { *o = FROM(f, t)->state; return S_OK; }
static HRESULT __stdcall f_setclock(IBaseFilter *t, IReferenceClock *c) {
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
    return hr;
}
static ULONG __stdcall p_add(IPin *t) { return ++FROM(p, t)->refs; }
static ULONG __stdcall p_rel(IPin *t) { return --FROM(p, t)->refs; }

/* IPin::Connect as the base classes do it, for the pin's only type. */
static HRESULT __stdcall p_connect(IPin *t, IPin *peer, const AM_MEDIA_TYPE *mt) {
    Source *s = FROM(p, t);
    s->connects++;
    if (s->peer) return VFW_E_ALREADY_CONNECTED;
    s->received = IPin_ReceiveConnection(peer, t, &s->type);
    if (FAILED(s->received)) return s->received;
    s->peer = peer;
    IPin_AddRef(peer);
    return S_OK;
}
static HRESULT __stdcall p_receive(IPin *t, IPin *peer, const AM_MEDIA_TYPE *mt) { return E_UNEXPECTED; }
static HRESULT __stdcall p_disconnect(IPin *t) {
    Source *s = FROM(p, t);
    if (!s->peer) return S_FALSE;
    IPin_Release(s->peer);
    s->peer = NULL;
    return S_OK;
}
static HRESULT __stdcall p_connected(IPin *t, IPin **o) {
    Source *s = FROM(p, t);
    *o = s->peer;
    if (!s->peer) return VFW_E_NOT_CONNECTED;
    IPin_AddRef(s->peer);
    return S_OK;
}
static HRESULT __stdcall p_ctype(IPin *t, AM_MEDIA_TYPE *o) {
    Source *s = FROM(p, t);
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
    return IsEqualGUID(&mt->majortype, &s->type.majortype) && IsEqualGUID(&mt->subtype, &s->type.subtype) ? S_OK : S_FALSE;
}
static HRESULT __stdcall p_types(IPin *t, IEnumMediaTypes **o) {
    Types *e = calloc(1, sizeof *e);
    e->e.lpVtbl = &et_vt;
    e->refs = 1;
    e->s = FROM(p, t);
    *o = &e->e;
    return S_OK;
}
static HRESULT __stdcall p_internal(IPin *t, IPin **o, ULONG *n) { return E_NOTIMPL; }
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
    FROM(r, t)->allocators++;
    *o = pref;
    if (pref) IMemAllocator_AddRef(pref);
    else hr = CoCreateInstance(&CLSID_MemoryAllocator, 0, CLSCTX_INPROC_SERVER, &IID_IMemAllocator, (void **)o);
    if (SUCCEEDED(hr)) {
        if (!p->cbAlign) p->cbAlign = 1;
        hr = IMemAllocator_SetProperties(*o, p, &got);
    }
    return hr;
}
static LONG copy_bytes(Source *s, LONGLONG at, LONG n, BYTE *b)
{
    s->reads++;
    if (at >= s->size) return 0;
    if (n > s->size - at) n = s->size - (LONG)at;
    memcpy(b, s->data + at, n);
    return n;
}
/* Windows' splitter reads the sound with Request and WaitForNext, from a
 * thread of its own: one sample at a time is enough for it. */
static IMediaSample *queued[16];
static DWORD_PTR queued_user[16];
static int queued_count, flushing;
static HANDLE wake;
static HRESULT __stdcall r_request(IAsyncReader *t, IMediaSample *m, DWORD_PTR u) {
    if (flushing || queued_count == 16) return VFW_E_WRONG_STATE;
    queued[queued_count] = m;
    queued_user[queued_count++] = u;
    SetEvent(wake);
    return S_OK;
}
static HRESULT __stdcall r_aligned(IAsyncReader *t, IMediaSample *m) {
    REFERENCE_TIME a, b;
    BYTE *p;
    LONG n, got;
    IMediaSample_GetTime(m, &a, &b);
    IMediaSample_GetPointer(m, &p);
    n = (LONG)((b - a) / 10000000);
    got = copy_bytes(FROM(r, t), a / 10000000, n, p);
    IMediaSample_SetActualDataLength(m, got);
    return got == n ? S_OK : S_FALSE;
}
static HRESULT __stdcall r_wait(IAsyncReader *t, DWORD ms, IMediaSample **o, DWORD_PTR *u) {
    int i;
    *o = NULL;
    if (!queued_count) WaitForSingleObject(wake, ms);
    if (!queued_count) return flushing ? VFW_E_WRONG_STATE : VFW_E_TIMEOUT;
    *o = queued[0];
    *u = queued_user[0];
    for (i = 1; i < queued_count; i++) {
        queued[i - 1] = queued[i];
        queued_user[i - 1] = queued_user[i];
    }
    queued_count--;
    return r_aligned(t, *o);
}
static HRESULT __stdcall r_sync(IAsyncReader *t, LONGLONG at, LONG n, BYTE *b) {
    return copy_bytes(FROM(r, t), at, n, b) == n ? S_OK : S_FALSE;
}
static HRESULT __stdcall r_length(IAsyncReader *t, LONGLONG *a, LONGLONG *b) {
    *a = *b = FROM(r, t)->size;
    return S_OK;
}
static HRESULT __stdcall r_bf(IAsyncReader *t) { flushing = 1; SetEvent(wake); return S_OK; }
static HRESULT __stdcall r_ef(IAsyncReader *t) { flushing = 0; return S_OK; }
static IAsyncReaderVtbl r_vt = {r_qi, r_add, r_rel, r_alloc, r_request, r_wait, r_aligned, r_sync, r_length, r_bf, r_ef};

static void init_source(Source *s, const GUID *major, const GUID *sub, const BYTE *data, LONG size)
{
    memset(s, 0, sizeof *s);
    s->f.lpVtbl = &f_vt;
    s->p.lpVtbl = &p_vt;
    s->r.lpVtbl = &r_vt;
    s->refs = 1;
    s->reader = TRUE;
    s->data = data;
    s->size = size;
    s->type.majortype = *major;
    s->type.subtype = *sub;
    s->type.bFixedSizeSamples = TRUE;
    s->type.lSampleSize = 1;
}

static IGraphBuilder *new_graph(void)
{
    IGraphBuilder *graph = NULL;
    HRESULT hr = CoCreateInstance(&CLSID_FilterGraph, NULL, CLSCTX_INPROC_SERVER,
                                  &IID_IGraphBuilder, (void **)&graph);
    ok(hr == S_OK, "CoCreateInstance failed with %08x\n", hr);
    return graph;
}

/* Renders the pin of `s`, which can't be: what Render returns. */
static void test_refused(const char *what, Source *s, HRESULT expected)
{
    IGraphBuilder *graph = new_graph();
    HRESULT hr;

    if (!graph) return;
    IGraphBuilder_AddFilter(graph, &s->f, NULL);
    hr = IGraphBuilder_Render(graph, &s->p);
    ok(hr == expected, "%s: expected %08x, got %08x\n", what, expected, hr);
    ok(s->peer == NULL, "%s: the pin is connected\n", what);
    IGraphBuilder_Release(graph);
    ok(s->refs == 1, "%s: %d references are left\n", what, s->refs);
}

static void test_pins(void)
{
    static const BYTE none[1];
    IGraphBuilder *graph = new_graph();
    Source s;
    HRESULT hr;

    if (!graph) return;
    hr = IGraphBuilder_Render(graph, NULL);
    ok(hr == E_POINTER, "expected E_POINTER, got %08x\n", hr);
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_WAVE, wav, sizeof wav);
    hr = IGraphBuilder_Render(graph, &s.p);
    ok(hr == VFW_E_NOT_IN_GRAPH, "expected VFW_E_NOT_IN_GRAPH, got %08x\n", hr);
    ok(s.refs == 1, "%d references are left\n", s.refs);
    IGraphBuilder_Release(graph);

    init_source(&s, &unknown_type, &unknown_type, wav, sizeof wav);
    test_refused("an unknown type", &s, VFW_E_CANNOT_RENDER);
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_MPEG1Audio, wav, sizeof wav);
    test_refused("a WAV file as MPEG", &s, VFW_E_CANNOT_RENDER);
    ok(s.received == E_INVALIDARG, "ReceiveConnection gave %08x\n", s.received);
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_MPEG1Audio, none, 0);
    test_refused("an empty file", &s, VFW_E_TYPE_NOT_ACCEPTED);
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_WAVE, wav + 44, SAMPLES);
    test_refused("samples as a WAV file", &s, VFW_E_INVALID_FILE_FORMAT);
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_MPEG1Audio, wav, sizeof wav);
    s.reader = FALSE;
    test_refused("no IAsyncReader", &s, VFW_E_CANNOT_RENDER);
}

static void test_play(void)
{
    IGraphBuilder *graph = new_graph();
    IMediaControl *control = NULL;
    IMediaEvent *event = NULL;
    IMediaSeeking *seeking = NULL;
    PIN_INFO info;
    LONGLONG duration = 0;
    long code = 0;
    Source s;
    HRESULT hr;

    if (!graph) return;
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_WAVE, wav, sizeof wav);
    IGraphBuilder_AddFilter(graph, &s.f, NULL);
    hr = IGraphBuilder_Render(graph, &s.p);
    if (hr == VFW_E_NO_AUDIO_HARDWARE)
    {
        skip("no sound device\n");
        IGraphBuilder_Release(graph);
        return;
    }
    ok(hr == S_OK, "Render failed with %08x\n", hr);
    ok(s.connects == 1, "the pin was connected %d times\n", s.connects);
    ok(s.allocators == 1, "RequestAllocator was called %d times\n", s.allocators);
    ok(s.peer != NULL, "the pin isn't connected\n");
    if (s.peer)
    {
        memset(&info, 0, sizeof info);
        hr = IPin_QueryPinInfo(s.peer, &info);
        ok(hr == S_OK, "QueryPinInfo failed with %08x\n", hr);
        ok(info.dir == PINDIR_INPUT, "the direction is %d\n", info.dir);
        ok(info.pFilter != NULL, "the pin has no filter\n");
        if (info.pFilter) IBaseFilter_Release(info.pFilter);
    }
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaEvent, (void **)&event);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaSeeking, (void **)&seeking);
    hr = IMediaSeeking_GetDuration(seeking, &duration);
    ok(hr == S_OK, "GetDuration failed with %08x\n", hr);
    ok(duration == 1000000, "the duration is %d\n", (int)duration);
    hr = IMediaControl_Run(control);
    ok(SUCCEEDED(hr), "Run failed with %08x\n", hr);
    hr = IMediaEvent_WaitForCompletion(event, 10000, &code);
    ok(hr == S_OK, "WaitForCompletion failed with %08x\n", hr);
    ok(code == EC_COMPLETE, "the event is %ld\n", code);
    ok(s.reads > 0, "nothing was read\n");
    IMediaControl_Stop(control);
    IMediaSeeking_Release(seeking);
    IMediaEvent_Release(event);
    IMediaControl_Release(control);
    IGraphBuilder_Release(graph);
    ok(s.peer == NULL, "the pin is still connected\n");
    ok(s.refs == 1, "%d references are left\n", s.refs);
}

/* A graph released while it runs stops, and lets go of the source. One
 * that plays sound alone has no video renderer, and shows no window. */
static void test_release_running(void)
{
    IGraphBuilder *graph = new_graph();
    IMediaControl *control = NULL;
    Source s;
    HRESULT hr;

    if (!graph) return;
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_WAVE, wav, sizeof wav);
    IGraphBuilder_AddFilter(graph, &s.f, NULL);
    hr = IGraphBuilder_Render(graph, &s.p);
    if (hr == VFW_E_NO_AUDIO_HARDWARE)
    {
        skip("no sound device\n");
        IGraphBuilder_Release(graph);
        return;
    }
    ok(hr == S_OK, "Render failed with %08x\n", hr);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    hr = IMediaControl_Run(control);
    ok(SUCCEEDED(hr), "Run failed with %08x\n", hr);
    ok(!IsWindowVisible(FindWindowA(NULL, "ActiveMovie Window")), "a window shows\n");
    hr = IGraphBuilder_RemoveFilter(graph, &s.f);
    ok(hr == VFW_E_NOT_STOPPED, "RemoveFilter gave %08x\n", hr);
    ok(s.peer != NULL, "the pin isn't connected\n");
    /* Windows leaves the pin free after this. */
    hr = IGraphBuilder_Reconnect(graph, &s.p);
    ok(hr == S_OK, "Reconnect gave %08x\n", hr);
    IMediaControl_Release(control);
    IGraphBuilder_Release(graph);
    ok(s.state == State_Stopped, "the source's state is %d\n", s.state);
    ok(s.peer == NULL, "the pin is still connected\n");
    ok(s.refs == 1, "%d references are left\n", s.refs);
}

/* A pin rendered while the graph runs plays from the next Run on, and one
 * that Reconnect connected anew is silent, its play over. Windows 98 SE was
 * seen to do so with an MP3 (fixtures/probe-dshow-render-pin). */
static void test_late(void)
{
    IGraphBuilder *graph = new_graph();
    IMediaControl *control = NULL;
    IMediaEvent *event = NULL;
    IMediaSeeking *seeking = NULL;
    LONGLONG duration = 0;
    long code = 0;
    Source s;
    HRESULT hr;

    if (!graph) return;
    init_source(&s, &MEDIATYPE_Stream, &MEDIASUBTYPE_WAVE, wav, sizeof wav);
    IGraphBuilder_AddFilter(graph, &s.f, NULL);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaEvent, (void **)&event);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaSeeking, (void **)&seeking);
    IMediaControl_Run(control);
    hr = IGraphBuilder_Render(graph, &s.p);
    if (hr == VFW_E_NO_AUDIO_HARDWARE)
    {
        skip("no sound device\n");
        goto done;
    }
    ok(hr == S_OK, "Render failed with %08x\n", hr);
    hr = IMediaEvent_WaitForCompletion(event, 10000, &code);
    ok(hr == VFW_E_WRONG_STATE, "WaitForCompletion gave %08x\n", hr);
    IMediaControl_Run(control);
    hr = IMediaEvent_WaitForCompletion(event, 10000, &code);
    ok(hr == VFW_E_WRONG_STATE, "after Run, WaitForCompletion gave %08x\n", hr);
    IMediaControl_Stop(control);
    IMediaControl_Run(control);
    hr = IMediaEvent_WaitForCompletion(event, 10000, &code);
    ok(hr == S_OK, "WaitForCompletion failed with %08x\n", hr);
    ok(code == EC_COMPLETE, "the event is %ld\n", code);
    IMediaControl_Stop(control);

    hr = IGraphBuilder_Reconnect(graph, &s.p);
    ok(hr == S_OK, "Reconnect failed with %08x\n", hr);
    hr = IMediaSeeking_GetDuration(seeking, &duration);
    ok(hr == E_NOTIMPL, "GetDuration gave %08x\n", hr);
    IMediaControl_Run(control);
    code = 0;
    hr = IMediaEvent_WaitForCompletion(event, 10000, &code);
    ok(hr == S_OK, "after Reconnect, WaitForCompletion failed with %08x\n", hr);
    ok(code == EC_COMPLETE, "after Reconnect, the event is %ld\n", code);
done:
    IMediaControl_Stop(control);
    IMediaSeeking_Release(seeking);
    IMediaEvent_Release(event);
    IMediaControl_Release(control);
    IGraphBuilder_Release(graph);
    ok(s.refs == 1, "%d references are left\n", s.refs);
}

START_TEST(renderpin)
{
    CoInitialize(NULL);
    make_wav();
    wake = CreateEventA(NULL, FALSE, FALSE, NULL);
    test_pins();
    test_play();
    test_release_running();
    test_late();
    CloseHandle(wake);
    CoUninitialize();
}
