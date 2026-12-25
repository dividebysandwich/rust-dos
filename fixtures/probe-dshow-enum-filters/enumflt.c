/* ENUMFLT.EXE: how a program finds the video renderer's window through
 * the graph's filters, as the Windows Media Player control does:
 * EnumFilters, the filter with IVideoWindow, EnumPins, the pin with
 * IOverlay, and GetWindowHandle, then SetWindowPos with SWP_SHOWWINDOW on
 * that window. It also logs what IEnumFilters' calls return. Plays
 * C:\PRB\TEST.AVI, which mkavi.py writes. Writes C:\PRB\ENUMFLT.TXT.
 * Built without the C runtime (build.cmd). */
#define COBJMACROS
#include <windows.h>
#include <dshow.h>

static HANDLE log;
static HWND main_window, film, handle;
static IGraphBuilder *graph;
static IMediaControl *control;
static IVideoWindow *video;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void pump(DWORD ms)
{
    DWORD t = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(5);
    } while (GetTickCount() - t < ms);
}

static BOOL CALLBACK find(HWND h, LPARAM lp)
{
    char name[64];
    DWORD pid = 0;
    (void)lp;
    GetWindowThreadProcessId(h, &pid);
    GetClassNameA(h, name, sizeof name);
    if (pid == GetCurrentProcessId() && lstrcmpiA(name, "VideoRenderer") == 0)
        film = h;
    return TRUE;
}

static ULONG count(IUnknown *u)
{
    IUnknown_AddRef(u);
    return IUnknown_Release(u);
}

/* Whether the object has the interface. */
static HRESULT has(IUnknown *u, const IID *iid)
{
    IUnknown *p = 0;
    HRESULT hr = IUnknown_QueryInterface(u, iid, (void **)&p);
    if (p)
        IUnknown_Release(p);
    return hr;
}

static void overlay(IOverlay *o)
{
    HWND h = (HWND)0x5555;
    COLORKEY key;
    PALETTEENTRY *entries = (PALETTEENTRY *)0x5555;
    DWORD colors = 0x5555;
    HRESULT hr;
    hr = IOverlay_GetWindowHandle(o, &h);
    film = 0;
    EnumWindows(find, 0);
    EnumChildWindows(main_window, find, 0);
    put("      GetWindowHandle = %X, %s\r\n", hr,
        !h ? "0" : h == film ? "the film's window" : h == (HWND)0x5555 ? "untouched" : "another");
    if (hr == S_OK)
        handle = h;
    put("      GetWindowHandle(0) = %X\r\n", IOverlay_GetWindowHandle(o, 0));
    hr = IOverlay_GetDefaultColorKey(o, &key);
    put("      GetDefaultColorKey = %X\r\n", hr);
    hr = IOverlay_GetColorKey(o, &key);
    put("      GetColorKey = %X, GetColorKey(0) = %X\r\n", hr, IOverlay_GetColorKey(o, 0));
    hr = IOverlay_GetPalette(o, &colors, &entries);
    put("      GetPalette = %X\r\n", hr);
}

