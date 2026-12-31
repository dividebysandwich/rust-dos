/* Retained Mode mesh builders that make faces and hand them out, on
   Windows 98 SE: CreateFace, GetFaces, GetFace and the array of AddFaces.
   On top of builder.c. */
#define BUILDER_PART
#include "builder.c"

static const float one[] = {0, 0, 0, 0, 2, 0, 2, 2, 0}, two[] = {0, 0, 1, 2, 2, 1, 2, 0, 1};
static void corners(IDirect3DRMFace *f, const float *at, int n) {
  int i;
  for (i = 0; i < n; ++i) {
    HRESULT hr = IDirect3DRMFace_AddVertex(f, at[3 * i], at[3 * i + 1], at[3 * i + 2]);
    if (hr) line(" AddVertex %d=%08lx", i, hr);
  }
}
static int which(void *p) {
  void *as1 = NULL, *as2 = NULL;
  int r = 0;
  if (!p) return -1;
  IUnknown_QueryInterface(U(p), &IID_IDirect3DRMFace, &as1);
  IUnknown_QueryInterface(U(p), &IID_IDirect3DRMFace2, &as2);
  if (as1 == p) r = 1;
  if (as2 == p) r = 2;
  if (as1) IUnknown_Release(U(as1));
  if (as2) IUnknown_Release(U(as2));
  return r;
}
static IDirect3DRMMeshBuilder *builder1(void) {
  IDirect3DRMMeshBuilder *b = NULL;
  IDirect3DRM_CreateMeshBuilder(rm1, &b);
  return b;
}
static void see(IDirect3DRMMeshBuilder *b) {
  IDirect3DRMMeshBuilder3 *b3 = NULL;
  IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
  inside(b3);
  mesh_of(b3);
  IDirect3DRMMeshBuilder3_Release(b3);
}
static void array_is(const char *tag, IDirect3DRMFaceArray *a, IDirect3DRMFace *f, IDirect3DRMFace *g) {
  DWORD i, n = 0;
  TRY(" size", n = IDirect3DRMFaceArray_GetSize(a));
  line("%s: size=%lu refs=%lu", tag, n, refs(a));
  for (i = 0; i <= n && i < 5; ++i) {
    IDirect3DRMFace *e = (void *)0x55;
    HRESULT hr = 0xdead;
    TRY(" element", hr = IDirect3DRMFaceArray_GetElement(a, i, &e));
    if (hr || !e || e == (void *)0x55) { line(" %lu=%08lx null=%d kept=%d", i, hr, !e, e == (void *)0x55); continue; }
    line(" %lu=%08lx is=%d refs=%lu version=%d corners=%d data=%lx color=%08lx", i, hr, e == f ? 1 : e == g ? 2 : 0,
         refs(e), which(e), IDirect3DRMFace_GetVertexCount(e), IDirect3DRMFace_GetAppData(e), IDirect3DRMFace_GetColor(e));
    IDirect3DRMFace_Release(e);
  }
}
static void made_faces(void) {
  IDirect3DRMMeshBuilder *b = builder1(), *c = builder1();
  IDirect3DRMFace *f = (void *)0x55, *g = NULL;
  IDirect3DRMFaceArray *a = (void *)0x55, *again = NULL;
  D3DVECTOR v;
  HRESULT hr;
  hr = IDirect3DRMMeshBuilder_GetFaces(b, &a);
  line("GetFaces of an empty one=%08lx null=%d kept=%d", hr, !a, a == (void *)0x55);
  if (!hr && a) { array_is("empty", a, NULL, NULL); LOG(" left=%lu", IDirect3DRMFaceArray_Release(a)); }
  TRY("null", LOG("CreateFace(null)=%08lx", IDirect3DRMMeshBuilder_CreateFace(b, NULL)));
  TRY("null", LOG("GetFaces(null)=%08lx", IDirect3DRMMeshBuilder_GetFaces(b, NULL)));
  LOG("faces=%d", IDirect3DRMMeshBuilder_GetFaceCount(b));
  hr = IDirect3DRMMeshBuilder_CreateFace(b, &f);
  line("CreateFace=%08lx version=%d", hr, hr ? 0 : which(f));
  LOG(" face=%lu builder=%lu faces=%d root=%lu", refs(f), refs(b), IDirect3DRMMeshBuilder_GetFaceCount(b), refs(rm1));
  LOG("AddFace to it=%08lx to another=%08lx", IDirect3DRMMeshBuilder_AddFace(b, f), IDirect3DRMMeshBuilder_AddFace(c, f));
  corners(f, one, 3);
  LOG(" indices %d %d %d", IDirect3DRMFace_GetVertexIndex(f, 0), IDirect3DRMFace_GetVertexIndex(f, 1), IDirect3DRMFace_GetVertexIndex(f, 2));
  memset(&v, 0, sizeof v);
  hr = IDirect3DRMFace_GetNormal(f, &v);
  line(" normal=%08lx %g %g %g", hr, v.x, v.y, v.z);
  see(b);
  hr = IDirect3DRMMeshBuilder_CreateFace(b, &g);
  line("second=%08lx", hr);
  LOG("indexed=%08lx %08lx %08lx", IDirect3DRMFace_AddVertexAndNormalIndexed(g, 0, 0),
      IDirect3DRMFace_AddVertexAndNormalIndexed(g, 2, 1), IDirect3DRMFace_AddVertexAndNormalIndexed(g, 1, 2));
  LOG("app data=%08lx %08lx", IDirect3DRMFace_SetAppData(f, 0x11), IDirect3DRMFace_SetAppData(g, 0x22));
  IDirect3DRMFace_SetColorRGB(g, 1, 0, 0);
  see(b);
  a = NULL;
  LOG("GetFaces=%08lx builder=%lu face=%lu", IDirect3DRMMeshBuilder_GetFaces(b, &a), refs(b), refs(f));
  if (a) array_is("two", a, f, g);
  LOG("GetFaces again=%08lx face=%lu", IDirect3DRMMeshBuilder_GetFaces(b, &again), refs(f));
  line(" same array %d", a == again);
  if (again) LOG(" left=%lu face=%lu", IDirect3DRMFaceArray_Release(again), refs(f));
  TRY("null element", LOG("GetElement(null)=%08lx", IDirect3DRMFaceArray_GetElement(a, 0, NULL)));
  /* A face that the program has no reference of any more. */
  LOG("faces left=%lu %lu", IDirect3DRMFace_Release(f), IDirect3DRMFace_Release(g));
  array_is("without the program's", a, f, g);
  LOG("array left=%lu", IDirect3DRMFaceArray_Release(a));
  a = NULL;
  LOG("GetFaces=%08lx", IDirect3DRMMeshBuilder_GetFaces(b, &a));
  array_is("handed out anew", a, f, g);
  /* The game's own use: a color for each face through the array. */
  if (!IDirect3DRMFaceArray_GetElement(a, 0, &f)) {
    LOG("SetColor=%08lx", IDirect3DRMFace_SetColor(f, 0xff00ff00));
    IDirect3DRMFace_Release(f);
  }
  see(b);
  /* Another face while the array is there. */
  LOG("third=%08lx size=%lu", IDirect3DRMMeshBuilder_CreateFace(b, &g), IDirect3DRMFaceArray_GetSize(a));
  LOG("without corners faces=%d", IDirect3DRMMeshBuilder_GetFaceCount(b));
  see(b);
  LOG("builder left=%lu", IDirect3DRMMeshBuilder_Release(b));
  array_is("without the builder", a, f, g);
  LOG("array left=%lu", IDirect3DRMFaceArray_Release(a));
  LOG("third corners=%d left=%lu", IDirect3DRMFace_GetVertexCount(g), IDirect3DRMFace_Release(g));
}
static void versions(void) {
  IDirect3DRMMeshBuilder2 *b2 = NULL;
  IDirect3DRMMeshBuilder3 *b3 = fresh();
  IDirect3DRMFaceArray *a = NULL;
  IDirect3DRMFace *f = NULL, *g = NULL;
  IDirect3DRMFace2 *k = NULL, *e = NULL;
  HRESULT hr;
  IDirect3DRM2_CreateMeshBuilder(rm, &b2);
  hr = IDirect3DRMMeshBuilder2_CreateFace(b2, &f);
  line("the second's CreateFace=%08lx version=%d", hr, which(f));
  corners(f, one, 3);
  hr = IDirect3DRMMeshBuilder2_GetFace(b2, 0, &g);
  line("the second's GetFace=%08lx version=%d same=%d refs=%lu", hr, which(g), f == g, refs(g));
  TRY(" null", LOG(" GetFace(null)=%08lx", IDirect3DRMMeshBuilder2_GetFace(b2, 0, NULL)));
  hr = IDirect3DRMMeshBuilder3_CreateFace(b3, &k);
  line("the third's CreateFace=%08lx version=%d", hr, which(k));
  corners((IDirect3DRMFace *)k, one, 3);
  hr = IDirect3DRMMeshBuilder3_GetFace(b3, 0, &e);
  line("the third's GetFace=%08lx version=%d same=%d refs=%lu", hr, which(e), k == e, refs(e));
  e = (void *)0x55;
  hr = IDirect3DRMMeshBuilder3_GetFace(b3, 5, &e);
  line(" past the last=%08lx null=%d kept=%d", hr, !e, e == (void *)0x55);
  hr = IDirect3DRMMeshBuilder3_GetFaces(b3, &a);
  line("the third's GetFaces=%08lx", hr);
  if (!hr && a) {
    array_is("the third's", a, (IDirect3DRMFace *)k, NULL);
    IDirect3DRMFaceArray_Release(a);
  }
  hr = IDirect3DRMMeshBuilder2_GetFaces(b2, &a);
  line("the second's GetFaces=%08lx", hr);
  if (!hr && a) array_is("the second's", a, f, NULL);
}
/* The second version checks nothing past the last face: it says that it
   worked and gives a pointer to something else, after which GetFaces of the
   builder didn't return. So this part is the last one. */
