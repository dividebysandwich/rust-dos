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
    segment("C:\\DMSCAN\\MUSIC\\ALPHA.SGT", 0x01000001);
    segment("C:\\DMSCAN\\MUSIC\\BETA.SGT", 0x01000002);
    segment("C:\\DMSCAN\\MUSIC\\GAMMA.OTH", 0x01000003);
    {
        FILE *empty = fopen("C:\\DMSCAN\\MUSIC\\EMPTY.SGT", "wb");
        if (empty)
            fclose(empty);
    }
    hr = CoCreateInstance(&cls_loader, NULL, CLSCTX_INPROC_SERVER,
                          &iid_loader, &loader);
    fprintf(log_file, "Loader: %08lX\n", (unsigned long)hr);
    if (loader) {
        scan(loader, "Before search directory", &cls_segment, L"sgt", NULL);
        hr = ((dir_fn)VT(loader, 5))(loader, &cls_all,
                                    L"C:\\DMSCAN\\MUSIC", TRUE);
        fprintf(log_file, "SetSearchDirectory: %08lX\n", (unsigned long)hr);
        scan(loader, "No extension matches", &cls_segment, L"no", NULL);
        scan(loader, "Wrong class", &cls_style, L"sgt", NULL);
        scan(loader, "Segments", &cls_segment, L"sgt", NULL);
        enumerate(loader, &cls_segment);
        scan(loader, "Repeat", &cls_segment, L"SGT", NULL);
        enumerate(loader, &cls_segment);
        scan(loader, "Wildcard", &cls_segment, L"*", NULL);
        enumerate(loader, &cls_segment);
        scan(loader, "All classes", &cls_all, L"*", NULL);
        scan(loader, "Leading dot", &cls_segment, L".sgt", NULL);
        scan(loader, "Report file", &cls_segment, L"sgt",
             L"C:\\DMSCAN\\INDEX.DAT");
        fprintf(log_file, "Report exists: %d\n",
                GetFileAttributesA("C:\\DMSCAN\\INDEX.DAT") != (DWORD)-1);
        ((release_fn)VT(loader, 2))(loader);
    }
    CoUninitialize();
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
