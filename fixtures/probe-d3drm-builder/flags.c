/* Which other calls take back the render state 29 that a group keeps, a mesh
   whose groups lie on both sides of the view, and where a text file does
   without a field's semicolon, on Windows 98 SE. */
#define BUILDER_PART
#include "builder.c"

static IDirect3DRMMaterial *shiny;
static IDirect3DRMTexture3 *bitmap;

static DWORD state(DWORD s) {
  DWORD v = 0xdead;
  IDirect3DDevice2_GetRenderState(dev, s, &v);
  return v;
}
static void set_state(DWORD s, DWORD v) { IDirect3DDevice2_SetRenderState(dev, s, v); }
static void render(void) {
  IDirect3DRMViewport_Clear(view);
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
}
static void make_bitmap(void) {
  static BYTE pixels[64];
  static D3DRMPALETTEENTRY colors[256];
  static D3DRMIMAGE i;
  int k;
  for (k = 0; k < 64; ++k) pixels[k] = 1;
  colors[1].red = colors[1].green = colors[1].blue = 255;
  i.width = i.height = i.bytes_per_line = 8;
  i.aspectx = i.aspecty = 1; i.depth = 8; i.buffer1 = pixels;
  i.red_mask = i.green_mask = i.blue_mask = i.alpha_mask = 0xfc;
  i.palette_size = 256; i.palette = colors;
  line("texture=%08lx", IDirect3DRM3_CreateTexture(rm3, &i, &bitmap));
}
static void set_texture(IDirect3DRMMesh *m, int on) {
  IDirect3DRMTexture *t = NULL;
  if (on) IDirect3DRMTexture3_QueryInterface(bitmap, &IID_IDirect3DRMTexture, (void **)&t);
  IDirect3DRMMesh_SetGroupTexture(m, 0, t);
  if (t) IDirect3DRMTexture_Release(t);
}
/* A group drawn with a material, one step, and drawn without it. */
static void groups(void) {
  static const char *const what[] = {"nothing", "a texture", "a texture taken away", "a texture there and back",
                                     "the frame's look", "the frame's look, drawn", "a clone", "a clone, the mesh itself"};
  int i, k;
  for (i = 0; i < 8; ++i)
    for (k = 0; k < 2; ++k) {
      IDirect3DRMMesh *m = square(3, 10, 0), *copy = NULL;
      DWORD first, now;
      if (k) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
      if (i == 2) set_texture(m, 1);
      IDirect3DRMMesh_SetGroupMaterial(m, 0, shiny);
      put(m);
      render();
      first = state(29);
      IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
      switch (i) {
        case 1: set_texture(m, 1); break;
        case 2: set_texture(m, 0); break;
        case 3: set_texture(m, 1); set_texture(m, 0); break;
        case 4: case 5:
          IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMFRAME);
          IDirect3DRMFrame2_SetColor(body, 0xff000080);
          if (i == 5) { render(); line(" with the frame's %lu", state(29)); }
          IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
          break;
        case 6: case 7:
          line(" Clone=%08lx", IDirect3DRMMesh_Clone(m, 0, &IID_IDirect3DRMMesh, (void **)&copy));
          if (i == 6 && copy) { take(m); m = copy; put(m); }
          break;
      }
      set_state(29, 0);
      render();
      now = state(29);
      line("%s, %s: with a material %lu, without %lu", what[i], k ? "unlit" : "lit", first, now);
      take(m);
      if (i == 7 && copy) IDirect3DRMMesh_Release(copy);
    }
}
/* The same for a mesh builder in the scene. */
static void shown_builder(void) {
  static const char *const what[] = {"nothing", "SetColor", "SetQuality, the same", "SetPerspective", "SetTexture none",
                                     "Scale by 1", "GetVertexCount", "SetName"};
  int i;
  for (i = 0; i < 8; ++i) {
    IDirect3DRMMeshBuilder3 *b = fresh();
    DWORD first;
    line("%s: load=%08lx", what[i], load(b, as_text("Mesh { 4; -1.5;1.5;10.0;, 1.5;1.5;10.0;, 1.5;-1.5;10.0;, -1.5;-1.5;10.0;; "
                                                   "1; 4;0,1,2,3;; }\n", file), 0));
    IDirect3DRMMeshBuilder3_SetQuality(b, D3DRMRENDER_GOURAUD);
    IDirect3DRMMeshBuilder3_SetMaterial(b, (void *)shiny);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
    render();
    first = state(29);
    IDirect3DRMMeshBuilder3_SetMaterial(b, NULL);
    switch (i) {
      case 1: IDirect3DRMMeshBuilder3_SetColor(b, 0xff00ff00); break;
      case 2: IDirect3DRMMeshBuilder3_SetQuality(b, D3DRMRENDER_GOURAUD); break;
      case 3: IDirect3DRMMeshBuilder3_SetPerspective(b, TRUE); break;
      case 4: IDirect3DRMMeshBuilder3_SetTexture(b, NULL); break;
      case 5: IDirect3DRMMeshBuilder3_Scale(b, 1, 1, 1); break;
      case 6: IDirect3DRMMeshBuilder3_GetVertexCount(b); break;
#ifndef BUILTIN
      case 7: IDirect3DRMMeshBuilder3_SetName(b, "name"); break;
#endif
    }
    set_state(29, 0);
    render();
    line(" with a material %lu, without %lu", first, state(29));
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
    IDirect3DRMMeshBuilder3_Release(b);
  }
}
/* No group in the view, but the box around the mesh is. */
static void both_sides(void) {
  static unsigned face[] = {0, 1, 2, 3};
  int i, j;
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    D3DRMVERTEX v[4];
    D3DRMGROUPINDEX id;
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    IDirect3DRMMesh_AddGroup(m, 4, 1, 4, face, &id);
    for (j = 0; j < 4; ++j) { v[j].color = 0xff0000ff; v[j].normal.z = 1; if (i & 1) v[j].position.x -= 1000; }
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    for (j = 0; j < 4; ++j) v[j].position.x += i & 1 ? 2000 : 1000;
    IDirect3DRMMesh_SetVertices(m, id, 0, 4, v);
    IDirect3DRMMesh_SetGroupMaterial(m, 0, shiny);
    IDirect3DRMMesh_SetGroupMapping(m, 0, D3DRMMAP_WRAPU);
    /* The even ones lie on one side. */
    if (!(i & 1)) place(body, 1000, 0, 0, 1, 0);
    set_state(29, 0); set_state(5, 0); set_state(9, 0);
    put(m);
    render();
    line("%s: states 5=%lu 9=%lu 29=%lu", i & 1 ? "on both sides" : "on one side", state(5), state(9), state(29));
    /* Ready for light, or not: unlit in the view. */
    IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    place(body, i & 1 ? 1000 : 0, 0, 0, 1, 0);
    frame(" then unlit in the view");
    place(body, 0, 0, 0, 1, 0);
    take(m);
  }
}
/* Every vertex is past the view's right side, and a corner of the box around
   them is in the view: one group, or two that each lie outside. */