static void filters(const char *when)
{
    IEnumFilters *e = 0;
    IBaseFilter *f;
    ULONG got = 9;
    HRESULT hr = IGraphBuilder_EnumFilters(graph, &e);
    put("%s: EnumFilters = %X\r\n", when, hr);
    if (hr != S_OK)
        return;
    while ((hr = IEnumFilters_Next(e, 1, &f, &got)) == S_OK) {
        FILTER_INFO info;
        IEnumPins *pins = 0;
        IPin *pin;
        info.achName[0] = 0;
        info.pGraph = 0;
        IBaseFilter_QueryFilterInfo(f, &info);
        if (info.pGraph)
            IFilterGraph_Release(info.pGraph);
        put("  filter \"%S\", got %d: IVideoWindow %X, IBasicVideo %X, IOverlay %X\r\n", info.achName,
            got, has((IUnknown *)f, &IID_IVideoWindow), has((IUnknown *)f, &IID_IBasicVideo),
            has((IUnknown *)f, &IID_IOverlay));
        if (has((IUnknown *)f, &IID_IVideoWindow) == S_OK) {
            IVideoWindow *own = 0;
            long visible = 9, show = 9;
            IBaseFilter_QueryInterface(f, &IID_IVideoWindow, (void **)&own);
            hr = IVideoWindow_get_Visible(own, &visible);
            put("    its IVideoWindow is the graph's: %d; get_Visible = %X, %d", own == video, hr, visible);
            hr = IVideoWindow_get_AutoShow(own, &show);
            put("; get_AutoShow = %X, %d\r\n", hr, show);
            IVideoWindow_Release(own);
        }
        hr = IBaseFilter_EnumPins(f, &pins);
        while (hr == S_OK && IEnumPins_Next(pins, 1, &pin, 0) == S_OK) {
            PIN_DIRECTION d = 9;
            IOverlay *o = 0;
            IPin_QueryDirection(pin, &d);
            put("    pin, direction %d: IOverlay %X, IMemInputPin %X, IVideoWindow %X\r\n", d,
                has((IUnknown *)pin, &IID_IOverlay), has((IUnknown *)pin, &IID_IMemInputPin),
                has((IUnknown *)pin, &IID_IVideoWindow));
            if (IPin_QueryInterface(pin, &IID_IOverlay, (void **)&o) == S_OK) {
                overlay(o);
                IOverlay_Release(o);
            }
            IPin_Release(pin);
        }
        if (pins)
            IEnumPins_Release(pins);
        IBaseFilter_Release(f);
    }
    put("  at the end = %X, got %d\r\n", hr, got);
    IEnumFilters_Release(e);
}

/* Take the renderer out of the graph, and what its interfaces say then. */
static void removed(IBaseFilter *f)
{
    IVideoWindow *own = 0;
    IBasicVideo *basic = 0;
    IEnumPins *pins = 0;
    IPin *pin = 0;
    IOverlay *o = 0;
    long v = 9;
    IBaseFilter_QueryInterface(f, &IID_IVideoWindow, (void **)&own);
    IBaseFilter_QueryInterface(f, &IID_IBasicVideo, (void **)&basic);
    IBaseFilter_EnumPins(f, &pins);
    if (pins && IEnumPins_Next(pins, 1, &pin, 0) == S_OK)
        IPin_QueryInterface(pin, &IID_IOverlay, (void **)&o);
    if (basic)
        put("  its IBasicVideo's get_VideoWidth = %X, %d\r\n", IBasicVideo_get_VideoWidth(basic, &v), v);
    put("  RemoveFilter(the first) = %X\r\n", IGraphBuilder_RemoveFilter(graph, f));
    if (own) {
        put("  its get_Visible then = %X\r\n", IVideoWindow_get_Visible(own, &v));
        IVideoWindow_Release(own);
    }
    put("  the graph's get_Visible then = %X\r\n", IVideoWindow_get_Visible(video, &v));
    if (basic) {
        put("  its get_VideoWidth then = %X\r\n", IBasicVideo_get_VideoWidth(basic, &v));
        IBasicVideo_Release(basic);
    }
    if (o) {
        HWND h = (HWND)0x5555;
        HRESULT hr = IOverlay_GetWindowHandle(o, &h);
        put("  GetWindowHandle then = %X, %s\r\n", hr,
            h == handle ? "the film's window" : h == (HWND)0x5555 ? "untouched" : h ? "another" : "0");
        IOverlay_Release(o);
    }
    if (pin)
        IPin_Release(pin);
    if (pins)
        IEnumPins_Release(pins);
}

