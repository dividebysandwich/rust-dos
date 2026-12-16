/* Probe DirectMusic loader registration and enumeration on Windows 98. */
#include <windows.h>
#include <objbase.h>
#include <stdio.h>
#include <string.h>

#define DM_GUID(id) {id, 0xb39b, 0x11d1, {0x87,4,0,0x60,8,0x93,0xb1,0xbd}}
static const GUID cls_loader = DM_GUID(0xd2ac2892);
static const GUID cls_segment = DM_GUID(0xd2ac2882);
static const GUID cls_style = DM_GUID(0xd2ac288a);
static const GUID cls_all = DM_GUID(0xd2ac2893);
static const GUID iid_loader = {
    0x2ffaaca2, 0x5dca, 0x11d2, {0xaf,0xa6,0,0xaa,0,0x24,0xd8,0xb6}};
static const GUID iid_unknown = {0,0,0,{0xc0,0,0,0,0,0,0,0x46}};

#define VT(o, i) ((*(void ***)(o))[i])
typedef HRESULT (WINAPI *get_fn)(void *, void *, const GUID *, void **);
typedef HRESULT (WINAPI *dir_fn)(void *, const GUID *, const WCHAR *, BOOL);
typedef HRESULT (WINAPI *scan_fn)(void *, const GUID *, const WCHAR *,
                                 const WCHAR *);
typedef HRESULT (WINAPI *enum_fn)(void *, const GUID *, DWORD, void *);
typedef ULONG (WINAPI *release_fn)(void *);

typedef struct {
    DWORD size, flags;
    GUID object, class_id;
    DWORD date[2], version[2];
    WCHAR name[64], category[64], file[260];
    DWORD trailing[4];
} Desc;

static FILE *log_file;

static void segment(const char *file, DWORD id)
{
    /* A minimal, independently generated DMSG segment description. */
    DWORD head[] = {0, 768, 0, 0, 0, 768};
    GUID guid = DM_GUID(0);
    DWORD riff_size = 4 + 8 + sizeof(guid) + 8 + sizeof(head) + 12;
    FILE *f = fopen(file, "wb");
    if (!f)
        return;
    guid.Data1 = id;
    fwrite("RIFF", 1, 4, f);
    fwrite(&riff_size, 4, 1, f);
    fwrite("DMSGguid\x10\0\0\0", 1, 12, f);
    fwrite(&guid, 1, sizeof(guid), f);
    fwrite("segh\x18\0\0\0", 1, 8, f);
    fwrite(head, 1, sizeof(head), f);
    fwrite("LIST\x04\0\0\0trkl", 1, 12, f);
    fclose(f);
}

static void scan(void *loader, const char *label, const GUID *class_id,
                 const WCHAR *ext, const WCHAR *report)
{
    HRESULT hr = ((scan_fn)VT(loader, 6))(loader, class_id, ext, report);
    fprintf(log_file, "%s: %08lX\n", label, (unsigned long)hr);
}

static void enumerate(void *loader, const GUID *class_id)
{
    DWORD i;
    for (i = 0; i != 5; ++i) {
        Desc desc;
        HRESULT hr;
        void *object = NULL;
        memset(&desc, 0, sizeof(desc));
        desc.size = sizeof(desc);
        hr = ((enum_fn)VT(loader, 11))(loader, class_id, i, &desc);
        fprintf(log_file, "Enum %lu: %08lX", i, (unsigned long)hr);
        if (hr == S_OK) {
            fprintf(log_file, " flags=%lX object=%08lX file=%ls",
                    desc.flags, desc.object.Data1, desc.file);
            hr = ((get_fn)VT(loader, 3))(loader, &desc, &iid_unknown,
                                        &object);
            fprintf(log_file, " get=%08lX", (unsigned long)hr);
            if (object)
                ((release_fn)VT(object, 2))(object);
        }
        fputc('\n', log_file);
        if (hr != S_OK)
            break;
    }
}

static void inspect_cache(const char *file)
{
    FILE *cache = fopen(file, "rb");
    BYTE header[512];
    size_t i, n;
    long size;
    DWORD hash = 2166136261UL;
    if (!cache) {
        fprintf(log_file, "%s absent\n", file);
        return;
    }
    fseek(cache, 0, SEEK_END);
    size = ftell(cache);
    rewind(cache);
    n = fread(header, 1, sizeof(header), cache);
    for (i = 0; i < n; ++i)
        hash = (hash ^ header[i]) * 16777619UL;
    fprintf(log_file, "%s size=%ld fnv1a=%08lX\n", file, size, hash);
    fclose(cache);
}

