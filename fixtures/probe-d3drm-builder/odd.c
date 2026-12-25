/* What decides between two readings of the other logs: groups without light
   and their alpha, render state 29 and what it adds, settings of a builder
   that has some, files with odd lists, and Pick on a builder with two
   materials, on Windows 98 SE. */
#define BUILDER_PART
#include "builder.c"

static HRESULT load_text(IDirect3DRMMeshBuilder3 *b, const char *text) {
  return load(b, as_text(text, file), 0);
}
static DWORD state_29(void) {
  DWORD v = 0xdead;
  IDirect3DDevice2_GetRenderState(dev, 29, &v);
  return v;
}
static void lit_state(const char *tag) {
  char t[100];
  HRESULT h1 = IDirect3DRMViewport_Clear(view);
  HRESULT h2 = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (h1 || h2) line("clear=%08lx render=%08lx", h1, h2);
  wsprintfA(t, "%s, state %lu:", tag, state_29());
  sample(t);
}
/* A square whose vertices have a color and a normal. */
static IDirect3DRMMesh *tinted(float h, float z, DWORD color, float x, float y, float n) {
  IDirect3DRMMesh *m = square(h, z, 0);
  D3DRMVERTEX v[4];
  int i;
  IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
  for (i = 0; i < 4; ++i) {
    v[i].color = color;
    v[i].normal.x = x; v[i].normal.y = y; v[i].normal.z = n;
  }
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
  return m;
}
/* The state after the first Renders of a device, and what else a program
   can do with one. Nothing that is drawn before the end has a material. */
