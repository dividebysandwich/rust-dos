/* Retained Mode faces on Windows 98 SE: a face by itself, what AddFace
   puts into a mesh builder, and what the face has to do with the builder
   after that. On top of builder.c. */
#define BUILDER_PART
#include "builder.c"

static IDirect3DRM *first_root;

static IDirect3DRMFace *new_face(void) {
  IDirect3DRMFace *f = NULL;
  HRESULT hr = IDirect3DRM_CreateFace(first_root, &f);
  if (hr || !f) line("CreateFace=%08lx %d", hr, !!f);
  return f;
}
static void tell(const char *tag, IDirect3DRMFace *f) {
  int n = -1, i;
  D3DVECTOR v, w;
  IDirect3DRMTexture *t = NULL;
  IDirect3DRMMaterial *m = NULL;
  int wu = -1, wv = -1;
  HRESULT a = 0xdead, b = 0xdead, c = 0xdead, d = 0xdead;
  line("%s:", tag);
  TRY(" count", n = IDirect3DRMFace_GetVertexCount(f));
  TRY(" refs", line(" corners=%d refs=%lu", n, refs(f)));
  TRY(" color", LOG(" color=%08lx", IDirect3DRMFace_GetColor(f)));
  TRY(" texture", a = IDirect3DRMFace_GetTexture(f, &t));
  TRY(" material", b = f->lpVtbl->GetMaterial(f, &m));
  TRY(" topology", c = IDirect3DRMFace_GetTextureTopology(f, &wu, &wv));
  memset(&v, 0, sizeof v);
  TRY(" normal", d = IDirect3DRMFace_GetNormal(f, &v));
  line(" texture=%08lx %d material=%08lx %d topology=%08lx %d %d normal=%08lx %g %g %g", a, !!t, b, !!m, c, wu, wv, d,
       v.x, v.y, v.z);
  if (t) IDirect3DRMTexture_Release(t);
  if (m) IDirect3DRMMaterial_Release(m);
  for (i = 0; i <= n && i < 6; ++i) {
    float tu = -9, tv = -9;
    int vi = -9, ti = -9;
    memset(&v, 0, sizeof v); memset(&w, 0, sizeof w);
    a = b = 0xdead;
    TRY("  vertex", a = IDirect3DRMFace_GetVertex(f, i, &v, &w));
    TRY("  coordinates", b = IDirect3DRMFace_GetTextureCoordinates(f, i, &tu, &tv));
    TRY("  index", vi = IDirect3DRMFace_GetVertexIndex(f, i));
    TRY("  coordinate index", ti = IDirect3DRMFace_GetTextureCoordinateIndex(f, i));
    line("  %d=%08lx %g %g %g n %g %g %g t=%08lx %g %g index %d %d", i, a, v.x, v.y, v.z, w.x, w.y, w.z, b, tu, tv, vi, ti);
  }
}
static void lists(const char *tag, IDirect3DRMFace *f) {
  static D3DVECTOR v[8], n[8];
  DWORD count = 8;
  HRESULT hr = 0xdead;
  TRY(" list", hr = IDirect3DRMFace_GetVertices(f, &count, v, n));
  line("%s: GetVertices=%08lx %lu", tag, hr, count);
  if (!hr) { floats(" v", (float *)v, count, 3); floats(" n", (float *)n, count, 3); }
  count = 8;
  TRY(" count alone", hr = IDirect3DRMFace_GetVertices(f, &count, NULL, NULL));
  line(" without lists=%08lx %lu", hr, count);
  count = 1;
  TRY(" short", hr = IDirect3DRMFace_GetVertices(f, &count, v, n));
  line(" for 1=%08lx %lu", hr, count);
}
static void corners(IDirect3DRMFace *f, const float *at, int n) {
  int i;
  for (i = 0; i < n; ++i) {
    HRESULT hr = IDirect3DRMFace_AddVertex(f, at[3 * i], at[3 * i + 1], at[3 * i + 2]);
    if (hr) line(" AddVertex %d=%08lx", i, hr);
  }
}
static const float one[] = {0, 0, 0, 0, 2, 0, 2, 2, 0}, two[] = {0, 0, 0, 2, 2, 0, 2, 0, 0},
  up[] = {0, 0, 0, 2, 2, 0, 2, 0, 2}, four[] = {0, 0, 1, 0, 2, 1, 2, 2, 1, 2, 0, 1};

