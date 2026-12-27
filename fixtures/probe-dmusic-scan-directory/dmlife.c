/* Search order, named cache errors and registration lifetime. */
#include "probe.h"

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
        if (hr != S_OK) {
            fprintf(log_file, "Enum count=%lu end=%08lX\n", i, (unsigned long)hr);
            break;
        }
        hr = ((get_fn)VT(loader, 3))(loader, &desc, &iid_unknown, &object);
        fprintf(log_file, "  Cached=%d Absolute name=%d GetObject=%08lX\n",
                !!(desc.flags & 0x200), desc.file[1] == L':',
                (unsigned long)hr);
        if (object)
            ((release_fn)VT(object, 2))(object);
    }
}

static void check_order(void *loader)
{
    WIN32_FIND_DATAA file;
    HANDLE search = FindFirstFileA("*.SGT", &file);
    DWORD i = 0;
    BOOL matches = TRUE;
    if (search == INVALID_HANDLE_VALUE) {
        fputs("FindFirstFile failed\n", log_file);
        return;
    }
    do {
        Desc desc;
        HRESULT hr;
        size_t j = 0;
        memset(&desc, 0, sizeof(desc));
        desc.size = sizeof(desc);
        hr = ((enum_fn)VT(loader, 11))(loader, &cls_segment, i++, &desc);
        if (hr != S_OK) {
            matches = FALSE;
            break;
        }
        while (desc.file[j] && desc.file[j] == (WCHAR)file.cFileName[j])
            ++j;
        if (desc.file[j] != (WCHAR)file.cFileName[j])
            matches = FALSE;
    } while (FindNextFileA(search, &file));
    FindClose(search);
    fprintf(log_file, "Matches guest file order=%d entries=%lu\n", matches, i);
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

typedef HRESULT (WINAPI *set_fn)(void *, Desc *);

static void lookup(void *loader, DWORD id, const char *label)
{
    Desc desc;
    GUID instance = DM_GUID(0);
    HRESULT hr;
    void *obj = NULL;
    instance.Data1 = id;
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    desc.class_id = cls_segment;
    desc.flags = 3;
    desc.object = instance;
    hr = ((get_fn)VT(loader, 3))(loader, &desc, &iid_unknown, &obj);
    fprintf(log_file, "%s lookup: %08lX\n", label, (unsigned long)hr);
    if (obj)
        ((release_fn)VT(obj, 2))(obj);
}

static void *new_loader(void)
{
    void *loader = NULL;
    CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                     &iid_loader, &loader);
    return loader;
}

static void set_file(void *loader)
{
    Desc desc;
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    desc.class_id = cls_segment;
    desc.flags = 0x32;
    memcpy(desc.file, L"C:\\DMSCAN\\EXPLICIT.SGT",
           sizeof(L"C:\\DMSCAN\\EXPLICIT.SGT"));
    fprintf(log_file, "SetObject: %08lX\n",
            (unsigned long)((set_fn)VT(loader, 4))(loader, &desc));
}

int main(void)
{
    void *loader;
    FILE *invalid;
    HRESULT hr;
    log_file = fopen("C:\\DMSCAN\\RESULT.TXT", "w");
    if (!log_file)
        return 1;
    setvbuf(log_file, NULL, _IONBF, 0);
    CoInitialize(NULL);
    CreateDirectoryA("C:\\DMSCAN\\MUSIC", NULL);
    CreateDirectoryA("C:\\DMSCAN\\OTHER", NULL);
    segment("C:\\DMSCAN\\MUSIC\\ZETA.SGT", 0x01000001);
    segment("C:\\DMSCAN\\MUSIC\\ALPHA.SGT", 0x01000001);
    segment("C:\\DMSCAN\\MUSIC\\BETA.SGT", 0x01000002);
    segment("C:\\DMSCAN\\EXPLICIT.SGT", 0x01000003);
    SetCurrentDirectoryA("C:\\DMSCAN\\MUSIC");
    loader = new_loader();
    if (loader) {
        scan(loader, "Current directory", &cls_segment, L"sgt", NULL);
        check_order(loader);
        enumerate(loader, &cls_segment);
        ((release_fn)VT(loader, 2))(loader);
    }
    loader = new_loader();
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
        scan(loader, "Invalid cache with matches", &cls_segment,
             L"sgt", L"C:\\DMSCAN\\ABSENT\\INDEX.DAT");
        enumerate(loader, &cls_segment);
        ((release_fn)VT(loader, 2))(loader);
    }
    loader = new_loader();
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
        invalid = fopen("C:\\DMSCAN\\INDEX.DAT", "wb");
        if (invalid) {
            fputs("invalid", invalid);
            fclose(invalid);
        }
        scan(loader, "Existing invalid cache", &cls_segment,
             L"sgt", L"C:\\DMSCAN\\INDEX.DAT");
        inspect_cache("C:\\DMSCAN\\INDEX.DAT");
        lookup(loader, 0x01000001, "First, before clear");
        set_file(loader);
        hr = ((dir_fn)VT(loader, 5))(loader, &cls_all,
                                    L"C:\\DMSCAN\\OTHER", TRUE);
        fprintf(log_file, "Changed directory clear: %08lX\n", (unsigned long)hr);
        lookup(loader, 0x01000001, "Loaded after clear");
        lookup(loader, 0x01000002, "Unloaded after clear");
        lookup(loader, 0x01000003, "Explicit after clear");
        enumerate(loader, &cls_segment);
        ((release_fn)VT(loader, 2))(loader);
    }
    loader = new_loader();
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
        scan(loader, "Fresh same directory", &cls_segment, L"sgt", NULL);
        hr = ((dir_fn)VT(loader, 5))(loader, &cls_all,
                                    L"C:\\DMSCAN\\MUSIC", TRUE);
        fprintf(log_file, "Same directory clear: %08lX\n", (unsigned long)hr);
        enumerate(loader, &cls_segment);
        ((release_fn)VT(loader, 2))(loader);
    }
    loader = new_loader();
    if (loader) {
        ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
        scan(loader, "Empty scan", &cls_segment, L"no", NULL);
        set_file(loader);
        lookup(loader, 0x01000003, "Explicit after empty scan");
        enumerate(loader, &cls_all);
        ((release_fn)VT(loader, 2))(loader);
    }
    CoUninitialize();
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