static void leaning(void) {
  static unsigned face[] = {0, 1, 2, 3};
  static const float at[][2] = {{7, 10}, {27, 50}};
  int i, j;
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    D3DRMVERTEX v[4], first[4];
    D3DRMGROUPINDEX id;
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    memcpy(first, v, sizeof v);
    if (i & 1) {
      IDirect3DRMMesh_AddGroup(m, 4, 1, 4, face, &id);
      for (j = 0; j < 4; ++j) { v[j].position.x += 10; first[j].position.x += 30; first[j].position.z = 50; }
      IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
      IDirect3DRMMesh_SetVertices(m, id, 0, 4, first);
    } else {
      /* Its left corners are near and its right ones far. */
      for (j = 0; j < 4; ++j) {
        int far_one = v[j].position.x > 0;
        v[j].position.x = at[far_one][0];
        v[j].position.z = at[far_one][1];
      }
      IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    }
    /* The last two are moved into the view, which shows that the states come. */
    if (i & 2) place(body, -15, 0, 0, 1, 0);
    set_state(9, 0);
    put(m);
    render();
    line("%s, %s: state 9=%lu", i & 1 ? "two groups" : "one group", i & 2 ? "in the view" : "past the side", state(9));
    place(body, 0, 0, 0, 1, 0);
    take(m);
  }
}
/* Drawn with light, in the frame's look with light or without, and then
   without light: the vertices' own colors, or their normals' bits. */
