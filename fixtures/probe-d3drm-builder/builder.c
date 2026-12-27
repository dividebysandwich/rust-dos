/* Retained Mode mesh builders on Windows 98 SE: .x files from memory and
   from the disk, what the builder holds of them, and the mesh it makes.
   The screen, the scene and the samples of the back buffer are
   ../probe-d3drm-render/render.c's. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain
#include <stdlib.h>
#include "../probe-d3drm-places/common.h"
#include "xfile.h"

static BYTE file[8192];

/* What the callback for a file's textures gives back. */
static IDirect3DRMTexture3 *give;
static HRESULT answer;
static int asked;
static HRESULT __cdecl picture(char *name, void *arg, IDirect3DRMTexture3 **t) {
  ++asked;
  line(" texture %s arg=%lx out=%d", name, (DWORD)arg, t && *t);
  /* It holds what was on the stack, and Windows uses that after a success. */
  *t = give;
  if (give) IDirect3DRMTexture3_AddRef(give);
  return answer;
}
static IDirect3DRMMeshBuilder3 *fresh(void) {
  IDirect3DRMMeshBuilder3 *b = NULL;
  HRESULT hr = IDirect3DRM3_CreateMeshBuilder(rm3, &b);
  if (hr) line("create=%08lx", hr);
  return b;
}
static HRESULT load(IDirect3DRMMeshBuilder3 *b, DWORD size, DWORD how) {
  D3DRMLOADMEMORY m = {file, size};
  return IDirect3DRMMeshBuilder3_Load(b, &m, NULL, D3DRMLOAD_FROMMEMORY | how, picture, (void *)0x77);
}
static void made(IDirect3DRMMesh *m) {
  unsigned g, n = IDirect3DRMMesh_GetGroupCount(m);
  line(" groups=%u refs=%lu", n, refs(m));
  for (g = 0; g < n && g < 6; ++g) {
    unsigned v = 0, f = 0, per = 0, data[40], i;
    DWORD size = 40;
    D3DRMVERTEX w[16];
    IDirect3DRMTexture *t = NULL;
    IDirect3DRMMaterial *k = NULL;
    HRESULT hr = IDirect3DRMMesh_GetGroup(m, g, &v, &f, &per, &size, data);
    fprintf(out, " group %u=%08lx v=%u f=%u per=%u size=%lu:", g, hr, v, f, per, size);
    if (!hr) for (i = 0; i < size && i < 40; ++i) fprintf(out, " %u", data[i]);
    fputc('\n', out);
    IDirect3DRMMesh_GetGroupTexture(m, g, &t);
    IDirect3DRMMesh_GetGroupMaterial(m, g, &k);
    LOG("  color=%08lx mapping=%lx quality=%lx texture=%d material=%d", IDirect3DRMMesh_GetGroupColor(m, g),
        IDirect3DRMMesh_GetGroupMapping(m, g), IDirect3DRMMesh_GetGroupQuality(m, g), !!t, !!k);
    if (k) {
      float p = IDirect3DRMMaterial_GetPower(k), s[3] = {0}, e[3] = {0};
      IDirect3DRMMaterial_GetSpecular(k, s, s + 1, s + 2);
      IDirect3DRMMaterial_GetEmissive(k, e, e + 1, e + 2);
      line("  power=%g specular=%g %g %g emissive=%g %g %g", p, s[0], s[1], s[2], e[0], e[1], e[2]);
      IDirect3DRMMaterial_Release(k);
    }
    if (t) IDirect3DRMTexture_Release(t);
    if (v > 16) v = 16;
    if (IDirect3DRMMesh_GetVertices(m, g, 0, v, w)) continue;
    for (i = 0; i < v; ++i)
      line("  %u at %g %g %g n %08lx %08lx %08lx t %g %g c %08lx", i, w[i].position.x, w[i].position.y, w[i].position.z,
           bits(w[i].normal.x), bits(w[i].normal.y), bits(w[i].normal.z), w[i].tu, w[i].tv, w[i].color);
  }
}
static void mesh_of(IDirect3DRMMeshBuilder3 *b) {
  IDirect3DRMMesh *m = NULL;
  HRESULT hr = IDirect3DRMMeshBuilder3_CreateMesh(b, &m);
  line(" mesh=%08lx null=%d", hr, !m);
  if (!hr && m) { made(m); IDirect3DRMMesh_Release(m); }
}
static void inside(IDirect3DRMMeshBuilder3 *b) {
  DWORD v = 0, n = 0, f = 0, i;
  static D3DVECTOR vs[64], ns[64];
  static DWORD fs[256];
  D3DRMBOX box;
  HRESULT hr;
  LOG(" vertices=%d normals=%d faces=%d quality=%lx perspective=%ld source=%ld",
      IDirect3DRMMeshBuilder3_GetVertexCount(b), IDirect3DRMMeshBuilder3_GetNormalCount(b),
      IDirect3DRMMeshBuilder3_GetFaceCount(b), IDirect3DRMMeshBuilder3_GetQuality(b),
      IDirect3DRMMeshBuilder3_GetPerspective(b), IDirect3DRMMeshBuilder3_GetColorSource(b));
  hr = IDirect3DRMMeshBuilder3_GetGeometry(b, &v, NULL, &n, NULL, &f, NULL);
  line(" geometry=%08lx v=%lu n=%lu f=%lu", hr, v, n, f);
  if (!hr && v <= 64 && n <= 64 && f <= 256) {
    IDirect3DRMMeshBuilder3_GetGeometry(b, &v, vs, &n, ns, &f, fs);
    floats(" v", (float *)vs, v, 3);
    floats(" n", (float *)ns, n, 3);
    fprintf(out, " f");
    for (i = 0; i < f; ++i) fprintf(out, " %lu", fs[i]);
    fputc('\n', out);
  }
  for (i = 0; i < v && i < 8; ++i) {
    float tu = 0, tv = 0;
    IDirect3DRMMeshBuilder3_GetTextureCoordinates(b, i, &tu, &tv);
    fprintf(out, " t%lu %g %g c %08lx;", i, tu, tv, IDirect3DRMMeshBuilder3_GetVertexColor(b, i));
  }
  fputc('\n', out);
  memset(&box, 0, sizeof box);
  hr = IDirect3DRMMeshBuilder3_GetBox(b, &box);
  line(" box=%08lx %g %g %g to %g %g %g", hr, box.min.x, box.min.y, box.min.z, box.max.x, box.max.y, box.max.z);
}
static void files(void) {
  int i, k;
  for (i = 0; i < CASES; ++i)
    for (k = 0; k < 2; ++k) {
      IDirect3DRMMeshBuilder3 *b = fresh();
      DWORD size = k ? as_text(cases[i].text, file) : as_binary(cases[i].text, file);
      HRESULT hr = 0xdead;
      TRY("load", hr = load(b, size, 0));
      line("%s, %s=%08lx", cases[i].name, k ? "text" : "binary", hr);
      TRY("inside", inside(b));
      TRY("mesh", mesh_of(b));
      IDirect3DRMMeshBuilder3_Release(b);
    }
}
static void damaged(void) {
  static const DWORD how[] = {D3DRMLOAD_FIRST, D3DRMLOAD_BYPOSITION, D3DRMLOAD_BYNAME, D3DRMLOAD_ASYNCHRONOUS};
  IDirect3DRMMeshBuilder3 *b;
  DWORD size = as_binary(cases[0].text, file), at, i;
  HRESULT hr;
  FILE *f;
  for (at = 0; at < size; at += at < 16 ? 4 : 23) {
    b = fresh();
    TRY("cut", LOG("cut at %lu=%08lx vertices=%d faces=%d", at, load(b, at, 0),
        IDirect3DRMMeshBuilder3_GetVertexCount(b), IDirect3DRMMeshBuilder3_GetFaceCount(b)));
    IDirect3DRMMeshBuilder3_Release(b);
  }
  for (i = 0; i < 6; ++i) {
    static const char *const head[] = {"xof 0303bin 0064", "xof 0303bzip0032", "xof 0302txt 0032", "xof 0909bin 0032",
                                       "abc 0303bin 0032", "xof 0303com 0032"};
    b = fresh();
    memcpy(file, head[i], 16);
    TRY("head", LOG("head %lu=%08lx vertices=%d", i, load(b, size, 0), IDirect3DRMMeshBuilder3_GetVertexCount(b)));
    IDirect3DRMMeshBuilder3_Release(b);
  }
  as_binary(cases[0].text, file);
  for (i = 0; i < 4; ++i) {
    b = fresh();
    TRY("how", LOG("how %lx=%08lx vertices=%d", how[i], load(b, size, how[i]), IDirect3DRMMeshBuilder3_GetVertexCount(b)));
    IDirect3DRMMeshBuilder3_Release(b);
  }
  /* Twice into one builder, then from the disk. */
  b = fresh();
  LOG("twice=%08lx %08lx", load(b, size, 0), load(b, size, 0));
  inside(b);
  IDirect3DRMMeshBuilder3_Release(b);
  f = fopen("C:\\ONE.X", "wb");
  fwrite(file, 1, size, f);
  fclose(f);
  for (i = 0; i < 4; ++i) {
    static char *const name[] = {"C:\\ONE.X", "ONE.X", "C:\\NONE.X", ""};
    if (i == 1) SetCurrentDirectoryA("C:\\");
    b = fresh();
    asked = 0;
    hr = 0xdead;
    TRY("file", hr = IDirect3DRMMeshBuilder3_Load(b, name[i], NULL, D3DRMLOAD_FROMFILE, picture, NULL));
    line("file %s=%08lx vertices=%d asked=%d", name[i], hr, IDirect3DRMMeshBuilder3_GetVertexCount(b), asked);
    IDirect3DRMMeshBuilder3_Release(b);
  }
  b = fresh();
  TRY("null file", LOG("null file=%08lx", IDirect3DRMMeshBuilder3_Load(b, NULL, NULL, D3DRMLOAD_FROMFILE, NULL, NULL)));
  TRY("no callback", LOG("no callback=%08lx",
      IDirect3DRMMeshBuilder3_Load(b, "C:\\ONE.X", NULL, D3DRMLOAD_FROMFILE, NULL, NULL)));
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
}
static void with_texture(void) {
  DWORD size = as_binary(cases[0].text, file);
  IDirect3DRMMeshBuilder3 *b;
  IDirect3DRMMesh *m = NULL;
  int i;
  for (i = 0; i < 64; ++i) tex[i] = i & 1;
  pal[1].red = 255;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  LOG("texture=%08lx refs=%lu", IDirect3DRM3_CreateTexture(rm3, &image, &give), refs(give));
  b = fresh();
  LOG("load=%08lx refs=%lu", load(b, size, 0), refs(give));
  LOG("mesh=%08lx refs=%lu", IDirect3DRMMeshBuilder3_CreateMesh(b, &m), refs(give));
  if (m) made(m);
  LOG("builder left=%lu refs=%lu", IDirect3DRMMeshBuilder3_Release(b), refs(give));
  if (m) LOG("mesh left=%lu refs=%lu", IDirect3DRMMesh_Release(m), refs(give));
  answer = 0x80004005;
  b = fresh();
  LOG("the callback fails=%08lx refs=%lu", load(b, size, 0), refs(give));
  inside(b);
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  answer = 0;
  /* Changed with what a game passes, and with a rectangle. */
  {
    static const DWORD flags[] = {0xc0, 0x40, 0x80, 0, 0x100};
    RECT r = {0, 0, 4, 4};
    for (i = 0; i < 5; ++i)
      LOG("changed %lx=%08lx with a part=%08lx", flags[i], IDirect3DRMTexture3_Changed(give, flags[i], 0, NULL),
          IDirect3DRMTexture3_Changed(give, flags[i], 1, &r));
    TRY("no part", LOG("one part, null=%08lx", IDirect3DRMTexture3_Changed(give, 0xc0, 1, NULL)));
  }
  IDirect3DRMTexture3_Release(give);
  give = NULL;
}
static void settings(void) {
  static const DWORD q[] = {0x40, 0xc1, 0x88, 0x1ff};
  static const GUID *const id[] = {&IID_IDirect3DRMVisual, &IID_IDirect3DRMMesh, &IID_IDirect3DRMObject,
                                   &IID_IDirect3DRMObject2, &IID_IUnknown, &IID_IDirect3DRMFrame};
  IDirect3DRMMeshBuilder3 *b = fresh(), *c;
  IDirect3DRMMeshBuilder *b1 = NULL;
  IDirect3DRMMeshBuilder2 *b2 = NULL;
  DWORD size = as_binary(cases[0].text, file), n = 32, i;
  char s[32] = "";
  line("new builder");
  inside(b);
  mesh_of(b);
  i = refs(rm1);
  c = fresh();
  LOG("root=%lu with one more=%lu builder=%lu", i, refs(rm1), refs(c));
  IDirect3DRMMeshBuilder3_Release(c);
  LOG("first=%08lx second=%08lx", IDirect3DRMMeshBuilder3_QueryInterface(b, &IID_IDirect3DRMMeshBuilder, (void **)&b1),
      IDirect3DRMMeshBuilder3_QueryInterface(b, &IID_IDirect3DRMMeshBuilder2, (void **)&b2));
  line("one=%d two=%d alike=%d refs=%lu", (void *)b1 == (void *)b, (void *)b2 == (void *)b, (void *)b1 == (void *)b2, refs(b));
  for (i = 0; i < 6; ++i) {
    void *p = (void *)1;
    HRESULT hr = IDirect3DRMMeshBuilder3_QueryInterface(b, id[i], &p);
    line("query %lu=%08lx is one=%d is two=%d is three=%d out=%d", i, hr, p == (void *)b1, p == (void *)b2, p == (void *)b,
         p == (void *)1 ? 1 : p ? 2 : 0);
    if (!hr) IUnknown_Release(U(p));
  }
  {
    HRESULT hr = IDirect3DRMMeshBuilder3_GetClassName(b, &n, s);
    line("class=%08lx %s %lu", hr, s, n);
  }
  LOG("load=%08lx", load(b, size, 0));
  for (i = 0; i < 4; ++i) {
    LOG("quality %lx=%08lx get=%lx", q[i], IDirect3DRMMeshBuilder3_SetQuality(b, q[i]), IDirect3DRMMeshBuilder3_GetQuality(b));
    LOG("perspective %lu=%08lx get=%lx", i, IDirect3DRMMeshBuilder3_SetPerspective(b, i), IDirect3DRMMeshBuilder3_GetPerspective(b));
    mesh_of(b);
  }
  LOG("load again=%08lx", load(b, size, 0));
  inside(b);
  line("scale=%08lx", IDirect3DRMMeshBuilder3_Scale(b, 2, 3, 4));
  line("translate=%08lx", b->lpVtbl->Translate(b, 10, 20, 30));
  inside(b);
  line("color=%08lx", IDirect3DRMMeshBuilder3_SetColorRGB(b, .5f, .25f, 1));
  line("topology=%08lx", IDirect3DRMMeshBuilder3_SetTextureTopology(b, TRUE, FALSE));
  mesh_of(b);
  for (i = 0; i < 4; ++i) {
    LOG("source %lu=%08lx get=%ld", i, b->lpVtbl->SetColorSource(b, i), IDirect3DRMMeshBuilder3_GetColorSource(b));
    LOG("vertex color=%08lx", IDirect3DRMMeshBuilder3_SetVertexColor(b, 1, 0x80112233));
    mesh_of(b);
  }
  if (b1) IDirect3DRMMeshBuilder_Release(b1);
  if (b2) IDirect3DRMMeshBuilder2_Release(b2);
  LOG("left=%lu", IDirect3DRMMeshBuilder3_Release(b));
  b = fresh();
  TRY("mesh to null", LOG("mesh to null=%08lx", IDirect3DRMMeshBuilder3_CreateMesh(b, NULL)));
  TRY("builder to null", LOG("builder to null=%08lx", IDirect3DRM3_CreateMeshBuilder(rm3, NULL)));
}
/* A builder that the program fills itself, and generated normals. */
static void by_hand(void) {
  static D3DVECTOR at[] = {{{0}, {0}, {0}}, {{0}, {2}, {0}}, {{2}, {0}, {0}}, {{0}, {0}, {4}}};
  static D3DVECTOR up[] = {{{0}, {0}, {-1}}, {{1}, {0}, {0}}};
  static DWORD plain[] = {3, 0, 1, 2, 3, 1, 0, 3, 0}, with[] = {3, 0, 0, 1, 0, 2, 0, 3, 1, 1, 0, 1, 3, 1, 0},
               bad[] = {3, 0, 1, 9, 0};
  IDirect3DRMMeshBuilder3 *b = fresh(), *c = fresh();
  IDirect3DRMMesh *m = NULL;
  IDirect3DRMFaceArray *a = (void *)1;
  DWORD i;
  LOG("faces=%08lx", IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL));
  inside(b);
  mesh_of(b);