static void alone(void) {
  IDirect3DRMFace *f;
  IDirect3DRMFace2 *f2 = NULL;
  IDirect3DRMVisual *u = NULL;
  IDirect3DRMObject *o = NULL;
  IUnknown *k = NULL;
  char name[20];
  DWORD n = sizeof name;
  TRY("null", LOG("CreateFace(null)=%08lx", IDirect3DRM_CreateFace(first_root, NULL)));
  f = new_face();
  if (!f) return;
  LOG("class=%08lx", IDirect3DRMFace_GetClassName(f, &n, name));
  line(" %lu %s", n, name);
  LOG("app data %lx, Face2=%08lx", IDirect3DRMFace_GetAppData(f), IDirect3DRMFace_QueryInterface(f, &IID_IDirect3DRMFace2, (void **)&f2));
  LOG("Visual=%08lx Object=%08lx Unknown=%08lx", IDirect3DRMFace_QueryInterface(f, &IID_IDirect3DRMVisual, (void **)&u),
      IDirect3DRMFace_QueryInterface(f, &IID_IDirect3DRMObject, (void **)&o),
      IDirect3DRMFace_QueryInterface(f, &IID_IUnknown, (void **)&k));
  line(" same: Face2 %d Object %d Unknown %d refs=%lu", (void *)f2 == (void *)f, (void *)o == (void *)f, (void *)k == (void *)f, refs(f));
  if (f2) IDirect3DRMFace2_Release(f2);
  if (u) IDirect3DRMVisual_Release(u);
  if (o) IDirect3DRMObject_Release(o);
  if (k) IUnknown_Release(k);
  tell("new", f);
  lists("new", f);
  TRY("indexed", LOG("AddVertexAndNormalIndexed=%08lx", IDirect3DRMFace_AddVertexAndNormalIndexed(f, 0, 0)));
  TRY("coordinates", LOG("SetTextureCoordinates without corners=%08lx", IDirect3DRMFace_SetTextureCoordinates(f, 0, .5f, .25f)));
  corners(f, one, 1); tell("1 corner", f);
  corners(f, one + 3, 1); tell("2 corners", f);
  corners(f, one + 6, 1); tell("3 corners", f);
  LOG("SetTextureCoordinates=%08lx %08lx %08lx", IDirect3DRMFace_SetTextureCoordinates(f, 1, .5f, .25f),
      IDirect3DRMFace_SetTextureCoordinates(f, 3, .5f, .75f), IDirect3DRMFace_SetTextureCoordinates(f, -1, .5f, .75f));
  LOG("SetColorRGB=%08lx", IDirect3DRMFace_SetColorRGB(f, .25f, .5f, 1.5f));
  LOG(" color=%08lx", IDirect3DRMFace_GetColor(f));
  LOG("SetColor=%08lx", IDirect3DRMFace_SetColor(f, 0x40204080));
  LOG("SetTextureTopology=%08lx", IDirect3DRMFace_SetTextureTopology(f, 1, 5));
  tell("set", f);
  lists("set", f);
  LOG("GetVertex without a normal=%08lx", IDirect3DRMFace_GetVertex(f, 0, (D3DVECTOR *)name, NULL));
  LOG("left=%lu", IDirect3DRMFace_Release(f));
}
static void textured(void) {
  IDirect3DRMTexture *t = NULL;
  IDirect3DRMMaterial *m = NULL;
  IDirect3DRMMeshBuilder3 *b = fresh();
  IDirect3DRMFace *f = new_face();
  static BYTE bits8[64];
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = bits8;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  LOG("texture=%08lx", IDirect3DRM_CreateTexture(first_root, &image, &t));
  IDirect3DRM_CreateMaterial(first_root, 5, &m);
  LOG("SetTexture=%08lx refs=%lu", IDirect3DRMFace_SetTexture(f, t), refs(t));
  LOG("again=%08lx refs=%lu", IDirect3DRMFace_SetTexture(f, t), refs(t));
  LOG("none=%08lx refs=%lu", IDirect3DRMFace_SetTexture(f, NULL), refs(t));
  TRY("a mesh", LOG("of another kind=%08lx", IDirect3DRMFace_SetTexture(f, (IDirect3DRMTexture *)b)));
  LOG("SetTexture=%08lx refs=%lu", IDirect3DRMFace_SetTexture(f, t), refs(t));
  LOG("SetMaterial=%08lx refs=%lu", IDirect3DRMFace_SetMaterial(f, m), refs(m));
  corners(f, one, 3);
  IDirect3DRMFace_SetTextureCoordinates(f, 0, 0, 1);
  IDirect3DRMFace_SetTextureCoordinates(f, 1, .5f, .25f);
  IDirect3DRMFace_SetTextureTopology(f, 1, 0);
  IDirect3DRMFace_SetColorRGB(f, 1, .5f, 0);
  tell("with a texture", f);
  LOG("AddFace=%08lx texture=%lu material=%lu face=%lu", IDirect3DRMMeshBuilder3_AddFace(b, (IDirect3DRMFace2 *)f), refs(t), refs(m), refs(f));
  tell("added", f);
  inside(b); mesh_of(b);
  LOG("texture=%lu", refs(t));
  LOG("face left=%lu", IDirect3DRMFace_Release(f));
  LOG("texture=%lu material=%lu", refs(t), refs(m));
  inside(b);
  LOG("builder left=%lu", IDirect3DRMMeshBuilder3_Release(b));
  LOG("texture=%lu material=%lu", refs(t), refs(m));
  IDirect3DRMMaterial_Release(m);
  IDirect3DRMTexture_Release(t);
}
#define ADD_FACE(b, f) IDirect3DRMMeshBuilder_AddFace(b, f)
static void added(void) {
  IDirect3DRMMeshBuilder *b = NULL, *o = NULL;
  IDirect3DRMMeshBuilder3 *b3 = NULL, *o3 = NULL;
  IDirect3DRMFace *f = new_face(), *g = new_face(), *h = new_face(), *q = new_face(), *e = new_face();
  IDirect3DRM_CreateMeshBuilder(first_root, &b);
  IDirect3DRM_CreateMeshBuilder(first_root, &o);
  IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
  IDirect3DRMMeshBuilder_QueryInterface(o, &IID_IDirect3DRMMeshBuilder3, (void **)&o3);
  TRY("null", LOG("AddFace(null)=%08lx", ADD_FACE(b, NULL)));
  TRY("another kind", LOG("AddFace(builder)=%08lx", ADD_FACE(b, (IDirect3DRMFace *)o)));
  LOG("without corners=%08lx", ADD_FACE(o, e)); inside(o3);
  corners(e, one, 2);
  tell("two corners in there", e); inside(o3); mesh_of(o3);
  corners(e, one + 6, 1);
  tell("and a third", e); inside(o3); mesh_of(o3);
  corners(f, one, 3); IDirect3DRMFace_SetColorRGB(f, 1, 0, 0);
  corners(g, two, 3); IDirect3DRMFace_SetColorRGB(g, 0, 1, 0);
  corners(h, up, 3); IDirect3DRMFace_SetColorRGB(h, 1, 0, 0);
  corners(q, four, 4); IDirect3DRMFace_SetColorRGB(q, 0, 0, 1);
  LOG("first=%08lx", ADD_FACE(b, f)); inside(b3);
  LOG("beside it=%08lx", ADD_FACE(b, g)); inside(b3);
  LOG("across=%08lx", ADD_FACE(b, h)); inside(b3);
  LOG("four corners=%08lx", ADD_FACE(b, q)); inside(b3);
  mesh_of(b3);
  tell("the first", f); tell("across", h);
  lists("across", h);
  LOG("once more=%08lx", ADD_FACE(b, f)); inside(b3);
  LOG("into another builder=%08lx", ADD_FACE(o, f)); inside(b3); inside(o3);
  LOG("refs=%lu", refs(f));
  line("changes after AddFace");
  LOG(" SetColor=%08lx", IDirect3DRMFace_SetColor(g, 0xff123456));
  LOG(" SetTextureCoordinates=%08lx", IDirect3DRMFace_SetTextureCoordinates(g, 1, .5f, .25f));
  TRY(" AddVertex", LOG(" AddVertex=%08lx", IDirect3DRMFace_AddVertex(g, 5, 5, 5)));
  TRY(" indexed", LOG(" AddVertexAndNormalIndexed=%08lx", IDirect3DRMFace_AddVertexAndNormalIndexed(g, 0, 0)));
  TRY(" indexed", LOG(" and past the end=%08lx", IDirect3DRMFace_AddVertexAndNormalIndexed(g, 90, 90)));
  tell("changed", g); inside(b3); mesh_of(b3);
  LOG("GenerateNormals=%08lx", IDirect3DRMMeshBuilder_GenerateNormals(b)); inside(b3);
  LOG("builder's SetColor=%08lx", IDirect3DRMMeshBuilder_SetColor(b, 0xff0000aa));
  LOG(" the face's=%08lx", IDirect3DRMFace_GetColor(f));
  b->lpVtbl->Translate(b, 1, 0, 0);
  tell("the builder moved", f);
  IDirect3DRMMeshBuilder3_Release(b3); IDirect3DRMMeshBuilder3_Release(o3);
  LOG("builder left=%lu", IDirect3DRMMeshBuilder_Release(b));
  TRY("after the builder", tell("after the builder", g));
  LOG("left=%lu %lu %lu %lu", IDirect3DRMFace_Release(f), IDirect3DRMFace_Release(g), IDirect3DRMFace_Release(h),
      IDirect3DRMFace_Release(q));
}
/* As adidas Power Soccer 98 makes its models: a face by itself, let go
   after AddFace, with points that others have too, and drawn. */
