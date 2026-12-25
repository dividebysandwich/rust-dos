/* What the pointers that DirectDrawEnumerate and Direct3D's EnumDevices
   give to their callbacks point at once the list has ended. */
#define COBJMACROS
#define CINTERFACE
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>
#include "../probe-d3drm-scene/guard.h"

static struct { GUID *guid; char *text, *name; void *hal, *hel; GUID was; char first[40], said[90]; } seen[32], old[8];
/* From `start` on are those of the last list. */
static int count, start;

/* The module or the kind of memory that holds an address. */
static const char *holder(void *p) {
  static char name[4][MAX_PATH];
  static int turn;
  char *to = name[turn++ & 3], *slash;
  MEMORY_BASIC_INFORMATION m;
  memset(&m, 0, sizeof m);
  if (!p) return "null";
  VirtualQuery(p, &m, sizeof m);
  if (m.State != MEM_COMMIT) return "nothing";
  if (GetModuleFileNameA((HMODULE)m.AllocationBase, to, MAX_PATH)) {
    slash = strrchr(to, '\\');
    return slash ? slash + 1 : to;
  }
  return (char *)p > (char *)&m - 0x10000 && (char *)p < (char *)&m + 0x10000 ? "stack" : "memory";
}
static void keep(GUID *g, char *text, char *name, void *hal, void *hel) {
  if (count >= 32) return;
  seen[count].guid = g; seen[count].text = text; seen[count].name = name;
  seen[count].hal = hal; seen[count].hel = hel;
  if (g) seen[count].was = *g;
  if (name) lstrcpynA(seen[count].first, name, 40);
  if (text) lstrcpynA(seen[count].said, text, 90);
  ++count;
}
static HRESULT CALLBACK device(GUID *g, char *text, char *name, D3DDEVICEDESC *hal, D3DDEVICEDESC *hel, void *c) {
  (void)c;
  keep(g, text, name, hal, hel);
  return D3DENUMRET_OK;
}
static BOOL CALLBACK screen(GUID *g, char *text, char *name, void *c) {
  (void)c;
  keep(g, text, name, NULL, NULL);
  return TRUE;
}
static HRESULT list_devices(IUnknown *d3d, int v) {
  LPD3DENUMDEVICESCALLBACK f = (LPD3DENUMDEVICESCALLBACK)device;
  /* The slot is the same in IDirect3D2 and 3. */
  return v ? IDirect3D2_EnumDevices((IDirect3D2 *)d3d, f, NULL) : IDirect3D_EnumDevices((IDirect3D *)d3d, f, NULL);
}
static void after(const char *when) {
  int i, k;
  line(" %s", when);
  for (i = 0; i < count; ++i) {
    /* The one before with the same pointer. */
    int guid = -1, text = -1, name = -1;
    for (k = 0; k < i; ++k) {
      if (seen[k].guid && seen[k].guid == seen[i].guid) guid = k;
      if (seen[k].text == seen[i].text) text = k;
      if (seen[k].name == seen[i].name) name = k;
    }
    line("  %d guid in %s, as %d; text in %s, as %d; name in %s, as %d; hal in %s, hel in %s", i, holder(seen[i].guid),
         guid, holder(seen[i].text), text, holder(seen[i].name), name, holder(seen[i].hal), holder(seen[i].hel));
    TRY("   guid", line("   guid %08lx still %d", seen[i].guid ? seen[i].guid->Data1 : 0,
        seen[i].guid ? !memcmp(seen[i].guid, &seen[i].was, 16) : -1));
    TRY("   name", line("   name still %d", seen[i].name ? !strncmp(seen[i].name, seen[i].first, 39) : -1));
    TRY("   text", line("   text still %d", seen[i].text ? !strncmp(seen[i].text, seen[i].said, 89) : -1));
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(GUID *, IDirectDraw **, IUnknown *);
  HRESULT (WINAPI *list)(LPDDENUMCALLBACKA, void *);
  HMODULE dll = LoadLibraryA("ddraw");
  static const IID *const iid[] = {&IID_IDirect3D, &IID_IDirect3D2, &IID_IDirect3D3};
  IDirectDraw *dd = NULL;
  int v, i, n;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\ENUMPTR.TXT");
  make = (void *)GetProcAddress(dll, "DirectDrawCreate");
  list = (void *)GetProcAddress(dll, "DirectDrawEnumerateA");
  line("screens=%08lx", list(screen, NULL));
  after("after the list");
  count = 0;
  line("create=%08lx", make(NULL, &dd, NULL));
  for (v = 0; v < 3; ++v) {
    IUnknown *d3d = NULL;
    HRESULT hr = IDirectDraw_QueryInterface(dd, iid[v], (void **)&d3d);
    line("IDirect3D%d=%08lx", v + 1, hr);
    if (hr) continue;
    start = count;
    line(" list=%08lx", list_devices(d3d, v));
    after("after the list");
    /* A second list, whose pointers aren't kept. */
    n = count - start;
    for (i = 0; i < n && i < 8; ++i) old[i] = seen[start + i];
    count = start;
    list_devices(d3d, v);
    for (i = 0; i < n && i < 8; ++i)
      line(" again %d in the same place: guid %d, text %d, name %d", i, old[i].guid == seen[start + i].guid,
           old[i].text == seen[start + i].text, old[i].name == seen[start + i].name);
    IUnknown_Release(d3d);
    after("after its release");
  }
  IDirectDraw_Release(dd);
  after("after DirectDraw's release");
  line("free=%d, D3DIM is there=%d", FreeLibrary(dll), GetModuleHandleA("d3dim") != NULL);
  after("after the DLL is freed");
  dll = LoadLibraryA("ddraw");
  line("DDRAW again=%d, D3DIM is there=%d", dll != NULL, GetModuleHandleA("d3dim") != NULL);
  after("after it is loaded again");
  line("done");
  ExitProcess(0);
}