static void first_renders(void) {
  IDirect3DRMMesh *m = tinted(3, 10, 0xff0000ff, 0, 0, -1);
  IDirect3DRMDevice2 *other = NULL;
  IDirect3DRMViewport *seen = NULL;
  IDirect3DRMMaterial *k = NULL;
  HRESULT hr;
  int i;
  line("before, state %lu", state_29());
  IDirect3DRMViewport_Clear(view);
  line("cleared, state %lu", state_29());
  put(m);
  lit_state("first, lit");
  IDirect3DDevice2_SetRenderState(dev, 29, 1);
  lit_state("the program's 1, lit");
  lit_state("again");
  IDirect3DRMDevice2_SetBufferCount(rdev, 2);
  line("buffers, state %lu", state_29());
  lit_state(" lit");
  IDirect3DRMDevice2_SetRenderMode(rdev, D3DRMRENDERMODE_BLENDEDTRANSPARENCY);
  line("mode, state %lu", state_29());
  lit_state(" lit");
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  lit_state(" back, lit");
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  lit_state("quality, lit");
  IDirect3DRMViewport_SetProjection(view, D3DRMPROJECT_ORTHOGRAPHIC);
  lit_state("projection, lit");
  IDirect3DRMViewport_SetProjection(view, D3DRMPROJECT_PERSPECTIVE);
  lit_state(" back, lit");
  hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 80, 60, &seen);
  line("viewport=%08lx, state %lu", hr, state_29());
  if (!hr) {
    IDirect3DRMViewport_Render(seen, (IDirect3DRMFrame *)scene);
    line(" its Render, state %lu", state_29());
    IDirect3DRMViewport_Release(seen);
  }
  lit_state(" lit");
  hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &other);
  line("device=%08lx same=%d, state %lu", hr, other == rdev, state_29());
  lit_state(" lit");
  if (!hr) {
    seen = NULL;
    hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)other, (IDirect3DRMFrame *)cam, 0, 0, 80, 60, &seen);
    if (!hr) {
      IDirect3DRMViewport_Render(seen, (IDirect3DRMFrame *)scene);
      line(" its Render=%08lx, state %lu", hr, state_29());
      IDirect3DDevice2_SetRenderState(dev, 29, 1);
      IDirect3DRMViewport_Render(seen, (IDirect3DRMFrame *)scene);
      line(" the program's 1, state %lu", state_29());
      IDirect3DRMViewport_Release(seen);
    }
    line(" left=%lu, state %lu", IDirect3DRMDevice2_Release(other), state_29());
    lit_state(" lit");
  }
  IDirect3DRM3_CreateMaterial(rm3, 5, (void *)&k);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  /* A mesh that is never in the view, with wraps of its own. */
  place(body, 1000, 0, 0, 1, 0);
  IDirect3DRMMesh_SetGroupMapping(m, 0, D3DRMMAP_WRAPU | D3DRMMAP_WRAPV);
  for (i = 0; i < 2; ++i) {
    DWORD u = 0xdead, p = 0xdead;
    lit_state("out of the view, a material");
    IDirect3DDevice2_GetRenderState(dev, 5, &u);
    IDirect3DDevice2_GetRenderState(dev, 4, &p);
    line(" wrap u %lu, perspective %lu", u, p);
    /* Then only some of it is outside. */
    if (!i) place(body, 6, 0, 0, 1, 0);
  }
  IDirect3DRMMesh_SetGroupMapping(m, 0, D3DRMMAP_PERSPCORRECT);
  place(body, 0, 0, 0, 1, 0);
  lit_state("a material");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  lit_state(" none");
  /* Out of the view, each kind after the other state. */
  place(body, 1000, 0, 0, 1, 0);
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
  lit_state("out of the view, unlit");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  lit_state(" a material");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  place(body, 0, 0, 0, 1, 0);
  lit_state("in it, unlit");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMFRAME);
  lit_state("a frame's color, a material");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  lit_state(" lit");
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
  take(m);
  IDirect3DRMMaterial_Release(k);
}
/* Lit first with a material, then changed: the state and the picture. */
static void gloss(void) {
  static const char *const what[] = {"unlit, a material", "unlit, none", "lit, none", "nothing shown"};
  static const float normal[][3] = {{0, 0, -1}, {0, .6f, -.8f}, {.6f, 0, -.8f}, {.6f, -.48f, -.64f}};
  IDirect3DRMMaterial *k = NULL;
  char tag[90];
  int i, n, j;
  IDirect3DRM3_CreateMaterial(rm3, 5, (void *)&k);
  for (j = 0; j < 4; ++j)
    for (i = 0; i < 4; ++i) {
      IDirect3DRMMesh *m = tinted(3, 10, 0xff0000ff, normal[j][0], normal[j][1], normal[j][2]);
      IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
      put(m);
      wsprintfA(tag, "normal %d, lit with a material", j);
      lit_state(tag);
      if (i) IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
      if (i < 2) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
      if (i == 3) IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
      for (n = 0; n < 3; ++n) lit_state(what[i]);
      /* What the next group that lost its light finds. */
      if (i > 1) {
        if (i == 3) put(m);
        IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
        for (n = 0; n < 2; ++n) lit_state(" then unlit");
      }
      take(m);
    }
  /* Two groups in one Render: each kind of the first beside a square that
     lost its light and has no material. */
  for (i = 0; i < 6; ++i)
    for (j = 0; j < 2; ++j) {
      IDirect3DRMMesh *m = tinted(.6f, 8, 0xff0000ff, 0, 0, -1), *lost = tinted(3, 10, 0xff0000ff, 0, 0, -1);
      if (i & 1) IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
      if (i / 2 == 1) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
      put(lost);
      frame("lit");
      IDirect3DRMMesh_SetGroupQuality(lost, 0, D3DRMRENDER_UNLITFLAT);
      if (j) { IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)lost); put(m); put(lost); }
      else put(m);
      if (i / 2 == 2) { lit_state("both lit"); IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT); }
      wsprintfA(tag, "%s%s, drawn %s", i / 2 == 0 ? "lit" : i / 2 == 1 ? "unlit" : "lost its light",
                i & 1 ? " with a material" : "", j ? "first" : "last");
      for (n = 0; n < 2; ++n) lit_state(tag);
      IDirect3DDevice2_SetRenderState(dev, 29, 1);
      lit_state(" the program's 1");
      IDirect3DDevice2_SetRenderState(dev, 29, 0);
      lit_state(" the program's 0");
      take(m); take(lost);
    }
  IDirect3DRMMaterial_Release(k);
}
/* The alpha of a group without light, over a green square. */
static void alphas(void) {
  static const DWORD a[][2] = {{0xff, 0xff}, {0xff, 0x40}, {0x40, 0xff}, {0x40, 0x40}, {0x40, 0xc0}, {0xff, 0}};
  static const DWORD mode[] = {0, D3DRMRENDERMODE_BLENDEDTRANSPARENCY};
  IDirect3DRMMesh *under = tinted(3, 12, 0xff00ff00, 0, 0, -1);
  char tag[90];
  int i, k, first;
  IDirect3DRMMesh_SetGroupQuality(under, 0, D3DRMRENDER_UNLITFLAT);
  put(under);
  for (k = 0; k < 2; ++k) {
    IDirect3DRMDevice2_SetRenderMode(rdev, mode[k]);
    for (i = 0; i < 6; ++i)
      for (first = 0; first < 2; ++first) {
        IDirect3DRMMesh *m = tinted(3, 10, a[i][1] << 24 | 0xff0000, 0, 0, -1);
        IDirect3DRMMesh_SetGroupColor(m, 0, a[i][0] << 24 | 0x0000ff);
        put(m);
        if (first) { wsprintfA(tag, "mode %d, group %lx vertices %lx, lit", k, a[i][0], a[i][1]); frame(tag); }
        IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
        wsprintfA(tag, "mode %d, group %lx vertices %lx, unlit", k, a[i][0], a[i][1]);
        frame(tag);
        take(m);
      }
    /* The frame's color and material in place of the group's. */
    for (i = 0; i < 4; ++i) {
      IDirect3DRMFrame2 *f = NULL;
      IDirect3DRMMesh *m = tinted(3, 10, i & 1 ? 0x40ff0000 : 0xffff0000, 0, 0, -1);
      IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)body, &f);
      IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
      IDirect3DRMFrame2_SetMaterialMode(f, D3DRMMATERIAL_FROMFRAME);
      IDirect3DRMFrame2_SetColor(f, i & 2 ? 0x800000ff : 0xff0000ff);
      IDirect3DRMFrame2_AddVisual(f, (IDirect3DRMVisual *)m);
      wsprintfA(tag, "mode %d, frame's alpha %s, vertices %s", k, i & 2 ? "80" : "ff", i & 1 ? "40" : "ff");
      frame(tag);
      IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
      frame(" lit");
      IDirect3DRMFrame2_DeleteVisual(f, (IDirect3DRMVisual *)m);
      IDirect3DRMMesh_Release(m);
      IDirect3DRMFrame_DeleteChild((IDirect3DRMFrame *)body, (IDirect3DRMFrame *)f);
      IDirect3DRMFrame2_Release(f);
    }
  }
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  take(under);
}
/* What makes the vertices ready for light, and again. */
static void ready(void) {
  static const char *const what[] = {"all vertices", "one vertex", "Translate by 0", "Scale by 1", "out of the view"};
  int i, unlit;
  char tag[90];
  for (i = 0; i < 5; ++i)
    for (unlit = 0; unlit < 2; ++unlit) {
      IDirect3DRMMesh *m = tinted(3, 10, 0xffff0000, 0, 0, -1);
      D3DRMVERTEX v[4];
      if (i == 4) place(body, 1000, 0, 0, 1, 0);
      IDirect3DRMMesh_SetGroupQuality(m, 0, unlit ? D3DRMRENDER_UNLITFLAT : D3DRMRENDER_GOURAUD);
      put(m);
      frame(unlit ? "unlit" : "lit");
      if (i == 4) place(body, 0, 0, 0, 1, 0);
      IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
      if (i < 2) IDirect3DRMMesh_SetVertices(m, 0, 0, i ? 1 : 4, v);
      if (i == 2) IDirect3DRMMesh_Translate(m, 0, 0, 0);
      if (i == 3) IDirect3DRMMesh_Scale(m, 1, 1, 1);
      IDirect3DRMMesh_SetGroupQuality(m, 0, unlit ? D3DRMRENDER_GOURAUD : D3DRMRENDER_UNLITFLAT);
      wsprintfA(tag, " %s, then %s", what[i], unlit ? "lit" : "unlit");
      frame(tag);
      take(m);
    }
}
#define FOUR "4; -1.0;1.0;0.0;, 1.0;1.0;0.0;, 1.0;-1.0;0.0;, -1.0;-1.0;0.0;; 1; 4;0,1,2,3;;\n"
#define THREE "3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;\n"
#define STRIP "6; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;, 1.0;1.0;0.0;, 2.0;0.0;0.0;, 2.0;1.0;0.0;;\n" \
  "4; 3;0,1,2;, 3;2,1,3;, 3;2,3,4;, 3;4,3,5;;\n"
