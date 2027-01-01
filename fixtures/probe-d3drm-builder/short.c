/* What GetVertices and GetGeometry of a Retained Mode mesh builder give for
   lists that are too short, and what AddFaces checks after Empty and Load,
   on Windows 98 SE. On top of outside.c. */
#define OUTSIDE_PART
#include "outside.c"

static const char *const names[] = {"points", "normals", "data"};
static DWORD have[3];

/* All three lists, with `less` of one of them missing. */
static void lists(IDirect3DRMMeshBuilder *b, int three, int which, DWORD room, int null_list) {
  static DWORD v[96], n[96], f[96];
  DWORD c[3] = {have[0], have[1], have[2]};
  HRESULT hr = 0xdead;
  memset(v, 0xee, sizeof v); memset(n, 0xee, sizeof n); memset(f, 0xee, sizeof f);
  if (which >= 0) c[which] = room;
  if (three) {
    IDirect3DRMMeshBuilder3 *b3 = NULL;
    IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
    LOG(" GetGeometry=%08lx", hr = IDirect3DRMMeshBuilder3_GetGeometry(b3, &c[0], null_list ? NULL : (void *)v, &c[1], null_list ? NULL : (void *)n, &c[2], null_list ? NULL : f));
    IDirect3DRMMeshBuilder3_Release(b3);
  } else LOG(" GetVertices=%08lx", hr = IDirect3DRMMeshBuilder_GetVertices(b, &c[0], null_list ? NULL : (void *)v, &c[1], null_list ? NULL : (void *)n, &c[2], null_list ? NULL : f));
  line("  %s room=%ld null=%d: counts %lu %lu %lu, written %d %d %d", which < 0 ? "all" : names[which], (long)room, null_list,
       c[0], c[1], c[2], v[0] != 0xeeeeeeee, n[0] != 0xeeeeeeee, f[0] != 0xeeeeeeee);
}
static void too_short(void) {
  static DWORD plain[] = {3, 0, 0, 1, 1, 2, 2, 0};
  int three, which, null_list;
  for (root = 1; root <= 3; root += 2) {
    IDirect3DRMMeshBuilder *b = new1();
    line("- made by root %d", root);
    IDirect3DRMMeshBuilder_AddFaces(b, 4, four, 3, normals.n, plain, NULL);
    have[0] = have[1] = have[2] = 0;
    IDirect3DRMMeshBuilder_GetVertices(b, &have[0], NULL, &have[1], NULL, &have[2], NULL);
    line(" has %lu %lu %lu", have[0], have[1], have[2]);
    for (three = 0; three < 2; ++three) {
      lists(b, three, -1, 0, 0);
      for (which = 0; which < 3; ++which) for (null_list = 0; null_list < 2; ++null_list) {
        lists(b, three, which, have[which] - 1, null_list);
        lists(b, three, which, 0, null_list);
      }
      lists(b, three, 0, 50, 0);
    }
  }
}
/* A normal's number that isn't there, after the builder was emptied. */
static void emptied(void) {
  static DWORD missing[] = {3, 0, 0, 1, 1, 2, 3, 0};
  for (root = 1; root <= 3; ++root) for (version = 1; version <= 3; version += 2) {
    IDirect3DRMMeshBuilder *b = new1();
    IDirect3DRMMeshBuilder3 *b3 = NULL;
    line("- made by root %d, interface %d", root, version);
    IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
    LOG(" Empty=%08lx", IDirect3DRMMeshBuilder3_Empty(b3, 0));
    IDirect3DRMMeshBuilder3_Release(b3);
    LOG(" AddFaces=%08lx", add_faces(b, 4, 3, missing));
    line(" faces=%d", IDirect3DRMMeshBuilder_GetFaceCount(b));
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  guard_start("C:\\SHORT.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&rm1)) return 1;
  TRY("short lists", too_short());
  TRY("after Empty", emptied());
  line("done");
  ExitProcess(0);
}
