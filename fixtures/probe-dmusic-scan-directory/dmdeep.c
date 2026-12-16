/* Descriptor metadata, format and source selection behavior. */
#include "probe.h"

static const GUID cls_chord = DM_GUID(0xd2ac288f);
static const GUID cls_band = {
    0x79ba9e00, 0xb6ee, 0x11d1, {0x86,0xbe,0,0xc0,0x4f,0xbf,0x8f,0xef}};
static const GUID cls_dls = {
    0x480ff4b0, 0x28b2, 0x11d1, {0xbe,0xf7,0,0xc0,0x4f,0xbf,0x8f,0xef}};
static const GUID iid_segment = {
    0xf96029a2,0x4282,0x11d2,{0x87,0x17,0,0x60,8,0x93,0xb1,0xbd}};
static const GUID instance = DM_GUID(0x01000001);
typedef HRESULT (WINAPI *set_fn)(void *, Desc *);
typedef HRESULT (WINAPI *length_fn)(void *, LONG *);

static void save(const char *file, const void *data, size_t size)
{
    FILE *f = fopen(file, "wb");
    if (f) {
        fwrite(data, 1, size, f);
        fclose(f);
    }
}

static size_t segment(BYTE *buffer, DWORD length)
{
    const DWORD riff_size = 106;
    DWORD head[] = {0, 768, 0, 0, 0, 768};
    static const WCHAR name[] = L"Shared";
    head[1] = length;
    memcpy(buffer, "RIFF", 4);
    memcpy(buffer + 4, &riff_size, 4);
    memcpy(buffer + 8, "DMSGguid\x10\0\0\0", 12);
    memcpy(buffer + 20, &instance, 16);
    memcpy(buffer + 36, "segh\x18\0\0\0", 8);
    memcpy(buffer + 44, head, sizeof(head));
    memcpy(buffer + 68, "LIST\x04\0\0\0trkl", 12);
    memcpy(buffer + 80, "LIST\x1A\0\0\0UNFOUNAM\x0E\0\0\0", 20);
    memcpy(buffer + 100, name, 14);
    return 114;
}

static void riff(const char *file, const char *type, const char *id)
{
    BYTE data[36];
    memcpy(data, "RIFF\x1C\0\0\0", 8);
    memcpy(data + 8, type, 4);
    memcpy(data + 12, id, 4);
    memcpy(data + 16, "\x10\0\0\0", 4);
    memcpy(data + 20, &instance, 16);
    save(file, data, sizeof(data));
}

static int filetime_eq(const DWORD *date, const FILETIME *ft)
{
    return date[0] == ft->dwLowDateTime && date[1] == ft->dwHighDateTime;
}

static void *new_loader(void)
{
    void *loader = NULL;
    CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                     &iid_loader, &loader);
    if (loader)
        ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
    return loader;
}

static void scan(void *loader, const char *label, const GUID *class_id,
                 const WCHAR *ext)
{
    HRESULT hr = ((scan_fn)VT(loader, 6))(loader, class_id, ext, NULL);
    fprintf(log_file, "%s scan: %08lX\n", label, (unsigned long)hr);
}

static void inspect(void *loader, const GUID *class_id)
{
    Desc desc;
    HRESULT hr;
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    hr = ((enum_fn)VT(loader, 11))(loader, class_id, 0, &desc);
    fprintf(log_file, "Enum: %08lX", (unsigned long)hr);
    if (hr == S_OK)
        fprintf(log_file, " flags=%lX object=%08lX file=%ls",
                desc.flags, desc.object.Data1, desc.file);
    fputc('\n', log_file);
}