static void drawn(void) {
  IDirect3DRMMeshBuilder *b = NULL;
  IDirect3DRMMeshBuilder3 *b3 = NULL;
  static const float left[] = {-1, -1, 0, -1, 1, 0, 1, 1, 0}, right[] = {-1, -1, 0, 1, 1, 0, 1, -1, 0},
    side[] = {1, 1, 0, 3, 1, 1, 1, -1, 0};
  const float *const all[] = {left, right, side};
  int i;
  IDirect3DRM_CreateMeshBuilder(first_root, &b);
  IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFace *f = new_face();
    corners(f, all[i], 3);
    IDirect3DRMFace_SetColorRGB(f, i == 0, i == 1, 1);
    LOG("AddFace=%08lx", ADD_FACE(b, f));
    LOG(" left=%lu", IDirect3DRMFace_Release(f));
  }
  inside(b3); mesh_of(b3);
  light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, scene);
  place(body, 0, 0, 4, 1, 0);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
  frame("three faces");
  IDirect3DRMMeshBuilder_SetQuality(b, D3DRMRENDER_FLAT);
  frame("flat");
  IDirect3DRMMeshBuilder_SetQuality(b, D3DRMRENDER_UNLITFLAT);
  frame("without light");
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
  IDirect3DRMMeshBuilder3_Release(b3);
  LOG("left=%lu", IDirect3DRMMeshBuilder_Release(b));
}
/* A bent face, faces of an emptied builder, and what the builders and
   faces of each version of the interface start with. */
