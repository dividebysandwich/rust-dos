/* SetObject and mixed-class registration behavior. */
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

typedef HRESULT (WINAPI *set_fn)(void *, Desc *);

static void set_file(void *loader, const char *label, const GUID *class_id,
                     const WCHAR *filename)
{
    Desc desc;
    HRESULT hr;
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    desc.class_id = *class_id;
    desc.flags = 0x32;
    {
        unsigned i = 0;
        while ((desc.file[i] = filename[i]) != 0)
            ++i;
    }
    hr = ((set_fn)VT(loader, 4))(loader, &desc);
    fprintf(log_file, "%s: %08lX\n", label, (unsigned long)hr);
}

static void style(const char *file, DWORD id)
{
    DWORD riff_size = 28;
    GUID guid = DM_GUID(0);
    FILE *f = fopen(file, "wb");
    if (!f)
        return;
    guid.Data1 = id;
    fwrite("RIFF", 1, 4, f);
    fwrite(&riff_size, 4, 1, f);
    fwrite("DMSTguid\x10\0\0\0", 1, 12, f);
    fwrite(&guid, 1, sizeof(guid), f);
    fclose(f);
}

static void inspect(void *loader, const GUID *class_id)
{
    DWORD i;
    for (i = 0; i != 5; ++i) {
        Desc desc;
        HRESULT hr;
        memset(&desc, 0, sizeof(desc));
        desc.size = sizeof(desc);
        hr = ((enum_fn)VT(loader, 11))(loader, class_id, i, &desc);
        fprintf(log_file, "Enum %lu: %08lX", i, (unsigned long)hr);
        if (hr == S_OK)
            fprintf(log_file, " class=%08lX object=%08lX flags=%lX file=%ls",
                    desc.class_id.Data1, desc.object.Data1, desc.flags,
                    desc.file);
        fputc('\n', log_file);
        if (hr != S_OK)
            break;
    }
}

static void lookup_guid(void *loader, const GUID *class_id)
{
    const GUID instance = DM_GUID(0x01000001);
    Desc desc;
    HRESULT hr;
    void *object = NULL;
    memset(&desc, 0, sizeof(desc));
    desc.size = sizeof(desc);
    desc.flags = 3;
    desc.class_id = *class_id;
    desc.object = instance;
    hr = ((get_fn)VT(loader, 3))(loader, &desc, &iid_unknown, &object);
    fprintf(log_file, "Guid lookup class %08lX: %08lX\n",
            class_id->Data1, (unsigned long)hr);
    if (object)
        ((release_fn)VT(object, 2))(object);
}

static void registration(BOOL scan_first)
{
    void *loader = NULL;
    HRESULT hr = CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                                  &iid_loader, &loader);
    fprintf(log_file, "Loader, scan first %d: %08lX\n",
            scan_first, (unsigned long)hr);
    if (!loader)
        return;
    ((dir_fn)VT(loader, 5))(loader, &cls_all, L"C:\\DMSCAN\\MUSIC", TRUE);
    if (scan_first)
        scan(loader, "Scan", &cls_segment, L"sgt", NULL);
    set_file(loader, "SetObject alternate", &cls_segment,
             L"C:\\DMSCAN\\SECOND.SGT");
    if (!scan_first)
        scan(loader, "Scan", &cls_segment, L"sgt", NULL);
    inspect(loader, &cls_segment);
    set_file(loader, "SetObject style with same GUID", &cls_style,
             L"C:\\DMSCAN\\THEME.STY");
    inspect(loader, &cls_all);
    lookup_guid(loader, &cls_segment);
    lookup_guid(loader, &cls_style);
    lookup_guid(loader, &cls_all);
    inspect(loader, &cls_all);
    ((release_fn)VT(loader, 2))(loader);
}

int main(void)
{
    log_file = fopen("C:\\DMSCAN\\RESULT.TXT", "w");
    if (!log_file)
        return 1;
    setvbuf(log_file, NULL, _IONBF, 0);
    CoInitialize(NULL);
    CreateDirectoryA("C:\\DMSCAN\\MUSIC", NULL);
    segment("C:\\DMSCAN\\MUSIC\\ALPHA.SGT", 0x01000001);
    segment("C:\\DMSCAN\\SECOND.SGT", 0x01000001);
    style("C:\\DMSCAN\\THEME.STY", 0x01000001);
    registration(FALSE);
    registration(TRUE);
    CoUninitialize();
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
