/* What a second file does to a mesh builder that has one, files that name
   their objects, copies of a mesh that was drawn, Pick on a builder, and how
   long groups without light keep render state 29 on, on Windows 98 SE. */
#define BUILDER_PART
#include "builder.c"

static HRESULT load_text(IDirect3DRMMeshBuilder3 *b, const char *text) {
  return load(b, as_text(text, file), 0);
}
#define THREE "3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;\n"
#define FULL \
  "Mesh { " THREE "MeshTextureCoords { 3; 0.25;0.5;, 0.5;0.25;, 0.75;0.5;; }\n" \
  "MeshVertexColors { 3; 0; 1.0;0.0;0.0;1.0;;, 1; 0.0;1.0;0.0;1.0;;, 2; 0.0;0.0;1.0;1.0;;; } }\n"
/* Each into a builder that has the full mesh, and into a new one. */
static void second_files(void) {
  static const Case second[] = {
    {"plain", "Mesh { " THREE "}\n"},
    {"two coordinates", "Mesh { " THREE "MeshTextureCoords { 2; 0.125;0.125;, 0.125;0.25;; } }\n"},
    {"three coordinates", "Mesh { " THREE "MeshTextureCoords { 3; 0.125;0.125;, 0.125;0.25;, 0.125;0.5;; } }\n"},
    {"one color", "Mesh { " THREE "MeshVertexColors { 1; 1; 1.0;1.0;0.0;1.0;;; } }\n"},
    {"three colors", "Mesh { " THREE
     "MeshVertexColors { 3; 0; 0.0;1.0;1.0;1.0;;, 1; 1.0;0.0;1.0;1.0;;, 2; 1.0;1.0;0.0;1.0;;; } }\n"},
  };
  int i, k;
  for (i = 0; i < 5; ++i)
    for (k = 0; k < 2; ++k) {
      IDirect3DRMMeshBuilder3 *b = fresh();
      HRESULT hr = k ? load_text(b, FULL) : 0;
      line("%s, %s=%08lx %08lx", second[i].name, k ? "after a full one" : "alone", hr, load_text(b, second[i].text));
      inside(b);
      IDirect3DRMMeshBuilder3_Release(b);
    }
}
#define NAMED(n, r, g, b) "Material " n " { " r ";" g ";" b ";1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }\n"
static void names(void) {
  static const Case c[] = {
    {"three named", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Green", "0.0", "1.0", "0.0") NAMED("Blue", "0.0", "0.0", "1.0")
     "Mesh { " THREE "MeshMaterialList { 3; 1; 2;; { Red } { Green } { Blue } } }\n"},
    {"the second isn't there, a face of the third", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Blue", "0.0", "0.0", "1.0")
     "Mesh { " THREE "MeshMaterialList { 3; 1; 2;; { Red } { Gone } { Blue } } }\n"},
    {"the second isn't there, a face of the first", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Blue", "0.0", "0.0", "1.0")
     "Mesh { " THREE "MeshMaterialList { 3; 1; 0;; { Red } { Gone } { Blue } } }\n"},
    {"the second isn't there, a face of the second", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Blue", "0.0", "0.0", "1.0")
     "Mesh { " THREE "MeshMaterialList { 3; 1; 1;; { Red } { Gone } { Blue } } }\n"},
    {"the first isn't there, a face of the first", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Blue", "0.0", "0.0", "1.0")
     "Mesh { " THREE "MeshMaterialList { 3; 1; 0;; { Gone } { Red } { Blue } } }\n"},
    {"the first isn't there, a face of the second", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Blue", "0.0", "0.0", "1.0")
     "Mesh { " THREE "MeshMaterialList { 3; 1; 1;; { Gone } { Red } { Blue } } }\n"},
    {"the face's isn't there", NAMED("Red", "1.0", "0.0", "0.0")
     "Mesh { " THREE "MeshMaterialList { 1; 1; 0;; { Gone } } }\n"},
    {"in another object",
     "Frame { Mesh { " THREE "MeshMaterialList { 1; 1; 0;;\n" NAMED("Blue", "0.0", "0.0", "1.0") "} } }\n"
     "Mesh { " THREE "MeshMaterialList { 1; 1; 0;; { Blue } } }\n"},
    {"after the mesh", "Mesh { " THREE "MeshMaterialList { 1; 1; 0;; { Red } } }\n" NAMED("Red", "1.0", "0.0", "0.0")},
    {"a template of another name",
     "template TextureFileName { <A42790E1-7810-11cf-8F52-0040333594A3> STRING filename; }\n"
     "Mesh { " THREE "MeshMaterialList { 1; 1; 0;;\n"
     "Material { 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; TextureFileName { \"one.bmp\"; } } } }\n"},
    {"two lists of coordinates", "Mesh { " THREE "MeshTextureCoords { 3; 0.25;0.5;, 0.5;0.25;, 0.75;0.5;; }\n"
     "MeshTextureCoords { 3; 0.125;0.125;, 0.125;0.25;, 0.125;0.5;; } }\n"},
  };
  int i;
  for (i = 0; i < (int)(sizeof c / sizeof *c); ++i) {
    IDirect3DRMMeshBuilder3 *b = fresh();
    HRESULT hr = 0xdead;
    asked = 0;
    TRY("load", hr = load_text(b, c[i].text));
    line("%s=%08lx asked=%d", c[i].name, hr, asked);
    TRY("inside", inside(b));
    TRY("mesh", mesh_of(b));
    IDirect3DRMMeshBuilder3_Release(b);
  }
}
/* A mesh drawn with light or without, and its copy with the other. */
static void copies(void) {
  static const D3DRMRENDERQUALITY q[] = {D3DRMRENDER_GOURAUD, D3DRMRENDER_UNLITFLAT};
  D3DRMVERTEX v[4];
  int i, k, own;
  char tag[80];
  place(body, 0, 0, 0, 1, 0);
  for (i = 0; i < 2; ++i)
    for (own = 0; own < 2; ++own) {
      IDirect3DRMMesh *m = square(3, 10, 0), *c = NULL;
      HRESULT hr;
      IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
      IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
      for (k = 0; k < 4; ++k) v[k].color = 0xffff0000;
      IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
      IDirect3DRMMesh_SetGroupQuality(m, 0, q[i]);
      if (own) {
        put(m);
        wsprintfA(tag, "first %s", i ? "unlit" : "lit");
        frame(tag);
        IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
      }
      hr = IDirect3DRMMesh_Clone(m, NULL, &IID_IDirect3DRMMesh, (void **)&c);
      line("copy of one %s=%08lx", own ? "drawn" : "not drawn", hr);
      IDirect3DRMMesh_Release(m);
      if (hr || !c) continue;
      IDirect3DRMMesh_SetGroupQuality(c, 0, q[!i]);
      IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)c);
      wsprintfA(tag, " the copy %s", i ? "lit" : "unlit");
      frame(tag);
      IDirect3DRMMesh_SetGroupQuality(c, 0, q[i]);
      wsprintfA(tag, " then %s", i ? "unlit" : "lit");
      frame(tag);
      IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)c);
      IDirect3DRMMesh_Release(c);
    }
}
static void pick_builder(void) {
  IDirect3DRMMeshBuilder3 *b = fresh();
  IDirect3DRMMeshBuilder *b1 = NULL;
  IDirect3DRMMeshBuilder2 *b2 = NULL;
  IDirect3DRMPickedArray *a = NULL;
  IDirect3DRMVisual *what = NULL;
  IDirect3DRMFrameArray *path = NULL;
  D3DRMPICKDESC d;
  HRESULT hr;
  load(b, as_binary(cases[0].text, file), 0);
  place(body, 0, 0, 4, 1, 0);
  IDirect3DRMMeshBuilder3_QueryInterface(b, &IID_IDirect3DRMMeshBuilder, (void **)&b1);
  IDirect3DRMMeshBuilder3_QueryInterface(b, &IID_IDirect3DRMMeshBuilder2, (void **)&b2);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
  frame("a builder");
  hr = IDirect3DRMViewport_Pick(view, 330, 250, &a);
  line("pick=%08lx n=%lu", hr, a ? IDirect3DRMPickedArray_GetSize(a) : 0);
  memset(&d, 0, sizeof d);
  hr = IDirect3DRMPickedArray_GetPick(a, 0, &what, &path, &d);
  line("get=%08lx is one=%d is two=%d is three=%d face=%lu group=%ld frames=%lu", hr, (void *)what == (void *)b1,
       (void *)what == (void *)b2, (void *)what == (void *)b, d.ulFaceIdx, d.lGroupIdx,
       path ? IDirect3DRMFrameArray_GetSize(path) : 0);
  if (path) IDirect3DRMFrameArray_Release(path);
  if (what) IDirect3DRMVisual_Release(what);
  if (a) IDirect3DRMPickedArray_Release(a);
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
  IDirect3DRMMeshBuilder_Release(b1); IDirect3DRMMeshBuilder2_Release(b2);
  IDirect3DRMMeshBuilder3_Release(b);
}
static DWORD state_29(void) {
  DWORD v = 0xdead;
  IDirect3DDevice2_GetRenderState(dev, 29, &v);
  return v;
}
/* Render state 29 after each of several Renders. */
static void gloss_state(void) {
  static const char *const what[] = {"unlit, a material", "unlit, none", "lit, none", "nothing shown"};
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMMaterial *k = NULL;
  int i, n;
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRM3_CreateMaterial(rm3, 5, (void *)&k);
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)m);
    IDirect3DRMViewport_Clear(view);
    IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
    fprintf(out, "%s: %lu", what[i], state_29());
    if (i) IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
    if (i < 2) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    if (i == 3) IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
    for (n = 0; n < 8; ++n) {
      IDirect3DRMViewport_Clear(view);
      IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
      fprintf(out, " %lu", state_29());
    }
    fputc('\n', out);
    fflush(out);
    if (i < 3) IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  }
  IDirect3DRMMaterial_Release(k);
  IDirect3DRMMesh_Release(m);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\AGAIN.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# second files"); TRY("second files", second_files());
    line("# names"); TRY("names", names());
    light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
    light(D3DRMLIGHT_DIRECTIONAL, .8f, .8f, .8f, scene);
    line("# copies"); TRY("copies", copies());
    line("# pick"); TRY("pick", pick_builder());
    line("# state 29"); TRY("state", gloss_state());
  }
  line("done");
  ExitProcess(0);
}
