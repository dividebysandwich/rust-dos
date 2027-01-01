/* SetName, GetName and GetClassName of each kind of Retained Mode object
   on Windows 98 SE. The screen and the scene are those of
   ../probe-d3drm-render/render.c. */
#define BUILDER_PART
#include "../probe-d3drm-builder/builder.c"

/* The first methods, which all of them have in the same places. */
#define O(p) ((IDirect3DRMObject *)(p))

static char room[400];
static void name_is(const char *tag, void *p, DWORD size, int with) {
  HRESULT hr = 0xdead;
  DWORD n = size;
  memset(room, '#', sizeof room);
  room[sizeof room - 1] = 0;
  TRY(tag, hr = IDirect3DRMObject_GetName(O(p), &n, with ? room : NULL));
  room[24] = 0;
  line(" %s GetName(%lu%s)=%08lx %lu \"%s\"", tag, size, with ? "" : ", null", hr, n, with ? room : "");
}
static void class_is(void *p, DWORD size, int with) {
  HRESULT hr = 0xdead;
  DWORD n = size;
  memset(room, '#', sizeof room);
  TRY("class", hr = IDirect3DRMObject_GetClassName(O(p), &n, with ? room : NULL));
  room[24] = 0;
  line(" GetClassName(%lu%s)=%08lx %lu \"%s\"", size, with ? "" : ", null", hr, n, with ? room : "");
}
static void set(void *p, const char *name) {
  HRESULT hr = 0xdead;
  TRY(" SetName", hr = IDirect3DRMObject_SetName(O(p), name));
  line(" SetName(%.20s)=%08lx refs=%lu", name ? name : "null", hr, refs(p));
}
static void object(const char *kind, void *p) {
  static char own[8] = "Abcd";
  static char large[320];
  IDirect3DRMObject2 *two = NULL;
  DWORD n;
  HRESULT hr;
  line("%s: %d refs=%lu", kind, !!p, refs(p));
  if (!p) return;
  class_is(p, 40, 1);
  class_is(p, 0, 0);
  class_is(p, 3, 1);
  TRY(" class without a size", LOG(" GetClassName(null)=%08lx", IDirect3DRMObject_GetClassName(O(p), NULL, room)));
  name_is("new", p, 40, 1);
  name_is("new", p, 40, 0);
  strcpy(own, "Abcd");
  set(p, own);
  own[0] = 'X';
  name_is("named", p, 40, 1);
  name_is("named", p, 0, 0);
  name_is("named", p, 5, 1);
  name_is("named", p, 4, 1);
  name_is("named", p, 0, 1);
  TRY(" name without a size", LOG(" GetName(null)=%08lx", IDirect3DRMObject_GetName(O(p), NULL, room)));
  set(p, "Efghijk");
  name_is("renamed", p, 40, 1);
  hr = IDirect3DRMObject_QueryInterface(O(p), &IID_IDirect3DRMObject2, (void **)&two);
  line(" Object2=%08lx", hr);
  if (!hr && two) {
    n = 40;
    memset(room, 0, sizeof room);
    TRY(" Object2 name", hr = two->lpVtbl->GetName(two, &n, room));
    line(" Object2 GetName=%08lx %lu \"%s\"", hr, n, room);
    TRY(" Object2 set", hr = two->lpVtbl->SetName(two, "Second"));
    line(" Object2 SetName=%08lx", hr);
    name_is("by Object2", p, 40, 1);
    IDirect3DRMObject2_Release(two);
  }
  set(p, "");
  name_is("empty", p, 40, 1);
  set(p, "Again");
  set(p, NULL);
  name_is("null", p, 40, 1);
  memset(large, 'l', 300);
  set(p, large);
  name_is("300", p, 0, 0);
  name_is("300", p, 301, 1);
  set(p, "Last");
}
static int __cdecl seen(struct _IDirect3DRMUserVisual *v, void *a, D3DRMUSERVISUALREASON r, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  (void)v; (void)a; (void)r; (void)d; (void)p;
  return 0;
}
static void all(void) {
  static unsigned char pixels[64];
  IDirect3DRMFrame *f = NULL, *g = NULL;
  IDirect3DRMFrame3 *f3 = NULL;
  IDirect3DRMLight *l = NULL;
  IDirect3DRMMesh *m = NULL, *copy = NULL;
  IDirect3DRMTexture *t = NULL;
  IDirect3DRMMaterial *k = NULL;
  IDirect3DRMMeshBuilder *b = NULL;
  IDirect3DRMUserVisual *u = NULL;
  IDirect3DRMFace *e = NULL;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = pixels;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  IDirect3DRM_CreateFrame(rm1, NULL, &f);
  object("frame", f);
  IDirect3DRMFrame_QueryInterface(f, &IID_IDirect3DRMFrame3, (void **)&f3);
  if (f3) { name_is("its Frame3", f3, 40, 1); IDirect3DRMFrame3_Release(f3); }
  IDirect3DRM_CreateFrame(rm1, f, &g);
  set(g, "Last");
  name_is("a second frame", g, 40, 1);
  name_is("the first", f, 40, 1);
  IDirect3DRM_CreateLightRGB(rm1, D3DRMLIGHT_POINT, 1, 1, 1, &l);
  object("light", l);
  object("device", rdev);
  object("viewport", view);
  IDirect3DRM_CreateMesh(rm1, &m);
  object("mesh", m);
  if (m) {
    LOG("clone=%08lx", IDirect3DRMMesh_Clone(m, NULL, &IID_IDirect3DRMMesh, (void **)&copy));
    if (copy) name_is("the clone", copy, 40, 1);
  }
  LOG("texture=%08lx", IDirect3DRM_CreateTexture(rm1, &image, &t));
  object("texture", t);
  IDirect3DRM_CreateMaterial(rm1, 5, &k);
  object("material", k);
  IDirect3DRM_CreateMeshBuilder(rm1, &b);
  object("builder", b);
  IDirect3DRM_CreateUserVisual(rm1, (D3DRMUSERVISUALCALLBACK)seen, NULL, &u);
  object("user visual", u);
  IDirect3DRM_CreateFace(rm1, &e);
  object("face", e);
}
/* A mesh from a named builder, and a face's name inside one. */
static void carried(void) {
  IDirect3DRMMeshBuilder *b = NULL;
  IDirect3DRMMesh *m = NULL;
  IDirect3DRMFace *f = NULL;
  int i;
  static const float at[] = {0, 0, 0, 0, 2, 0, 2, 2, 0};
  IDirect3DRM_CreateMeshBuilder(rm1, &b);
  IDirect3DRM_CreateFace(rm1, &f);
  for (i = 0; i < 9; i += 3) IDirect3DRMFace_AddVertex(f, at[i], at[i + 1], at[i + 2]);
  set(b, "Builder1");
  set(f, "Face1");
  LOG("AddFace=%08lx", IDirect3DRMMeshBuilder_AddFace(b, f));
  name_is("the face", f, 40, 1);
  LOG("CreateMesh=%08lx", IDirect3DRMMeshBuilder_CreateMesh(b, &m));
  if (m) name_is("the mesh", m, 40, 1);
}
/* A name from a file and one from the program, in either order. */
static const char XFILE[] = "xof 0302txt 0032\nMesh FromFile {\n3;\n0;0;0;,\n0;2;0;,\n2;2;0;;\n1;\n3;0,1,2;;\n}\n";
static void from_file(void) {
  int i;
  for (i = 0; i < 3; ++i) {
    IDirect3DRMMeshBuilder *b = NULL;
    D3DRMLOADMEMORY m;
    HRESULT hr;
    m.lpMemory = (void *)XFILE;
    m.dSize = sizeof XFILE - 1;
    IDirect3DRM_CreateMeshBuilder(rm1, &b);
    if (i) set(b, "Mine");
    if (i == 2) set(b, NULL);
    hr = IDirect3DRMMeshBuilder_Load(b, &m, NULL, D3DRMLOAD_FROMMEMORY, NULL, NULL);
    line("Load %d=%08lx", i, hr);
    name_is("loaded", b, 40, 1);
    set(b, NULL);
    name_is("taken away", b, 40, 1);
    hr = IDirect3DRMMeshBuilder_Load(b, &m, NULL, D3DRMLOAD_FROMMEMORY, NULL, NULL);
    line("Load again=%08lx", hr);
    name_is("again", b, 40, 1);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\NAMES.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# all"); TRY("all", all());
    line("# carried"); TRY("carried", carried());
    line("# from a file"); TRY("from a file", from_file());
  }
  line("done");
  ExitProcess(0);
}