static void rules(void)
{
    IEnumFilters *e = 0, *c = 0;
    IBaseFilter *f[12], *g = 0, *first = 0;
    ULONG got, n, i, all;
    HRESULT hr;
    put("the enumerator\r\n");
    put("  EnumFilters(0) = %X\r\n", IGraphBuilder_EnumFilters(graph, 0));
    if (IGraphBuilder_EnumFilters(graph, &e) != S_OK)
        return;
    put("  IUnknown %X, IEnumFilters %X, IEnumPins %X, count %d\r\n", has((IUnknown *)e, &IID_IUnknown),
        has((IUnknown *)e, &IID_IEnumFilters), has((IUnknown *)e, &IID_IEnumPins),
        count((IUnknown *)e));
    got = 9;
    hr = IEnumFilters_Next(e, 12, f, &got);
    all = got;
    put("  Next(12) = %X, all: %d\r\n", hr, got == 12 ? 12 : got > 0);
    for (i = 0; i < all; i++) {
        if (i == 0)
            first = f[0];
        IBaseFilter_Release(f[i]);
    }
    got = 9;
    f[0] = (IBaseFilter *)0x5555;
    hr = IEnumFilters_Next(e, 1, f, &got);
    put("  Next(1) after the last = %X, got %d, %s\r\n", hr, got,
        f[0] == (IBaseFilter *)0x5555 ? "untouched" : f[0] ? "other" : "0");
    put("  Skip(0) at the end = %X\r\n", IEnumFilters_Skip(e, 0));
    put("  Skip(1) at the end = %X\r\n", IEnumFilters_Skip(e, 1));
    put("  Reset = %X\r\n", IEnumFilters_Reset(e));
    got = 9;
    hr = IEnumFilters_Next(e, 0, f, &got);
    put("  Next(0) = %X, got %d\r\n", hr, got);
    hr = IEnumFilters_Next(e, 1, 0, &got);
    put("  Next into 0 = %X\r\n", hr);
    hr = IEnumFilters_Next(e, 1, &g, 0);
    put("  Next(1) without a count = %X, the first: %d\r\n", hr, hr == S_OK && g == first);
    if (hr == S_OK)
        IBaseFilter_Release(g);
    IEnumFilters_Reset(e);
    f[0] = 0;
    hr = IEnumFilters_Next(e, 2, f, 0);
    put("  Next(2) without a count = %X\r\n", hr);
    if (hr == S_OK)
        for (i = 0; i < 2; i++)
            IBaseFilter_Release(f[i]);
    IEnumFilters_Reset(e);
    put("  Skip(1) = %X\r\n", IEnumFilters_Skip(e, 1));
    hr = IEnumFilters_Clone(e, &c);
    put("  Clone = %X\r\n", hr);
    if (hr == S_OK) {
        for (n = 0; IEnumFilters_Next(c, 1, &g, 0) == S_OK; n++)
            IBaseFilter_Release(g);
        put("  the copy gives all but the one skipped: %d\r\n", n == all - 1);
        IEnumFilters_Release(c);
    }
    put("  Clone(0) = %X\r\n", IEnumFilters_Clone(e, 0));
    IEnumFilters_Reset(e);
    put("  Skip(all) = %X\r\n", IEnumFilters_Skip(e, all));
    IEnumFilters_Reset(e);
    put("  Skip(all + 1) = %X\r\n", IEnumFilters_Skip(e, all + 1));
    got = 9;
    hr = IEnumFilters_Next(e, 1, &g, &got);
    put("  Next after it = %X, got %d, the first: %d\r\n", hr, got, hr == S_OK && g == first);
    if (hr == S_OK)
        IBaseFilter_Release(g);
    IEnumFilters_Reset(e);
    /* A filter leaves the graph under the enumerator. */
    if (IEnumFilters_Next(e, 1, &g, 0) == S_OK) {
        removed(g);
        IBaseFilter_Release(g);
        g = 0;
        got = 9;
        hr = IEnumFilters_Next(e, 1, &g, &got);
        put("  Next = %X, got %d\r\n", hr, got);
        if (hr == S_OK)
            IBaseFilter_Release(g);
        put("  Skip(1) = %X\r\n", IEnumFilters_Skip(e, 1));
        c = 0;
        hr = IEnumFilters_Clone(e, &c);
        put("  Clone = %X\r\n", hr);
        if (hr == S_OK && c) {
            got = 9;
            hr = IEnumFilters_Next(c, 1, &g, &got);
            put("  the copy's Next = %X, got %d\r\n", hr, got);
            if (hr == S_OK)
                IBaseFilter_Release(g);
            IEnumFilters_Release(c);
        }
        put("  Reset = %X\r\n", IEnumFilters_Reset(e));
        got = 9;
        hr = IEnumFilters_Next(e, 1, &g, &got);
        put("  Next = %X, got %d\r\n", hr, got);
        if (hr == S_OK)
            IBaseFilter_Release(g);
    }
    IEnumFilters_Release(e);
}

static void shown(const char *what)
{
    long visible = 9, style = 0;
    RECT r;
    IVideoWindow_get_Visible(video, &visible);
    IVideoWindow_get_WindowStyle(video, &style);
    GetClientRect(handle, &r);
    put("  %s: Visible %d, style %08X; the window's style %08X, visible %d, %d by %d\r\n", what,
        visible, style, GetWindowLongA(handle, GWL_STYLE), IsWindowVisible(handle), r.right,
        r.bottom);
}