static void frames_look(void) {
  int i, j;
  for (i = 0; i < 6; ++i) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    D3DRMVERTEX v[4];
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    for (j = 0; j < 4; ++j) { v[j].color = 0xff0000ff; v[j].normal.z = 1; }
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    put(m);
    if (i & 1) render();
    IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMFRAME);
    IDirect3DRMFrame2_SetColor(body, 0xff000080);
    if (i & 4) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    if (i > 1) render();
    IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    line("%s, %s", i & 1 ? "its own look first" : "not drawn", i < 2 ? "no frame's look" : i < 4 ? "the frame's, lit" : "the frame's, unlit");
    frame(" then unlit");
    take(m);
  }
}
#define TWO "4; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;, 1.0;1.0;0.0;; 2; 3;0,1,2;, 3;2,1,3;;\n"
#define OWN "template One { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e01> FLOAT v; }\n" \
            "template Two { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e02> One a; One b; }\n" \
            "template Name { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e03> STRING s; }\n" \
            "template Names { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e04> Name a; Name b; }\n" \
            "template Pair { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e05> DWORD x; DWORD y; }\n" \
            "template Pairs { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e06> Pair a; Pair b; }\n" \
            "template Single { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e07> DWORD n; }\n" \
            "template Mixed { <6a1b5d10-3c52-4b0e-9d4e-5a6b7c8d9e08> Single a; DWORD b; Single c; }\n"
#define AFTER "Mesh { " TWO "}\n"
#define WRAPS(t) "Mesh { " TWO "MeshFaceWraps { " t " } }\n"
/* Semicolons that a text file has, lacks or has too many of. */
static void semicolons(void) {
  static const char *const c[][2] = {
    {"wraps 1;1;0;;;", WRAPS("1; 1;0;;;")}, {"wraps 1;1;0;;", WRAPS("1; 1;0;;")}, {"wraps 1;1;0;", WRAPS("1; 1;0;")},
    {"wraps 1;1;;0;;;", WRAPS("1; 1;;0;;;")}, {"wraps 1;1;;0;;;;", WRAPS("1; 1;;0;;;;")},
    {"wraps 2;1;0;,0;1;;;", WRAPS("2; 1;0;, 0;1;;;")}, {"wraps 2;1;0;;,0;1;;;", WRAPS("2; 1;0;;, 0;1;;;")},
    {"wraps 2;1;0;,0;1;;", WRAPS("2; 1;0;, 0;1;;")}, {"wraps 2;1;;0;;,0;;1;;;", WRAPS("2; 1;;0;;, 0;;1;;;")},
    {"own, nothing", OWN AFTER}, {"own, one", OWN "One { 1.0; }\n" AFTER}, {"own, one ;;", OWN "One { 1.0;; }\n" AFTER},
    {"own, two", OWN "Two { 1.0;2.0; }\n" AFTER}, {"own, two ;;", OWN "Two { 1.0;2.0;; }\n" AFTER},
    {"own, two ;; ;;", OWN "Two { 1.0;;2.0;; }\n" AFTER}, {"own, only one of two", OWN "Two { 1.0; }\n" AFTER},
    {"own, names", OWN "Names { \"a\";\"b\"; }\n" AFTER}, {"own, names ;;", OWN "Names { \"a\";;\"b\";; }\n" AFTER},
    {"own, pairs", OWN "Pairs { 1;2;3;4; }\n" AFTER}, {"own, pairs ;;", OWN "Pairs { 1;2;;3;4;; }\n" AFTER},
    {"own, pairs, the last ;;", OWN "Pairs { 1;2;3;4;; }\n" AFTER},
    {"own, mixed", OWN "Mixed { 1;2;3; }\n" AFTER}, {"own, mixed ;;", OWN "Mixed { 1;;2;3;; }\n" AFTER},
  };
  int i;
  for (i = 0; i < (int)(sizeof c / sizeof *c); ++i) {
    IDirect3DRMMeshBuilder3 *b = fresh();
    HRESULT hr = 0xdead;
    TRY("load", hr = load(b, as_text(c[i][1], file), 0));
    line("%s=%08lx, faces %d", c[i][0], hr, IDirect3DRMMeshBuilder3_GetFaceCount(b));
    if (i < 9) TRY("mesh", mesh_of(b));
    IDirect3DRMMeshBuilder3_Release(b);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\FLAGS.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    IDirect3DRM3_CreateMaterial(rm3, 5, (void *)&shiny);
    light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
    light(D3DRMLIGHT_DIRECTIONAL, .8f, .8f, .8f, scene);
    make_bitmap();
    line("# semicolons"); TRY("semicolons", semicolons());
    line("# both sides"); TRY("both sides", both_sides());
    line("# groups"); TRY("groups", groups());
    line("# builder"); TRY("builder", shown_builder());
    line("# leaning"); TRY("leaning", leaning());
    line("# frame's look"); TRY("frame's look", frames_look());
  }
  line("done");
  ExitProcess(0);
}