static void directory_change(BOOL clear)
{
    void *loader = NULL;
    HRESULT hr;
    void *object = NULL;
    Desc d;
    const GUID instance = DM_GUID(0x01000001);
    hr = CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                          &iid_loader, &loader);
    fprintf(log_file, "Directory change clear=%d, loader=%08lX\n",
            clear, (unsigned long)hr);
    if (!loader)
        return;
    CreateDirectoryA("C:\\DMSCAN\\NEW", NULL);
    segment("C:\\DMSCAN\\NEW\\DELTA.SGT", 0x01000004);
    ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
    scan(loader, "Scan original", &cls_segment, L"sgt", NULL);
    hr = ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\NEW", clear);
    fprintf(log_file, "Change directory: %08lX\n", (unsigned long)hr);
    memset(&d, 0, sizeof(d));
    d.size = sizeof(d);
    d.flags = 3;
    d.class_id = cls_segment;
    d.object = instance;
    hr = ((get_fn)VT(loader, 3))(loader, &d, &iid_unknown, &object);
    fprintf(log_file, "Lookup old GUID: %08lX\n", (unsigned long)hr);
    if (object)
        ((release_fn)VT(object, 2))(object);
    enumerate(loader, &cls_segment);
    scan(loader, "Scan new directory", &cls_segment, L"sgt", NULL);
    enumerate(loader, &cls_segment);
    ((release_fn)VT(loader, 2))(loader);
}
int main(void)
{
    void *loader = NULL;
    HRESULT hr;
    log_file = fopen("C:\\DMSCAN\\RESULT.TXT", "w");
    if (!log_file)
        return 1;
    setvbuf(log_file, NULL, _IONBF, 0);
    CoInitialize(NULL);
    CreateDirectoryA("C:\\DMSCAN\\MUSIC", NULL);
    SetCurrentDirectoryA("C:\\DMSCAN");
    segment("C:\\DMSCAN\\MUSIC\\ALPHA.SGT", 0x01000001);
    segment("C:\\DMSCAN\\MUSIC\\BETA.SGT", 0x01000002);
    hr = CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                          &iid_loader, &loader);
    fprintf(log_file, "Loader: %08lX\n", (unsigned long)hr);
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all,
                              L"C:\\DMSCAN\\MUSIC", TRUE);
        scan(loader, "Fresh cache without matches", &cls_segment, L"no",
             L"C:\\DMSCAN\\MISS.DAT");
        inspect_cache("C:\\DMSCAN\\MISS.DAT");
        scan(loader, "Fresh cache with matches", &cls_segment, L"sgt",
             L"INDEX.DAT");
        inspect_cache("C:\\DMSCAN\\INDEX.DAT");
        inspect_cache("C:\\DMSCAN\\MUSIC\\INDEX.DAT");
        enumerate(loader, &cls_segment);
        scan(loader, "Repeat same cache", &cls_segment, L"sgt", L"INDEX.DAT");
        inspect_cache("C:\\DMSCAN\\INDEX.DAT");
        scan(loader, "Different filename with no new objects", &cls_segment,
             L"sgt", L"C:\\DMSCAN\\NEW.DAT");
        inspect_cache("C:\\DMSCAN\\NEW.DAT");
        scan(loader, "Style class without matches", &cls_style, L"sty",
             L"C:\\DMSCAN\\STYLE.DAT");
        inspect_cache("C:\\DMSCAN\\STYLE.DAT");
        scan(loader, "Invalid parent", &cls_segment, L"sgt",
             L"C:\\DMSCAN\\ABSENT\\INDEX.DAT");
        scan(loader, "Empty cache filename", &cls_segment, L"sgt", L"");
        ((release_fn)VT(loader, 2))(loader);
    }
    loader = NULL;
    hr = CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                          &iid_loader, &loader);
    fprintf(log_file, "Second loader: %08lX\n", (unsigned long)hr);
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all,
                              L"C:\\DMSCAN\\MUSIC", TRUE);
        scan(loader, "Reuse cache with source files present", &cls_segment,
             L"sgt", L"INDEX.DAT");
        enumerate(loader, &cls_segment);
        ((release_fn)VT(loader, 2))(loader);
    }
    DeleteFileA("C:\\DMSCAN\\MUSIC\\BETA.SGT");
    loader = NULL;
    hr = CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                          &iid_loader, &loader);
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all,
                              L"C:\\DMSCAN\\MUSIC", TRUE);
        scan(loader, "Reuse cache after deleting source", &cls_segment,
             L"sgt", L"INDEX.DAT");
        enumerate(loader, &cls_segment);
        inspect_cache("C:\\DMSCAN\\INDEX.DAT");
        ((release_fn)VT(loader, 2))(loader);
    }
    directory_change(FALSE);
    directory_change(TRUE);
    CoUninitialize();
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