static void timestamp(void *loader)
{
    SYSTEMTIME when;
    FILETIME made, accessed, written;
    HANDLE file;
    Desc desc;
    HRESULT hr;
    memset(&when, 0, sizeof(when));
    when.wYear = 2000;
    when.wMonth = 2;
    when.wDay = 3;
    SystemTimeToFileTime(&when, &made);
    when.wDay = 4;
    SystemTimeToFileTime(&when, &accessed);
    when.wDay = 5;
    SystemTimeToFileTime(&when, &written);
    file = CreateFileA("C:\\DMSCAN\\MUSIC\\ALPHA.SGT", GENERIC_WRITE, 0,
                       NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    fprintf(log_file, "SetFileTime: %d\n",
            SetFileTime(file, &made, &accessed, &written));
    CloseHandle(file);
    scan(loader, "Segment", &cls_segment, L"sgt");
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    hr = ((enum_fn)VT(loader, 11))(loader, &cls_segment, 0, &desc);
    fprintf(log_file, "Date: hr=%08lX flags=%lX value=%08lX%08lX\n",
            (unsigned long)hr, desc.flags, desc.date[1], desc.date[0]);
    fprintf(log_file, "Date matches creation=%d access=%d write=%d\n",
            filetime_eq(desc.date, &made), filetime_eq(desc.date, &accessed),
            filetime_eq(desc.date, &written));
}

static void get(void *loader, const char *label, DWORD flags, BYTE *bytes,
                size_t size, IStream *stream)
{
    Desc d;
    HRESULT hr;
    void *object = NULL;
    LONG length = -1;
    memset(&d, 0, sizeof(d));
    d.size = sizeof(d);
    d.flags = flags | 2;
    d.class_id = cls_segment;
    d.object = instance;
    memcpy(d.name, L"Shared", 14);
    d.trailing[0] = size;
    d.trailing[2] = (DWORD)bytes;
    d.trailing[3] = (DWORD)stream;
    hr = ((get_fn)VT(loader, 3))(loader, &d, &iid_segment, &object);
    if (object) {
        ((length_fn)VT(object, 3))(object, &length);
        ((release_fn)VT(object, 2))(object);
    }
    fprintf(log_file, "%s: %08lX, length=%ld\n",
            label, (unsigned long)hr, length);
}

static void sources(BYTE *bytes, size_t size, BOOL preload)
{
    void *loader = new_loader();
    HGLOBAL h;
    void *mem;
    IStream *stream = NULL;
    fprintf(log_file, "Preload: %d\n", preload);
    if (!loader)
        return;
    scan(loader, "Segment", &cls_segment, L"sgt");
    if (preload)
        get(loader, "GUID preload", 1, NULL, 0, NULL);
    h = GlobalAlloc(GMEM_MOVEABLE, size);
    mem = GlobalLock(h);
    if (mem) {
        memcpy(mem, bytes, size);
        GlobalUnlock(h);
        CreateStreamOnHGlobal(h, TRUE, &stream);
    }
    if (stream) {
        get(loader, "GUID and stream", 0x801, NULL, 0, stream);
        ((release_fn)VT(stream, 2))(stream);
    }
    get(loader, "GUID and memory", 0x401, bytes, size, NULL);
    get(loader, "Name and memory", 0x404, bytes, size, NULL);
    get(loader, "GUID after", 1, NULL, 0, NULL);
    ((release_fn)VT(loader, 2))(loader);
}

static void registration(BOOL scan_first)
{
    void *loader = new_loader();
    Desc desc;
    if (!loader)
        return;
    if (scan_first)
        scan(loader, "Segment", &cls_segment, L"sgt");
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    desc.class_id = cls_segment;
    desc.flags = 0x32;
    memcpy(desc.file, L"C:\\DMSCAN\\SECOND.SGT",
           sizeof(L"C:\\DMSCAN\\SECOND.SGT"));
    ((set_fn)VT(loader, 4))(loader, &desc);
    if (!scan_first)
        scan(loader, "Segment", &cls_segment, L"sgt");
    get(loader, scan_first ? "GUID SetObject later" : "GUID scan later",
        1, NULL, 0, NULL);
    ((release_fn)VT(loader, 2))(loader);
}

static void describe_cache(void)
{
    FILE *f = fopen("C:\\DMSCAN\\HISTORY.DAT", "rb");
    DWORD hash = 2166136261UL;
    long size = 0;
    int ch;
    if (!f) {
        fputs("Cache absent\n", log_file);
        return;
    }
    while ((ch = fgetc(f)) != EOF) {
        hash = (hash ^ (BYTE)ch) * 16777619UL;
        ++size;
    }
    fprintf(log_file, "Cache bytes=%ld fnv1a=%08lX\n", size, hash);
    fclose(f);
}

static void cache_history(const GUID *class_id, const WCHAR *ext)
{
    void *loader = new_loader();
    HRESULT hr;
    if (!loader)
        return;
    hr = ((scan_fn)VT(loader, 6))(loader, class_id, ext,
                                 L"C:\\DMSCAN\\HISTORY.DAT");
    fprintf(log_file, "New loader class %08lX: scan=%08lX\n",
            class_id->Data1, (unsigned long)hr);
    describe_cache();
    ((release_fn)VT(loader, 2))(loader);
}

static void cold_memory(BYTE *bytes, size_t size, DWORD flags)
{
    void *loader = new_loader();
    if (!loader)
        return;
    scan(loader, "Segment", &cls_segment, L"sgt");
    get(loader, flags & 1 ? "Cold GUID and memory" : "Cold name and memory",
        flags, bytes, size, NULL);
    ((release_fn)VT(loader, 2))(loader);
}

int main(void)
{
    BYTE data[128];
    size_t size;
    void *loader;
    static const BYTE midi[] = {
        'M','T','h','d',0,0,0,6,0,0,0,1,1,0,
        'M','T','r','k',0,0,0,4,0,0xff,0x2f,0
    };
    log_file = fopen("C:\\DMSCAN\\RESULT.TXT", "w");
    if (!log_file)
        return 1;
    setvbuf(log_file, NULL, _IONBF, 0);
    CoInitialize(NULL);
    CreateDirectoryA("C:\\DMSCAN\\MUSIC", NULL);
    size = segment(data, 768);
    save("C:\\DMSCAN\\MUSIC\\ALPHA.SGT", data, size);
    size = segment(data, 1536);
    save("C:\\DMSCAN\\SECOND.SGT", data, size);
    riff("C:\\DMSCAN\\MUSIC\\STYLE.STY", "DMST", "guid");
    riff("C:\\DMSCAN\\MUSIC\\BAND.BND", "DMBD", "guid");
    riff("C:\\DMSCAN\\MUSIC\\CHORD.CDM", "DMPR", "guid");
    riff("C:\\DMSCAN\\MUSIC\\BANK.DLS", "DLS ", "dlid");
    save("C:\\DMSCAN\\MUSIC\\SONG.MID", midi, sizeof(midi));
    loader = new_loader();
    if (loader) {
        timestamp(loader);
        scan(loader, "Style", &cls_style, L"sty");
        inspect(loader, &cls_style);
        scan(loader, "Band", &cls_band, L"bnd");
        inspect(loader, &cls_band);
        scan(loader, "Chord map", &cls_chord, L"cdm");
        inspect(loader, &cls_chord);
        scan(loader, "DLS", &cls_dls, L"dls");
        inspect(loader, &cls_dls);
        scan(loader, "MIDI", &cls_segment, L"mid");
        inspect(loader, &cls_segment);
        ((release_fn)VT(loader, 2))(loader);
    }
    sources(data, size, FALSE);
    sources(data, size, TRUE);
    registration(FALSE);
    registration(TRUE);

    cache_history(&cls_segment, L"sgt");
    cache_history(&cls_style, L"sty");
    cache_history(&cls_style, L"empty");
    cold_memory(data, size, 0x401);
    cold_memory(data, size, 0x404);
    CoUninitialize();
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