static void past(void) {
  IDirect3DRMMeshBuilder2 *b = NULL;
  IDirect3DRMFace *f = NULL, *g = (void *)0x55;
  HRESULT hr;
  IDirect3DRM2_CreateMeshBuilder(rm, &b);
  IDirect3DRMMeshBuilder2_CreateFace(b, &f);
  corners(f, one, 3);
  hr = IDirect3DRMMeshBuilder2_GetFace(b, 1, &g);
  line("the second's GetFace past the last=%08lx null=%d kept=%d same=%d", hr, !g, g == (void *)0x55, f == g);
}
static void many(void) {
  static D3DVECTOR v[] = {{0, 0, 0}, {0, 2, 0}, {2, 2, 0}, {2, 0, 0}};
  DWORD data[] = {3, 0, 1, 2, 3, 0, 2, 3, 0};
  IDirect3DRMMeshBuilder *b = builder1();
  IDirect3DRMFaceArray *a = (void *)0x55;
  IDirect3DRMFace *f = NULL;
  HRESULT hr;
  IDirect3DRMMeshBuilder_CreateFace(b, &f);
  corners(f, two, 3);
  hr = IDirect3DRMMeshBuilder_AddFaces(b, 4, v, 0, NULL, data, &a);
  line("AddFaces=%08lx null=%d kept=%d faces=%d", hr, !a, a == (void *)0x55, IDirect3DRMMeshBuilder_GetFaceCount(b));
  if (!hr && a && a != (void *)0x55) {
    array_is("the new ones", a, f, NULL);
    LOG("array left=%lu", IDirect3DRMFaceArray_Release(a));
  }
  a = NULL;
  data[0] = 0;
  hr = IDirect3DRMMeshBuilder_AddFaces(b, 4, v, 0, NULL, data, &a);
  line("AddFaces of none=%08lx null=%d", hr, !a);
  if (!hr && a) array_is("none", a, f, NULL);
}
/* Faces of a file, whose builder made no face object for them. */
static void loaded(void) {
  IDirect3DRMMeshBuilder3 *b = fresh();
  IDirect3DRMFaceArray *a = NULL;
  DWORD size = as_text(cases[0].text, file);
  LOG("Load=%08lx faces=%d", load(b, size, D3DRMLOAD_FIRST), IDirect3DRMMeshBuilder3_GetFaceCount(b));
  LOG("GetFaces=%08lx", IDirect3DRMMeshBuilder3_GetFaces(b, &a));
  if (a) array_is("loaded", a, NULL, NULL);
  LOG("Empty=%08lx", IDirect3DRMMeshBuilder3_Empty(b, 0));
  if (a) array_is("emptied", a, NULL, NULL);
}
static void __cdecl going(IDirect3DRMObject *o, void *arg) {
  line("  face %ld goes, corners=%d", (DWORD)arg, IDirect3DRMFace_GetVertexCount((IDirect3DRMFace *)o));
}
static void ends(void) {
  IDirect3DRMMeshBuilder *b = builder1();
  IDirect3DRMFace *f = NULL;
  IDirect3DRMFaceArray *a = NULL;
  IDirect3DRMMeshBuilder_CreateFace(b, &f);
  corners(f, one, 3);
  LOG("callback=%08lx", IDirect3DRMFace_AddDestroyCallback(f, going, (void *)1));
  IDirect3DRMFace_SetAppData(f, 7);
  LOG("left=%lu", IDirect3DRMFace_Release(f));
  LOG("GetFaces=%08lx", IDirect3DRMMeshBuilder_GetFaces(b, &a));
  array_is("after its release", a, f, NULL);
  LOG("array left=%lu", IDirect3DRMFaceArray_Release(a));
  LOG("builder left=%lu", IDirect3DRMMeshBuilder_Release(b));
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\FACELIST.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# made"); TRY("made", made_faces());
    line("# versions"); TRY("versions", versions());
    line("# many"); TRY("many", many());
    line("# loaded"); TRY("loaded", loaded());
    line("# ends"); TRY("ends", ends());
    line("# past the last"); TRY("past the last", past());
  }
  line("done");
  ExitProcess(0);
}