/* What the video renderer tells of its overlay (IOverlayNotify). */
static HRESULT WINAPI note_qi(void *me, const IID *iid, void **out)
{
    (void)iid;
    *out = me;
    return S_OK;
}
static ULONG WINAPI note_ref(void *me)
{
    (void)me;
    return 2;
}
static HRESULT WINAPI note_palette(void *me, DWORD n, const PALETTEENTRY *e)
{
    (void)me;
    put("    told: a palette of %d, %s\r\n", n, e ? "given" : "0");
    return S_OK;
}
static HRESULT WINAPI note_clip(void *me, const RECT *s, const RECT *d, const RGNDATA *r)
{
    (void)me;
    put("    told: a clip of %d, from %d by %d to %d by %d\r\n", r ? r->rdh.nCount : -1,
        s->right - s->left, s->bottom - s->top, d->right - d->left, d->bottom - d->top);
    return S_OK;
}
static HRESULT WINAPI note_key(void *me, const COLORKEY *k)
{
    (void)me;
    put("    told: a colour key of type %X\r\n", k ? k->KeyType : -1);
    return S_OK;
}
static HRESULT WINAPI note_position(void *me, const RECT *s, const RECT *d)
{
    (void)me;
    put("    told: a position from %d by %d to %d by %d\r\n", s->right - s->left,
        s->bottom - s->top, d->right - d->left, d->bottom - d->top);
    return S_OK;
}
static const void *const note_vtbl[] = {note_qi, note_ref, note_ref, note_palette, note_clip,
    note_key, note_position};
static const void *const *note = note_vtbl;

/* The rest of IOverlay's methods. */
static void overlay_calls(const char *when, IOverlay *o)
{
    RECT from = {9, 9, 9, 9}, to = {9, 9, 9, 9};
    RGNDATA *region = (RGNDATA *)0x5555;
    PALETTEENTRY *entries = (PALETTEENTRY *)0x5555, own[2] = {{1, 2, 3, 0}, {4, 5, 6, 0}};
    DWORD colors = 0x5555;
    COLORKEY key;
    HRESULT hr;
    key.KeyType = key.PaletteIndex = key.LowColorValue = key.HighColorValue = 0x5555;
    put("  IOverlay, %s\r\n", when);
    hr = IOverlay_GetDefaultColorKey(o, &key);
    put("  GetDefaultColorKey = %X: type %X, index %X, %X to %X; into 0 = %X\r\n", hr, key.KeyType,
        key.PaletteIndex, key.LowColorValue, key.HighColorValue, IOverlay_GetDefaultColorKey(o, 0));
    hr = IOverlay_GetPalette(o, &colors, &entries);
    put("  GetPalette = %X: %d, %s; into 0 = %X\r\n", hr, colors,
        !entries ? "0" : entries == (PALETTEENTRY *)0x5555 ? "untouched" : "entries",
        IOverlay_GetPalette(o, 0, 0));
    put("  SetPalette(2) = %X\r\n", IOverlay_SetPalette(o, 2, own));
    put("  SetPalette(0) = %X\r\n", IOverlay_SetPalette(o, 0, 0));
    hr = IOverlay_GetVideoPosition(o, &from, &to);
    put("  GetVideoPosition = %X: %d,%d %d,%d to %d,%d %d,%d; into 0 = %X\r\n", hr, from.left,
        from.top, from.right, from.bottom, to.left, to.top, to.right, to.bottom,
        IOverlay_GetVideoPosition(o, 0, 0));
    hr = IOverlay_GetClipList(o, &from, &to, &region);
    put("  GetClipList = %X: %s", hr, region == (RGNDATA *)0x5555 ? "untouched" : region ? "" : "0");
    if (hr == S_OK && region && region != (RGNDATA *)0x5555)
        put("%d rectangles of type %d, header %d, bound %d,%d %d,%d; %d,%d %d,%d to %d,%d %d,%d",
            region->rdh.nCount, region->rdh.iType, region->rdh.dwSize, region->rdh.rcBound.left,
            region->rdh.rcBound.top, region->rdh.rcBound.right, region->rdh.rcBound.bottom,
            from.left, from.top, from.right, from.bottom, to.left, to.top, to.right, to.bottom);
    put("; into 0 = %X\r\n", IOverlay_GetClipList(o, 0, 0, 0));
    key.KeyType = CK_RGB;
    key.PaletteIndex = 0;
    key.LowColorValue = key.HighColorValue = 0xFF00FF;
    put("  SetColorKey(CK_RGB) = %X", IOverlay_SetColorKey(o, &key));
    key.KeyType = 0x5555;
    hr = IOverlay_GetColorKey(o, &key);
    put(", GetColorKey = %X, type %X, %X\r\n", hr, key.KeyType, key.LowColorValue);
    key.KeyType = CK_NOCOLORKEY;
    put("  SetColorKey(CK_NOCOLORKEY) = %X", IOverlay_SetColorKey(o, &key));
    put(", SetColorKey(0) = %X\r\n", IOverlay_SetColorKey(o, 0));
    put("  Unadvise = %X\r\n", IOverlay_Unadvise(o));
    put("  Advise(0) = %X\r\n", IOverlay_Advise(o, 0, ADVISE_ALL));
    put("  Advise = %X\r\n", IOverlay_Advise(o, (IOverlayNotify *)&note, ADVISE_ALL));
    put("  Advise again = %X\r\n", IOverlay_Advise(o, (IOverlayNotify *)&note, ADVISE_ALL));
    pump(200);
    hr = IOverlay_SetColorKey(o, &key);
    put("  SetColorKey while it is told = %X\r\n", hr);
    pump(100);
    put("  Unadvise = %X\r\n", IOverlay_Unadvise(o));
}