#ifdef BUILTIN
  a = NULL;
  LOG("faces with normals=%08lx null=%d", IDirect3DRMMeshBuilder3_AddFaces(c, 4, at, 2, up, with, NULL), !a);
#else
  LOG("faces with normals=%08lx null=%d", IDirect3DRMMeshBuilder3_AddFaces(c, 4, at, 2, up, with, &a), !a);
#endif
  if (a && a != (void *)1) {
    LOG("array=%lu", IDirect3DRMFaceArray_GetSize(a));
    IDirect3DRMFaceArray_Release(a);
  }
  inside(c);
  mesh_of(c);
  LOG("mesh=%08lx", IDirect3DRMMeshBuilder3_CreateMesh(c, &m));
  LOG("add a mesh=%08lx", IDirect3DRMMeshBuilder3_AddMesh(b, m));
  inside(b);
  mesh_of(b);
  LOG("add a builder=%08lx", c->lpVtbl->AddMeshBuilder(c, b, 0));
  inside(c);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  LOG("faces=%08lx", IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL));
  for (i = 0; i < 5; ++i) {
    static const float angle[] = {0, .5f, 1.5f, 1.6f, 3.2f};
    HRESULT hr = IDirect3DRMMeshBuilder3_GenerateNormals(b, angle[i], D3DRMGENERATENORMALS_USECREASEANGLE);
    line("crease %g=%08lx", angle[i], hr);
    inside(b);
  }
  line("normals, no angle=%08lx", IDirect3DRMMeshBuilder3_GenerateNormals(b, 0, 0));
  inside(b);
  line("vertex=%08lx past=%08lx", IDirect3DRMMeshBuilder3_SetVertex(b, 1, 0, 3, 0), IDirect3DRMMeshBuilder3_SetVertex(b, 99, 0, 0, 0));
  line("normal=%08lx past=%08lx", IDirect3DRMMeshBuilder3_SetNormal(b, 0, 0, 0, 5), IDirect3DRMMeshBuilder3_SetNormal(b, 99, 0, 0, 0));
  line("uv=%08lx past=%08lx", IDirect3DRMMeshBuilder3_SetTextureCoordinates(b, 2, .5f, .75f),
       IDirect3DRMMeshBuilder3_SetTextureCoordinates(b, 99, 0, 0));
  line("add vertex=%d normal=%d", IDirect3DRMMeshBuilder3_AddVertex(b, 7, 8, 9), IDirect3DRMMeshBuilder3_AddNormal(b, 0, 1, 0));
  inside(b);
  mesh_of(b);
  LOG("empty=%08lx", IDirect3DRMMeshBuilder3_Empty(b, 0));
  inside(b);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  TRY("bad face", LOG("bad face=%08lx vertices=%d faces=%d", IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, bad, NULL),
      IDirect3DRMMeshBuilder3_GetVertexCount(b), IDirect3DRMMeshBuilder3_GetFaceCount(b)));
  if (m) IDirect3DRMMesh_Release(m);
}
/* The first version of the interface, as an older game has it. */
static HRESULT __cdecl picture1(char *name, void *arg, IDirect3DRMTexture **t) {
  line(" texture %s arg=%lx out=%d", name, (DWORD)arg, t && *t);
  *t = NULL;
  return 0;
}
static void first(void) {
  IDirect3DRMMeshBuilder *b = NULL;
  D3DRMLOADMEMORY m;
  int i;
  LOG("create=%08lx", IDirect3DRM_CreateMeshBuilder(rm1, &b));
  if (!b) return;
  for (i = 0; i < 3; ++i) {
    DWORD v = 0, n = 0, f = 0;
    HRESULT hr;
    m.lpMemory = file;
    m.dSize = as_binary(cases[i].text, file);
    LOG("load %d=%08lx", i, IDirect3DRMMeshBuilder_Load(b, &m, NULL, D3DRMLOAD_FROMMEMORY, picture1, (void *)3));
    hr = IDirect3DRMMeshBuilder_GetVertices(b, &v, NULL, &n, NULL, &f, NULL);
    line("vertices=%08lx v=%lu n=%lu f=%lu", hr, v, n, f);
    LOG("generate=%08lx", IDirect3DRMMeshBuilder_GenerateNormals(b));
    IDirect3DRMMeshBuilder_GetVertices(b, &v, NULL, &n, NULL, &f, NULL);
    line("v=%lu n=%lu f=%lu", v, n, f);
  }
  IDirect3DRMMeshBuilder_Release(b);
}
/* A loaded mesh in the scene, and the builder itself. */
static void shown(void) {
  IDirect3DRMMeshBuilder3 *b = fresh();
  IDirect3DRMMesh *m = NULL;
  light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, scene);
  load(b, as_binary(cases[0].text, file), 0);
  IDirect3DRMMeshBuilder3_CreateMesh(b, &m);
  place(body, 0, 0, 4, 1, 0);
  put(m);
  frame("a loaded square");
  place(body, 0, 0, 4, .8660254f, .5f);
  frame("a loaded square, turned");
  take(m);
  LOG("builder as a visual=%08lx", IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b));
  frame("a builder, turned");
  LOG("take it out=%08lx", IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b));
  LOG("left=%lu", IDirect3DRMMeshBuilder3_Release(b));
}
#ifndef BUILDER_PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\BUILDER.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# files"); TRY("files", files());
    line("# settings"); TRY("settings", settings());
    line("# texture"); TRY("texture", with_texture());
    line("# by hand"); TRY("by hand", by_hand());
    line("# first"); TRY("first", first());
    line("# shown"); TRY("shown", shown());
    line("# damaged"); TRY("damaged", damaged());
  }
  line("done");
  ExitProcess(0);
}
#endif
