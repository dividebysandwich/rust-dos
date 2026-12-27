// Compare the stack before and after the documented x86 stdcall.
#define COBJMACROS
#include <windows.h>
#include <ddraw.h>

typedef struct Object Object;
typedef HRESULT (WINAPI *Surface12)(Object *, GUID *, IDirectDraw *,
                                    IDirectDrawSurface *, Object **);
typedef HRESULT (WINAPI *Surface3)(Object *, GUID *, IDirectDraw *,
                                   IDirectDrawSurface *, DWORD, Object **);
typedef struct {
  HRESULT (WINAPI *query)(Object *, const GUID *, Object **);
  ULONG (WINAPI *add)(Object *);
  ULONG (WINAPI *drop)(Object *);
  FARPROC other[12];
  union { Surface12 early; Surface3 latest; } device;
} Methods;
struct Object { Methods *v; };
typedef HRESULT (WINAPI *Create)(Object **);
typedef HRESULT (WINAPI *Draw)(GUID *, IDirectDraw **, IUnknown *);
static const GUID rm2 = {0x4516ecc8, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID rm3 = {0x4516ec83, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static HANDLE output;
static DDSURFACEDESC desc;
static void check(int version, Object *root, IDirectDraw *dd,
                  IDirectDrawSurface *surface) {
  Object *device = NULL;
  DWORD before, after, n;
  char text[120];
  HRESULT hr;
  __asm mov before, esp
  if (version == 3)
    hr = root->v->device.latest(root, NULL, dd, surface, 0, &device);
  else
    hr = root->v->device.early(root, NULL, dd, surface, &device);
  __asm mov after, esp
  wsprintfA(text, "rm%d words=%d stack_delta=%d hr=%08x device=%d\r\n",
            version, version == 3 ? 6 : 5, after - before, hr, !!device);
  WriteFile(output, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(output);
  if (!hr && device) device->v->drop(device);
}
void start(void) {
  Draw draw = (Draw)GetProcAddress(LoadLibraryA("ddraw"), "DirectDrawCreate");
  Create create = (Create)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  IDirectDraw *dd;
  Object *a, *b, *c;
  DWORD n;
  int i;
  output = CreateFileA("C:\\SURF.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
  if (!create || !draw || create(&a) || a->v->query(a, &rm2, &b) ||
      a->v->query(a, &rm3, &c) || draw(NULL, &dd, NULL) ||
      IDirectDraw_SetCooperativeLevel(dd, NULL, DDSCL_NORMAL))
    ExitProcess(1);
  desc.dwSize = sizeof(desc);
  desc.dwFlags = DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH;
  desc.dwWidth = desc.dwHeight = 64;
  desc.ddsCaps.dwCaps = DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN |
                        DDSCAPS_SYSTEMMEMORY;
  for (i = 1; i <= 3; ++i) {
    IDirectDrawSurface *surface;
    if (IDirectDraw_CreateSurface(dd, &desc, &surface, NULL)) ExitProcess(2);
    check(i, i == 1 ? a : i == 2 ? b : c, dd, surface);
    IDirectDrawSurface_Release(surface);
  }
  IDirectDraw_Release(dd);
  c->v->drop(c);
  b->v->drop(b);
  a->v->drop(a);
  WriteFile(output, "done\r\n", 6, &n, NULL);
  CloseHandle(output);
  ExitProcess(0);
}