/* A graph that has rendered the film, and its renderer. */
static IBaseFilter *renderer;
static IPin *renderer_pin;
static void open(const char *what)
{
    BSTR file = SysAllocString(L"C:\\PRB\\TEST.AVI");
    IEnumPins *pins = 0;
    put("%s\r\n", what);
    CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder,
                     (void **)&graph);
    IGraphBuilder_RenderFile(graph, file, 0);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    IGraphBuilder_QueryInterface(graph, &IID_IVideoWindow, (void **)&video);
    renderer = 0;
    renderer_pin = 0;
    IGraphBuilder_FindFilterByName(graph, L"Video Renderer", &renderer);
    if (renderer && IBaseFilter_EnumPins(renderer, &pins) == S_OK) {
        IEnumPins_Next(pins, 1, &renderer_pin, 0);
        IEnumPins_Release(pins);
    }
    SysFreeString(file);
}

static void close(void)
{
    IMediaControl_Stop(control);
    if (renderer_pin)
        IPin_Release(renderer_pin);
    if (renderer)
        IBaseFilter_Release(renderer);
    IVideoWindow_Release(video);
    IMediaControl_Release(control);
    IGraphBuilder_Release(graph);
}

static void names(const char *when)
{
    IEnumFilters *e = 0;
    IBaseFilter *f;
    put("  %s:", when);
    if (IGraphBuilder_EnumFilters(graph, &e) == S_OK) {
        while (IEnumFilters_Next(e, 1, &f, 0) == S_OK) {
            FILTER_INFO info;
            info.achName[0] = 0;
            info.pGraph = 0;
            IBaseFilter_QueryFilterInfo(f, &info);
            if (info.pGraph)
                IFilterGraph_Release(info.pGraph);
            put(" \"%S\"", info.achName);
            IBaseFilter_Release(f);
        }
        IEnumFilters_Release(e);
    }
    put("\r\n");
}

/* What the renderer says of its film and of its window. */
static void renderer_says(const char *when)
{
    IVideoWindow *own = 0;
    IBasicVideo *basic = 0;
    IOverlay *o = 0;
    IPin *peer = 0;
    long v = 9;
    HRESULT hr;
    IBaseFilter_QueryInterface(renderer, &IID_IVideoWindow, (void **)&own);
    IBaseFilter_QueryInterface(renderer, &IID_IBasicVideo, (void **)&basic);
    IPin_QueryInterface(renderer_pin, &IID_IOverlay, (void **)&o);
    hr = IPin_ConnectedTo(renderer_pin, &peer);
    put("  %s: ConnectedTo %X", when, hr);
    if (peer)
        IPin_Release(peer);
    if (own) {
        put(", its get_Visible %X", IVideoWindow_get_Visible(own, &v));
        IVideoWindow_Release(own);
    }
    if (basic) {
        put(", its get_VideoWidth %X", IBasicVideo_get_VideoWidth(basic, &v));
        IBasicVideo_Release(basic);
    }
    put(", the graph's get_Visible %X", IVideoWindow_get_Visible(video, &v));
    if (o) {
        HWND h = 0;
        put(", GetWindowHandle %X\r\n", IOverlay_GetWindowHandle(o, &h));
        IOverlay_Release(o);
    } else {
        put("\r\n");
    }
}