#define STRIP2 "4; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;, 1.0;1.0;0.0;; 2; 3;0,1,2;, 3;2,1,3;;\n"
#define RGB_LIST PLAIN("1.0", "0.0", "0.0") PLAIN("0.0", "1.0", "0.0") PLAIN("0.0", "0.0", "1.0") "}\n"
#define EIGHT PLAIN("0.0", "0.0", "0.0") PLAIN("1.0", "0.0", "0.0") PLAIN("0.0", "1.0", "0.0") PLAIN("1.0", "1.0", "0.0") \
  PLAIN("0.0", "0.0", "1.0") PLAIN("1.0", "0.0", "1.0") PLAIN("0.0", "1.0", "1.0") PLAIN("0.5", "0.5", "0.5") "}\n"
#define NAMED(n, r, g, b) "Material " n " { " r ";" g ";" b ";1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }\n"
static void odd_lists(void) {
  static const Case c[] = {
    {"two indices for four faces", "Mesh { " STRIP "MeshMaterialList { 3; 2; 0,1;;\n" RGB_LIST "}\n"},
    {"two indices for four faces, 1 0", "Mesh { " STRIP "MeshMaterialList { 3; 2; 1,0;;\n" RGB_LIST "}\n"},
    {"three indices for four faces", "Mesh { " STRIP "MeshMaterialList { 8; 3; 5,6,7;;\n" EIGHT "}\n"},
    {"two indices for four faces, eight materials", "Mesh { " STRIP "MeshMaterialList { 8; 2; 5,6;;\n" EIGHT "}\n"},
    {"one index for four faces, eight materials", "Mesh { " STRIP "MeshMaterialList { 8; 1; 5;;\n" EIGHT "}\n"},
    {"no index", "Mesh { " STRIP "MeshMaterialList { 3; 0; ;\n" RGB_LIST "}\n"},
    {"two lists of materials", "Mesh { " THREE "MeshMaterialList { 1; 1; 0;;\n" PLAIN("1.0", "0.0", "0.0") "}\n"
     "MeshMaterialList { 1; 1; 0;;\n" PLAIN("0.0", "1.0", "0.0") "} }\n"},
    {"two lists of normals", "Mesh { " THREE "MeshNormals { 1; 1.0;0.0;0.0;; 1; 3;0,0,0;; }\n"
     "MeshNormals { 1; 0.0;1.0;0.0;; 1; 3;0,0,0;; } }\n"},
    {"two lists of colors", "Mesh { " THREE "MeshVertexColors { 1; 0; 1.0;0.0;0.0;1.0;;; }\n"
     "MeshVertexColors { 1; 1; 0.0;1.0;0.0;1.0;;; } }\n"},
    {"two textures", "Mesh { " THREE "MeshMaterialList { 1; 1; 0;;\n"
     "Material { 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;;\n"
     "TextureFilename { \"one.bmp\"; } TextureFilename { \"two.bmp\"; } } } }\n"},
    {"normals for one of two faces", FOLD "MeshNormals { 1; 0.0;1.0;0.0;; 1; 3;0,0,0;; } }\n"},
    {"a normal that isn't there", "Mesh { " THREE "MeshNormals { 2; 1.0;0.0;0.0;, 0.0;1.0;0.0;; 1; 3;1,7,1;; } }\n"},
    {"four corners that aren't flat", "Mesh { 4; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;1.0;1.0;, 1.0;0.0;0.0;; 1; 4;0,1,2,3;; }\n"},
    {"two materials of a name", NAMED("Red", "1.0", "0.0", "0.0") NAMED("Red", "0.0", "1.0", "0.0")
     "Mesh { " THREE "MeshMaterialList { 1; 1; 0;; { Red } } }\n"},
    {"wraps of faces", "Mesh { " THREE "MeshFaceWraps { 1; 1;1;;; } }\n"},
    {"a template that isn't declared", "Mystery { 1; 2; 3; }\nMesh { " THREE "}\n"},
    {"one of the format's", "RightHanded { 1; }\nMesh { " THREE "}\n"},
    {"a second mesh with a bad count", "Mesh { " THREE "}\nMesh { 3; 0.0;0.0;0.0;; }\n"},
    {"a second mesh cut off", "Mesh { " THREE "}\nMesh { 3; 0.0;0.0"},
  };
  int i;
  for (i = 0; i < (int)(sizeof c / sizeof *c); ++i) {
    IDirect3DRMMeshBuilder3 *b = fresh();
    HRESULT hr = 0xdead;
    TRY("load", hr = load_text(b, c[i].text));
    line("%s=%08lx", c[i].name, hr);
    TRY("inside", inside(b));
    TRY("mesh", mesh_of(b));
    IDirect3DRMMeshBuilder3_Release(b);
  }
  {
    IDirect3DRMMeshBuilder3 *b = fresh();
    DWORD n = 32;
    char s[32] = "?";
    HRESULT hr = load_text(b, "Mesh Outer { " THREE "}\n"), h2 = IDirect3DRMMeshBuilder3_GetName(b, &n, s);
    line("named=%08lx get=%08lx %lu '%s'", hr, h2, n, s);
    load_text(b, cases[0].text);
    n = 32;
    h2 = IDirect3DRMMeshBuilder3_GetName(b, &n, s);
    line("after a second file=%08lx %lu '%s'", h2, n, s);
    line("the whole file=%08lx", load_text(b, cases[0].text));
    line("a cut one=%08lx", load(b, 60, 0));
    inside(b);
    memcpy(file, "xof 0909txt 0032", 16);
    line("another version=%08lx", load(b, 400, 0));
    inside(b);
    IDirect3DRMMeshBuilder3_Release(b);
  }
}
static void settings_kept(void) {
  static D3DVECTOR at[] = {{{0}, {0}, {0}}, {{0}, {2}, {0}}, {{2}, {0}, {0}}, {{0}, {0}, {4}}};
  static DWORD plain[] = {3, 0, 1, 2, 3, 1, 0, 3, 0}, flat[] = {3, 0, 1, 2, 3, 0, 0, 1, 0};
  static const DWORD q[] = {D3DRMRENDER_UNLITFLAT, D3DRMSHADE_GOURAUD | D3DRMLIGHT_OFF | D3DRMFILL_SOLID,
                            D3DRMSHADE_GOURAUD | D3DRMLIGHT_ON | D3DRMFILL_WIREFRAME};
  IDirect3DRMMeshBuilder3 *b;
  IDirect3DRMMeshBuilder2 *b2 = NULL;
  int i;
  for (i = 2; i < 4; ++i) {
    b = fresh();
    LOG("source %d from 0=%08lx get=%ld", i, b->lpVtbl->SetColorSource(b, i), IDirect3DRMMeshBuilder3_GetColorSource(b));
    IDirect3DRMMeshBuilder3_Release(b);
  }
  b = fresh();
  load_text(b, "Mesh { " FOUR "}\n");
  for (i = 0; i < 3; ++i) {
    line("quality %lx=%08lx", q[i], IDirect3DRMMeshBuilder3_SetQuality(b, q[i]));
    mesh_of(b);
  }
  IDirect3DRMMeshBuilder3_SetQuality(b, 0x88);
  b->lpVtbl->SetColorSource(b, 1);
  IDirect3DRMMeshBuilder3_SetTextureTopology(b, TRUE, TRUE);
  LOG("empty=%08lx", IDirect3DRMMeshBuilder3_Empty(b, 0));
  inside(b);
  LOG("faces=%08lx", IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL));
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  LOG("color=%08lx", IDirect3DRMMeshBuilder3_SetColorRGB(b, 1, 0, 0));
  LOG("faces=%08lx", IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL));
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  LOG("one without an area=%08lx", IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, flat, NULL));
  inside(b);
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  {
    IDirect3DRMMaterial2 *k = NULL;
    IDirect3DRM3_CreateMaterial(rm3, 7, &k);
    line("a material, wraps and no perspective=%08lx %08lx %08lx", IDirect3DRMMeshBuilder3_SetMaterial(b, k),
         IDirect3DRMMeshBuilder3_SetTextureTopology(b, TRUE, FALSE), IDirect3DRMMeshBuilder3_SetPerspective(b, FALSE));
    IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL);
    line("then faces, material=%lu", refs(k));
    mesh_of(b);
    line("again=%08lx", IDirect3DRMMeshBuilder3_SetTextureTopology(b, TRUE, FALSE));
    IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL);
    mesh_of(b);
    IDirect3DRMMeshBuilder3_Release(b);
    IDirect3DRMMaterial2_Release(k);
  }
  b = fresh();
  for (i = 0; i < 5; ++i) {
    if (i == 0) { load(b, as_binary(cases[0].text, file), 0); load(b, as_binary(cases[0].text, file), 0); }
    if (i == 1) IDirect3DRMMeshBuilder3_Scale(b, 2, 3, 4);
    if (i == 2) b->lpVtbl->Translate(b, 10, 20, 30);
    if (i == 3) IDirect3DRMMeshBuilder3_SetColorRGB(b, .5f, .25f, 1);
    if (i == 4) IDirect3DRMMeshBuilder3_SetTextureTopology(b, TRUE, FALSE);
    line("two loads, step %d", i);
    mesh_of(b);
  }
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  load_text(b, "Mesh { " FOUR "MeshNormals { 2; 0.6;0.0;-0.8;, 0.0;0.0;-2.0;; 1; 4;0,1,0,1;; } }\n");
  line("scale=%08lx", IDirect3DRMMeshBuilder3_Scale(b, 2, 3, 4));
  inside(b);
  line("scale=%08lx", IDirect3DRMMeshBuilder3_Scale(b, -1, 1, 1));
  inside(b);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  IDirect3DRMMeshBuilder3_AddFaces(b, 4, at, 0, NULL, plain, NULL);
  line("crease 0=%08lx", IDirect3DRMMeshBuilder3_GenerateNormals(b, 0, D3DRMGENERATENORMALS_USECREASEANGLE));
  inside(b);
  line("no angle=%08lx", IDirect3DRMMeshBuilder3_GenerateNormals(b, 0, 0));
  inside(b);
  IDirect3DRMMeshBuilder3_QueryInterface(b, &IID_IDirect3DRMMeshBuilder2, (void **)&b2);
  line("second's, crease 3.2=%08lx", b2->lpVtbl->GenerateNormals2(b2, 3.2f, D3DRMGENERATENORMALS_USECREASEANGLE));
  inside(b);
  line("precompact=%08lx", IDirect3DRMMeshBuilder3_GenerateNormals(b, 0, D3DRMGENERATENORMALS_PRECOMPACT));
  inside(b);
  IDirect3DRMMeshBuilder2_Release(b2);
  IDirect3DRMMeshBuilder3_Release(b);
}
/* Meshes and builders added to a builder that has points. */
static void added(void) {
  IDirect3DRMMeshBuilder3 *b = fresh(), *c = fresh();
  IDirect3DRMMesh *m = tinted(2, 5, 0x80402010, .6f, 0, -1.6f);
  IDirect3DRMMaterial *k = NULL;
  IDirect3DRM3_CreateMaterial(rm3, 5, (void *)&k);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  load_text(b, cases[0].text);
  LOG("mesh=%08lx refs=%lu", IDirect3DRMMeshBuilder3_AddMesh(b, m), refs(k));
  inside(b);
  mesh_of(b);
  load_text(c, "Mesh { " THREE "MeshTextureCoords { 3; 0.25;0.5;, 0.5;0.25;, 0.75;0.5;; }\n"
            "MeshVertexColors { 3; 0; 1.0;0.0;0.0;1.0;;, 1; 0.0;1.0;0.0;1.0;;, 2; 0.0;0.0;1.0;1.0;;; } }\n");
  LOG("builder=%08lx refs=%lu", c->lpVtbl->AddMeshBuilder(c, b, 0), refs(k));
  inside(c);
  mesh_of(c);
  IDirect3DRMMeshBuilder3_Release(b);
  IDirect3DRMMeshBuilder3_Release(c);
  IDirect3DRMMesh_Release(m);
  LOG("material=%lu", IDirect3DRMMaterial_Release(k));
}
/* A texture, a material and colors given to a builder. */
static void given(void) {
  IDirect3DRMMeshBuilder3 *b = fresh();
  IDirect3DRMTexture3 *t = NULL;
  IDirect3DRMMaterial2 *k = NULL;
  int i;
  for (i = 0; i < 64; ++i) tex[i] = i & 1;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  LOG("texture=%08lx", IDirect3DRM3_CreateTexture(rm3, &image, &t));
  LOG("material=%08lx", IDirect3DRM3_CreateMaterial(rm3, 7, &k));
  load_text(b, cases[9].text);
  LOG("set texture=%08lx refs=%lu", IDirect3DRMMeshBuilder3_SetTexture(b, t), refs(t));
  LOG("again=%08lx refs=%lu", IDirect3DRMMeshBuilder3_SetTexture(b, t), refs(t));
  LOG("set material=%08lx refs=%lu", IDirect3DRMMeshBuilder3_SetMaterial(b, k), refs(k));
  mesh_of(b);
  LOG("vertex color=%08lx past=%08lx", IDirect3DRMMeshBuilder3_SetVertexColorRGB(b, 1, .5f, .25f, 1),
      IDirect3DRMMeshBuilder3_SetVertexColorRGB(b, 99, 0, 0, 0));
  LOG("color=%08lx", IDirect3DRMMeshBuilder3_SetColor(b, 0x40102030));
  mesh_of(b);
  LOG("no texture=%08lx refs=%lu", IDirect3DRMMeshBuilder3_SetTexture(b, NULL), refs(t));
  LOG("no material=%08lx refs=%lu", IDirect3DRMMeshBuilder3_SetMaterial(b, NULL), refs(k));
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  LOG("left=%lu %lu", refs(t), refs(k));
  IDirect3DRMTexture3_Release(t); IDirect3DRMMaterial2_Release(k);
}
/* Pick on a builder whose second face has another material. */
static void picks_two(void) {
  static const char text[] = "Mesh { 8; -2.0;2.0;0.0;, 0.0;2.0;0.0;, 0.0;-2.0;0.0;, -2.0;-2.0;0.0;,\n"
    "0.0;2.0;0.0;, 2.0;2.0;0.0;, 2.0;-2.0;0.0;, 0.0;-2.0;0.0;; 4; 3;0,1,2;, 3;0,2,3;, 3;4,5,6;, 3;4,6,7;;\n"
    "MeshMaterialList { 2; 4; 0,0,1,1;;\n" PLAIN("1.0", "0.0", "0.0") PLAIN("0.0", "1.0", "0.0") "} }\n";
  static const int at[][2] = {{300, 200}, {280, 260}, {360, 200}, {340, 280}};
  IDirect3DRMMeshBuilder3 *b = fresh();
  int i;
  load_text(b, text);
  place(body, 0, 0, 5, 1, 0);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
  frame("two materials");
  for (i = 0; i < 4; ++i) {
    IDirect3DRMPickedArray *a = NULL;
    D3DRMPICKDESC d;
    HRESULT hr = IDirect3DRMViewport_Pick(view, at[i][0], at[i][1], &a);
    memset(&d, 0xee, sizeof d);
    if (a && IDirect3DRMPickedArray_GetSize(a)) IDirect3DRMPickedArray_GetPick(a, 0, NULL, NULL, &d);
    line("pick %d %d=%08lx n=%lu face=%lu group=%ld", at[i][0], at[i][1], hr, a ? IDirect3DRMPickedArray_GetSize(a) : 0,
         d.ulFaceIdx, d.lGroupIdx);
    if (a) IDirect3DRMPickedArray_Release(a);
  }
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
  IDirect3DRMMeshBuilder3_Release(b);
  place(body, 0, 0, 0, 1, 0);
}
/* A file's texture that is on the disk, and no function for it. */
static void from_disk(void) {
  static BYTE bmp[54 + 1024 + 64];
  static const char *const name[] = {"C:\\ONE.BMP", "one.bmp"};
  IDirect3DRMMeshBuilder3 *b;
  DWORD size;
  FILE *f;
  int i, k;
  memcpy(bmp, "BM", 2);
  *(DWORD *)(bmp + 2) = sizeof bmp; *(DWORD *)(bmp + 10) = 54 + 1024; *(DWORD *)(bmp + 14) = 40;
  *(DWORD *)(bmp + 18) = 8; *(DWORD *)(bmp + 22) = 8; *(WORD *)(bmp + 26) = 1; *(WORD *)(bmp + 28) = 8;
  *(DWORD *)(bmp + 34) = 64; *(DWORD *)(bmp + 46) = 256;
  bmp[54 + 4 + 1] = 255;
  memset(bmp + 54 + 1024, 1, 64);
  SetCurrentDirectoryA("C:\\");
  f = fopen(name[0], "wb"); fwrite(bmp, 1, sizeof bmp, f); fclose(f);
  size = as_binary(cases[0].text, file);
  f = fopen("C:\\TWO.X", "wb"); fwrite(file, 1, size, f); fclose(f);
  for (i = 0; i < 2; ++i) {
    D3DRMLOADMEMORY m = {file, size};
    b = fresh();
    TRY("no function", LOG("no function, %s=%08lx", (DWORD)(i ? "memory" : "file"),
        IDirect3DRMMeshBuilder3_Load(b, i ? (void *)&m : "C:\\TWO.X", NULL, i ? D3DRMLOAD_FROMMEMORY : D3DRMLOAD_FROMFILE, NULL, NULL)));
    mesh_of(b);
    place(body, 0, 0, 4, 1, 0);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
    for (k = 0; k < 2; ++k) frame("shown");
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
    IDirect3DRMMeshBuilder3_Release(b);
  }
  DeleteFileA("C:\\ONE.BMP"); DeleteFileA("C:\\TWO.X");
}
#define BENT(points, count, face) "Mesh { " points " 1; " count ";" face ";; }\n"
/* Faces that aren't flat or turn inwards, and how a file wraps textures. */
static void bent(void) {
  static const Case c[] = {
    {"four corners, the last one bent", BENT("4; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;1.0;0.0;, 1.0;0.0;1.0;;", "4", "0,1,2,3")},
    {"four corners, the first one bent", BENT("4; 0.0;0.0;1.0;, 0.0;1.0;0.0;, 1.0;1.0;0.0;, 1.0;0.0;0.0;;", "4", "0,1,2,3")},
    {"four corners, hardly bent", BENT("4; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;1.0;0.001;, 1.0;0.0;0.0;;", "4", "0,1,2,3")},
    {"five corners, bent", BENT("5; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;2.0;1.0;, 2.0;1.0;0.0;, 2.0;0.0;3.0;;", "5", "0,1,2,3,4")},
    {"six corners, bent", BENT("6; 0.0;0.0;0.0;, 0.0;1.0;1.0;, 1.0;2.0;0.0;, 2.0;1.0;0.0;, 2.0;0.0;2.0;, 1.0;-1.0;0.0;;", "6", "0,1,2,3,4,5")},
    {"the first three in line", BENT("4; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 0.0;2.0;0.0;, 1.0;0.0;0.0;;", "4", "0,1,2,3")},
    {"the last three in line", BENT("4; 1.0;0.0;0.0;, 0.0;0.0;0.0;, 0.0;1.0;0.0;, 0.0;2.0;0.0;;", "4", "0,1,2,3")},
    {"the third turns inwards", BENT("4; 0.0;0.0;0.0;, 0.0;2.0;0.0;, 0.5;0.5;0.0;, 2.0;0.0;0.0;;", "4", "0,1,2,3")},
    {"the second turns inwards", BENT("4; 0.0;2.0;0.0;, 0.5;0.5;0.0;, 2.0;0.0;0.0;, 0.0;0.0;0.0;;", "4", "0,1,2,3")},
    {"two points in one place", BENT("4; 0.0;0.0;0.0;, 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;;", "4", "0,1,2,3")},
    {"one bent and one flat", "Mesh { 6; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;1.0;1.0;, 1.0;0.0;0.0;, 5.0;0.0;0.0;, 5.0;1.0;0.0;;\n"
     "2; 4;0,1,2,3;, 4;3,2,5,4;; }\n"},
    {"wraps, 1 0 and 0 1", "Mesh { " STRIP2 "MeshFaceWraps { 2; 1;0;, 0;1;;; } }\n"},
    {"wraps, 0 0 and 1 1", "Mesh { " STRIP2 "MeshFaceWraps { 2; 0;0;, 1;1;;; } }\n"},
    {"wraps for one of two faces", "Mesh { " STRIP2 "MeshFaceWraps { 1; 1;0;;; } }\n"},
    {"a material's wraps", "Mesh { " STRIP2 "MeshMaterialList { 1; 1; 0;;\n"
     "Material { 1.0;0.0;0.0;1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; MaterialWrap { 1; 0; } } } }\n"},
  };
  int i, k;
  for (i = 0; i < (int)(sizeof c / sizeof *c); ++i)
    for (k = 0; k < 2; ++k) {
      IDirect3DRMMeshBuilder3 *b = fresh();
      HRESULT hr = 0xdead;
      if (k && i < 11) { IDirect3DRMMeshBuilder3_Release(b); break; }
      TRY("load", hr = load(b, k ? as_binary(c[i].text, file) : as_text(c[i].text, file), 0));
      line("%s%s=%08lx", c[i].name, k ? ", binary" : "", hr);
      TRY("inside", inside(b));
      TRY("mesh", mesh_of(b));
      if (i < 3 || i == 10) {
        IDirect3DRMMeshBuilder3_SetQuality(b, 0x88);
        line(" flat"); mesh_of(b);
      }
      IDirect3DRMMeshBuilder3_Release(b);
    }
}
/* Colors that make looks alike, and those of a frame again. */
static void alike(void) {
  IDirect3DRMMeshBuilder3 *b = fresh();
  int i;
  load_text(b, cases[9].text);
  LOG("two materials, color=%08lx", IDirect3DRMMeshBuilder3_SetColor(b, 0xff102030));
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  b = fresh();
  load_text(b, cases[9].text);
  LOG("two materials, none=%08lx", IDirect3DRMMeshBuilder3_SetMaterial(b, NULL));
  mesh_of(b);
  LOG("color=%08lx", IDirect3DRMMeshBuilder3_SetColor(b, 0xff102030));
  mesh_of(b);
  IDirect3DRMMeshBuilder3_Release(b);
  /* A frame's color for a mesh that was made ready, and its own again. */
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh *m = tinted(3, 10, 0xffff0000, 0, 0, -1);
    IDirect3DRMMesh_SetGroupQuality(m, 0, i & 1 ? D3DRMRENDER_UNLITFLAT : D3DRMRENDER_GOURAUD);
    put(m);
    if (i & 2) frame("its own first");
    IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMFRAME);
    IDirect3DRMFrame2_SetColor(body, 0xff000080);
    frame(i & 1 ? "the frame's, unlit" : "the frame's, lit");
    IDirect3DRMMesh_SetGroupQuality(m, 0, i & 1 ? D3DRMRENDER_GOURAUD : D3DRMRENDER_UNLITFLAT);
    frame(" the other way");
    IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
    frame(" its own");
    IDirect3DRMMesh_SetGroupQuality(m, 0, i & 1 ? D3DRMRENDER_UNLITFLAT : D3DRMRENDER_GOURAUD);
    frame(" its own as at first");
    take(m);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\ODD.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# settings"); TRY("settings", settings_kept());
    line("# odd lists"); TRY("odd lists", odd_lists());
    line("# added"); TRY("added", added());
    line("# given"); TRY("given", given());
    light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
    light(D3DRMLIGHT_DIRECTIONAL, .8f, .8f, .8f, scene);
    line("# first"); TRY("first", first_renders());
    line("# alphas"); TRY("alphas", alphas());
    line("# ready"); TRY("ready", ready());
    line("# picks"); TRY("picks", picks_two());
    line("# state 29"); TRY("state", gloss());
    line("# bent"); TRY("bent", bent());
    line("# alike"); TRY("alike", alike());
    line("# from the disk"); TRY("disk", from_disk());
  }
  line("done");
  ExitProcess(0);
}
