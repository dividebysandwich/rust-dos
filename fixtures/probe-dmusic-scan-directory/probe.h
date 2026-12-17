/* DirectMusic loader probe declarations. */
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