/* Take the filter before the renderer out of the graph. */
static void take_converter(int run)
{
    IEnumFilters *e = 0;
    IBaseFilter *f = 0;
    FILTER_INFO info;
    int i;
    open(run ? "the filter before the renderer removed while the film plays"
             : "the filter before the renderer removed");
    if (run) {
        IMediaControl_Run(control);
        pump(300);
    }
    if (IGraphBuilder_EnumFilters(graph, &e) == S_OK) {
        for (i = 0; i < 2 && !f; i++) {
            if (IEnumFilters_Next(e, 1, &f, 0) == S_OK && f == renderer) {
                IBaseFilter_Release(f);
                f = 0;
            }
        }
        IEnumFilters_Release(e);
    }
    if (f) {
        put("  RemoveFilter = %X\r\n", IGraphBuilder_RemoveFilter(graph, f));
        info.pGraph = (IFilterGraph *)0x5555;
        IBaseFilter_QueryFilterInfo(f, &info);
        put("  its graph: %s\r\n", info.pGraph ? "one" : "0");
        IBaseFilter_Release(f);
    }
    names("the graph has");
    renderer_says("the renderer");
    close();
}

/* The renderer removed while the film plays. */
static void take_renderer(void)
{
    open("the renderer removed while the film plays");
    IMediaControl_Run(control);
    pump(300);
    put("  RemoveFilter = %X\r\n", IGraphBuilder_RemoveFilter(graph, renderer));
    names("the graph has");
    close();
}

static void emptied(void)
{
    int n;
    open("a graph emptied from the first filter on");
    for (n = 0; n < 12; n++) {
        IEnumFilters *e = 0;
        IBaseFilter *f = 0;
        HRESULT hr;
        if (IGraphBuilder_EnumFilters(graph, &e) != S_OK)
            break;
        hr = IEnumFilters_Next(e, 1, &f, 0);
        IEnumFilters_Release(e);
        if (hr != S_OK)
            break;
        put("  RemoveFilter = %X\r\n", IGraphBuilder_RemoveFilter(graph, f));
        IBaseFilter_Release(f);
    }
    names("the graph has");
    close();
}

static void full_screen(void)
{
    IVideoWindow *own = 0;
    long v = 9;
    HRESULT hr;
    open("full-screen mode");
    IBaseFilter_QueryInterface(renderer, &IID_IVideoWindow, (void **)&own);
    if (!own) {
        put("  the filter has no IVideoWindow\r\n");
        close();
        return;
    }
    hr = IVideoWindow_get_FullScreenMode(own, &v);
    put("  the filter's get_FullScreenMode = %X, %d\r\n", hr, v);
    v = 9;
    hr = IVideoWindow_get_FullScreenMode(video, &v);
    put("  the graph's = %X, %d\r\n", hr, v);
    put("  the filter's put_FullScreenMode(OATRUE) = %X\r\n",
        IVideoWindow_put_FullScreenMode(own, OATRUE));
    v = 9;
    hr = IVideoWindow_get_FullScreenMode(video, &v);
    put("  the graph's get_FullScreenMode then = %X, %d\r\n", hr, v);
    put("  the filter's put_FullScreenMode(OAFALSE) = %X\r\n",
        IVideoWindow_put_FullScreenMode(own, OAFALSE));
    put("  the graph's put_FullScreenMode(OATRUE) = %X\r\n",
        IVideoWindow_put_FullScreenMode(video, OATRUE));
    pump(500);
    put("  the graph's get_Visible = %X\r\n", IVideoWindow_get_Visible(video, &v));
    put("  the filter's get_Visible = %X\r\n", IVideoWindow_get_Visible(own, &v));
    put("  the filter's get_WindowStyle = %X\r\n", IVideoWindow_get_WindowStyle(own, &v));
    v = 9;
    hr = IVideoWindow_get_FullScreenMode(own, &v);
    put("  the filter's get_FullScreenMode = %X, %d\r\n", hr, v);
    put("  the graph's put_FullScreenMode(OAFALSE) = %X\r\n",
        IVideoWindow_put_FullScreenMode(video, OAFALSE));
    pump(500);
    IVideoWindow_Release(own);
    close();
}

