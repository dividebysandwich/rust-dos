/* GPROBE: what a filter graph that rendered a movie holds on Windows 98,
 * and the steps Thief's movie player (issue 2913) takes on it to put its
 * own renderer in place of the graph's: the graph's filters and their
 * pins, FindFilterByName for the video renderer, QueryInterface for the
 * filter mappers, EnumMatchingFilters of IFilterMapper, and Disconnect
 * and RemoveFilter of the renderer, then Connect of the decoder's pin to
 * a renderer that IFilterMapper finds. It also reads the registry's name
 * of CLSID_VideoRenderer. The results go to gprobe.txt in the current
 * folder.
 *
 * The movie is the file named on the command line, or
 * C:\WINDOWS\CLOCK.AVI. The run on Windows 98 SE in 86Box
 * (win98-graph-renderer.txt, gprobe.txt as it wrote it) played
 * PROBE.AVI, which win98-graph-renderer-avi.py writes: ten 64 by 48
 * uncompressed 24-bit pictures at ten a second.
 *
 * The pins' names come out empty on Windows 98 SE and on Windows 11
 * alike, for every filter, so the PIN_INFO of OpenWatcom's header
 * doesn't seem to match Windows': they show nothing.
 *
 * Built with OpenWatcom: wcl386 -bt=nt -l=nt -fe=gprobe.exe gprobe.c
 * ole32.lib advapi32.lib. (Its header's IFilterMapper_EnumMatchingFilters
 * macro has a typo, so that call goes through the vtable.) */
#define COBJMACROS
#include <windows.h>
#include <objbase.h>
#include <stdio.h>
#include <string.h>
#include <strmif.h>

static FILE *out;