static void rest(void) {
  static const float bent[] = {0, 0, 0, 0, 2, 0, 2, 2, 0, 2, 0, 2, 0, -2, 3};
  IDirect3DRMFace *f = new_face(), *g = new_face();
  IDirect3DRMFace2 *f3 = NULL;
  IDirect3DRMMeshBuilder *b1 = NULL;
  IDirect3DRMMeshBuilder2 *b2 = NULL;
  IDirect3DRMMeshBuilder3 *b = fresh();
  IUnknown *u = NULL;
  corners(f, bent, 3); tell("three corners", f);
  corners(f, bent + 9, 1); tell("a bent fourth", f);
  corners(f, bent + 12, 1); tell("and a fifth", f);
  corners(g, one, 3);
  IDirect3DRMFace_SetColorRGB(g, 1, 0, 0);
  LOG("AddFace=%08lx", IDirect3DRMMeshBuilder3_AddFace(b, (IDirect3DRMFace2 *)g));
  LOG("Empty=%08lx", IDirect3DRMMeshBuilder3_Empty(b, 0));
  inside(b);
  TRY("its builder was emptied", tell("its builder was emptied", g));
  TRY("again", LOG("AddFace again=%08lx", IDirect3DRMMeshBuilder3_AddFace(b, (IDirect3DRMFace2 *)g)));
  inside(b);
  IDirect3DRM_CreateMeshBuilder(first_root, &b1);
  IDirect3DRM2_CreateMeshBuilder(rm, &b2);
  LOG("perspective: the first version's %ld, the second's %ld, the third's %ld", IDirect3DRMMeshBuilder_GetPerspective(b1),
      IDirect3DRMMeshBuilder2_GetPerspective(b2), IDirect3DRMMeshBuilder3_GetPerspective(b));
  LOG("the third's CreateFace=%08lx", IDirect3DRM3_CreateFace(rm3, &f3));
  if (f3) {
    void *as1 = NULL, *as2 = NULL;
    IDirect3DRMFace2_QueryInterface(f3, &IID_IDirect3DRMFace, &as1);
    IDirect3DRMFace2_QueryInterface(f3, &IID_IDirect3DRMFace2, &as2);
    line(" is Face %d, is Face2 %d", as1 == f3, as2 == f3);
  }
  LOG("the second's CreateFace=%08lx", IDirect3DRM2_CreateFace(rm, (IDirect3DRMFace **)&u));
  if (u) {
    void *as1 = NULL, *as2 = NULL;
    IUnknown_QueryInterface(u, &IID_IDirect3DRMFace, &as1);
    IUnknown_QueryInterface(u, &IID_IDirect3DRMFace2, &as2);
    line(" is Face %d, is Face2 %d", as1 == u, as2 == u);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\FACES.TXT");
  if (roots()) return 1;
  IDirect3DRM2_QueryInterface(rm, &IID_IDirect3DRM, (void **)&first_root);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# alone"); TRY("alone", alone());
    line("# added"); TRY("added", added());
    line("# textured"); TRY("textured", textured());
    line("# drawn"); TRY("drawn", drawn());
    line("# rest"); TRY("rest", rest());
  }
  line("done");
  ExitProcess(0);
}