static void all_overlay_calls(const char *what)
{
    IOverlay *o = 0;
    open(what);
    if (renderer_pin
        && IPin_QueryInterface(renderer_pin, &IID_IOverlay, (void **)&o) == S_OK) {
        overlay_calls("stopped", o);
        IMediaControl_Run(control);
        pump(300);
        overlay_calls("running", o);
        IOverlay_Release(o);
    }
    close();
}

static void more(void)
{
    DEVMODEA mode;
    HDC dc = GetDC(0);
    put("the display has %d bits per pixel\r\n", GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(0, dc);
    all_overlay_calls("the renderer's IOverlay");
    mode.dmSize = sizeof mode;
    mode.dmDriverExtra = 0;
    mode.dmBitsPerPel = 16;
    mode.dmPelsWidth = 640;
    mode.dmPelsHeight = 480;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    put("ChangeDisplaySettings to 16 bits = %d\r\n", ChangeDisplaySettingsA(&mode, CDS_FULLSCREEN));
    pump(1000);
    all_overlay_calls("the renderer's IOverlay with 16 bits per pixel");
    ChangeDisplaySettingsA(0, 0);
    pump(1000);
    open("the renderer's pin disconnected");
    renderer_says("before");
    put("  Disconnect = %X\r\n", IGraphBuilder_Disconnect(graph, renderer_pin));
    names("the graph has");
    renderer_says("then");
    close();
    take_converter(0);
    take_converter(1);
    take_renderer();
    emptied();
    full_screen();
}

void start(void)
{
    static WNDCLASSA c;
    BSTR file = SysAllocString(L"C:\\PRB\\TEST.AVI");
    HRESULT hr;
    log = CreateFileA("C:\\PRB\\ENUMFLT.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    c.lpfnWndProc = DefWindowProcA;
    c.lpszClassName = "ENUMFLT";
    c.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    RegisterClassA(&c);
    main_window = CreateWindowExA(0, "ENUMFLT", "ENUMFLT", WS_POPUP | WS_VISIBLE, 40, 40, 400, 300, 0, 0, 0, 0);
    pump(100);
    CoInitialize(0);
    CoCreateInstance(&CLSID_FilterGraph, 0, CLSCTX_INPROC_SERVER, &IID_IGraphBuilder,
                     (void **)&graph);
    filters("an empty graph");
    hr = IGraphBuilder_RenderFile(graph, file, 0);
    IGraphBuilder_QueryInterface(graph, &IID_IMediaControl, (void **)&control);
    IGraphBuilder_QueryInterface(graph, &IID_IVideoWindow, (void **)&video);
    put("RenderFile = %X\r\n", hr);
    IVideoWindow_put_AutoShow(video, 0);
    IVideoWindow_put_Owner(video, (OAHWND)main_window);
    IVideoWindow_put_WindowStyle(video, WS_CHILD);
    IVideoWindow_SetWindowPosition(video, 0, 0, 200, 150);
    filters("stopped");
    if (handle) {
        put("the window that GetWindowHandle gives\r\n");
        IMediaControl_Run(control);
        pump(300);
        shown("running");
        put("  SetWindowPos(SWP_SHOWWINDOW) = %d\r\n",
            SetWindowPos(handle, 0, 0, 0, 0, 0, 0x21F | SWP_SHOWWINDOW) != 0);
        shown("shown by it");
        pump(300);
        shown("300 ms later");
        filters("running");
        IMediaControl_Stop(control);
        shown("stopped");
        SetWindowPos(handle, 0, 0, 0, 0, 0, 0x21F | SWP_HIDEWINDOW);
        shown("hidden by SetWindowPos");
    }
    IMediaControl_Stop(control);
    rules();
    filters("without the first filter");
    IVideoWindow_put_Owner(video, 0);
    IVideoWindow_Release(video);
    IMediaControl_Release(control);
    put("the graph's last count %d\r\n", IGraphBuilder_Release(graph));
    more();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