static const GUID clsid_graph = {0xe436ebb3, 0x524f, 0x11ce,
    {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID iid_graph_builder = {0x56a868a9, 0x0ad4, 0x11ce,
    {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID iid_mapper = {0x56a868a3, 0x0ad4, 0x11ce,
    {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID iid_mapper2 = {0xb79bb0b0, 0x33c1, 0x11d1,
    {0xab, 0xe1, 0x00, 0xa0, 0xc9, 0x05, 0xf3, 0x75}};
static const GUID iid_base_filter = {0x56a86895, 0x0ad4, 0x11ce,
    {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID clsid_video_renderer = {0x70e102b0, 0x5556, 0x11ce,
    {0x97, 0xc0, 0x00, 0xaa, 0x00, 0x55, 0x59, 0x5a}};
static const GUID iid_unknown = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID null_guid;

static void line(const char *text)
{
    fputs(text, out);
    fputc('\n', out);
    fflush(out);
}

static void guid_text(const GUID *g, char *buf)
{
    sprintf(buf, "{%08lX-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}", g->Data1, g->Data2,
            g->Data3, g->Data4[0], g->Data4[1], g->Data4[2], g->Data4[3], g->Data4[4],
            g->Data4[5], g->Data4[6], g->Data4[7]);
}

static void narrow(const WCHAR *w, char *buf, int len)
{
    WideCharToMultiByte(CP_ACP, 0, w, -1, buf, len, NULL, NULL);
}

/* A pin's name, direction, filter and what it connects to. */
static void show_pin(IPin *pin)
{
    PIN_INFO info;
    IPin *peer = NULL;
    char name[128], filter_name[128] = "";
    HRESULT hr = IPin_QueryPinInfo(pin, &info);
    if (FAILED(hr)) {
        fprintf(out, "    QueryPinInfo %08lX\n", hr);
        return;
    }
    narrow(info.achName, name, sizeof name);
    if (info.pFilter) {
        FILTER_INFO fi;
        if (SUCCEEDED(IBaseFilter_QueryFilterInfo(info.pFilter, &fi))) {
            narrow(fi.achName, filter_name, sizeof filter_name);
            if (fi.pGraph) IFilterGraph_Release(fi.pGraph);
        }
        IBaseFilter_Release(info.pFilter);
    }
    hr = IPin_ConnectedTo(pin, &peer);
    fprintf(out, "    pin \"%s\" %s, of \"%s\", ConnectedTo %08lX", name,
            info.dir == PINDIR_INPUT ? "input" : "output", filter_name, hr);
    if (peer) {
        PIN_INFO pi;
        if (SUCCEEDED(IPin_QueryPinInfo(peer, &pi))) {
            narrow(pi.achName, name, sizeof name);
            fprintf(out, " \"%s\"", name);
            if (pi.pFilter) IBaseFilter_Release(pi.pFilter);
        }
        IPin_Release(peer);
    }
    fputc('\n', out);
    fflush(out);
}

static void show_filters(IGraphBuilder *graph)
{
    IEnumFilters *filters = NULL;
    IBaseFilter *f;
    ULONG got;
    HRESULT hr = IGraphBuilder_EnumFilters(graph, &filters);
    fprintf(out, "EnumFilters %08lX\n", hr);
    if (FAILED(hr)) return;
    while (IEnumFilters_Next(filters, 1, &f, &got) == S_OK) {
        FILTER_INFO fi;
        CLSID clsid;
        char name[128] = "", text[40] = "";
        IEnumPins *pins = NULL;
        IPin *pin;
        ULONG n;
        if (SUCCEEDED(IBaseFilter_QueryFilterInfo(f, &fi))) {
            narrow(fi.achName, name, sizeof name);
            if (fi.pGraph) IFilterGraph_Release(fi.pGraph);
        }
        if (SUCCEEDED(IBaseFilter_GetClassID(f, &clsid))) guid_text(&clsid, text);
        fprintf(out, "  filter \"%s\" %s\n", name, text);
        if (SUCCEEDED(IBaseFilter_EnumPins(f, &pins))) {
            while (IEnumPins_Next(pins, 1, &pin, &n) == S_OK) {
                show_pin(pin);
                IPin_Release(pin);
            }
            IEnumPins_Release(pins);
        }
        IBaseFilter_Release(f);
    }
    IEnumFilters_Release(filters);
}

/* The only pin of `f` (as Thief takes it: EnumPins, Next of 2, which has
 * to give exactly one). */
static IPin *only_pin(IBaseFilter *f)
{
    IEnumPins *pins = NULL;
    IPin *got[2] = {NULL, NULL};
    ULONG n = 0;
    HRESULT hr = IBaseFilter_EnumPins(f, &pins);
    if (FAILED(hr)) return NULL;
    hr = IEnumPins_Next(pins, 2, got, &n);
    fprintf(out, "  EnumPins Next(2) %08lX, %lu pins\n", hr, n);
    IEnumPins_Release(pins);
    if (n == 2) IPin_Release(got[1]);
    return n >= 1 ? got[0] : NULL;
}

int main(int argc, char **argv)
{
    IGraphBuilder *graph = NULL;
    IFilterMapper *mapper = NULL;
    IUnknown *unk = NULL;
    IBaseFilter *renderer = NULL, *found = NULL;
    IEnumRegFilters *regs = NULL;
    REGFILTER *rf;
    IPin *in = NULL, *up = NULL, *new_in = NULL;
    WCHAR movie[MAX_PATH];
    char text[64], name[128];
    ULONG got;
    HKEY key;
    HRESULT hr;
    LONG r;
    DWORD size;
    const char *path = argc > 1 ? argv[1] : "C:\\WINDOWS\\CLOCK.AVI";

    out = fopen("gprobe.txt", "w");
    if (!out) return 1;
    CoInitialize(NULL);
    size = sizeof name;
    r = RegOpenKeyExA(HKEY_CLASSES_ROOT, "CLSID\\{70e102b0-5556-11ce-97c0-00aa0055595a}", 0,
                      KEY_READ, &key);
    if (r == 0) {
        r = RegQueryValueExA(key, NULL, NULL, NULL, (BYTE *)name, &size);
        RegCloseKey(key);
    }
    fprintf(out, "HKCR\\CLSID\\{70e102b0-...}: %ld \"%s\"\n", r, r == 0 ? name : "");
    hr = CoCreateInstance(&clsid_graph, NULL, CLSCTX_INPROC_SERVER, &iid_graph_builder,
                          (void **)&graph);
    fprintf(out, "CoCreateInstance(FilterGraph) %08lX\n", hr);
    if (FAILED(hr)) return 0;
    hr = IGraphBuilder_QueryInterface(graph, &iid_mapper, (void **)&mapper);
    fprintf(out, "QueryInterface(IFilterMapper) %08lX\n", hr);
    hr = IGraphBuilder_QueryInterface(graph, &iid_mapper2, (void **)&unk);
    fprintf(out, "QueryInterface(IFilterMapper2) %08lX\n", hr);
    if (unk) IUnknown_Release(unk);
    if (mapper) {
        IUnknown *a = NULL, *b = NULL;
        IFilterMapper_QueryInterface(mapper, &iid_unknown, (void **)&a);
        IGraphBuilder_QueryInterface(graph, &iid_unknown, (void **)&b);
        fprintf(out, "  the mapper's IUnknown is the graph's: %s\n", a == b ? "yes" : "no");
        if (a) IUnknown_Release(a);
        if (b) IUnknown_Release(b);
    }
    MultiByteToWideChar(CP_ACP, 0, path, -1, movie, MAX_PATH);
    hr = IGraphBuilder_RenderFile(graph, movie, NULL);
    fprintf(out, "RenderFile(%s) %08lX\n", path, hr);
    show_filters(graph);
    hr = IGraphBuilder_FindFilterByName(graph, L"LG Video Renderer", &found);
    fprintf(out, "FindFilterByName(LG Video Renderer) %08lX\n", hr);
    if (found) IBaseFilter_Release(found), found = NULL;
    hr = IGraphBuilder_FindFilterByName(graph, L"Video Renderer", &renderer);
    fprintf(out, "FindFilterByName(Video Renderer) %08lX\n", hr);
    if (mapper) {
        hr = mapper->lpVtbl->EnumMatchingFilters(mapper, &regs, 0x400000, TRUE, null_guid,
                                               null_guid, FALSE, FALSE, null_guid, null_guid);
        fprintf(out, "EnumMatchingFilters(merit 400000, input) %08lX\n", hr);
        if (SUCCEEDED(hr)) {
            int count = 0;
            while (IEnumRegFilters_Next(regs, 1, &rf, &got) == S_OK && got == 1) {
                narrow(rf->Name, name, sizeof name);
                guid_text(&rf->Clsid, text);
                if (count < 40) fprintf(out, "  %s \"%s\"\n", text, name);
                count++;
                CoTaskMemFree(rf);
            }
            fprintf(out, "  %d filters\n", count);
            IEnumRegFilters_Release(regs);
        }
    }
    if (renderer) {
        in = only_pin(renderer);
        if (in) {
            hr = IPin_ConnectedTo(in, &up);
            fprintf(out, "renderer pin ConnectedTo %08lX\n", hr);
        }
        if (up) {
            hr = IGraphBuilder_Disconnect(graph, up);
            fprintf(out, "Disconnect(upstream) %08lX\n", hr);
            hr = IGraphBuilder_Disconnect(graph, in);
            fprintf(out, "Disconnect(renderer pin) %08lX\n", hr);
            hr = IGraphBuilder_RemoveFilter(graph, renderer);
            fprintf(out, "RemoveFilter(renderer) %08lX\n", hr);
            show_filters(graph);
            /* A new video renderer in its place, as Thief puts its own. */
            hr = CoCreateInstance(&clsid_video_renderer, NULL, CLSCTX_INPROC_SERVER,
                                  &iid_base_filter, (void **)&found);
            fprintf(out, "CoCreateInstance(VideoRenderer) %08lX\n", hr);
            if (found) {
                hr = IGraphBuilder_AddFilter(graph, found, L"Second Renderer");
                fprintf(out, "AddFilter %08lX\n", hr);
                new_in = only_pin(found);
                if (new_in) {
                    hr = IGraphBuilder_Connect(graph, up, new_in);
                    fprintf(out, "Connect(upstream, new renderer) %08lX\n", hr);
                }
                show_filters(graph);
            }
        }
    }
    if (new_in) IPin_Release(new_in);
    if (found) IBaseFilter_Release(found);
    if (up) IPin_Release(up);
    if (in) IPin_Release(in);
    if (renderer) IBaseFilter_Release(renderer);
    if (mapper) IFilterMapper_Release(mapper);
    IGraphBuilder_Release(graph);
    CoUninitialize();
    line("done");
    fclose(out);
    return 0;
}
