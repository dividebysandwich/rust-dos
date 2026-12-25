/* What takes back render state 29 as Retained Mode keeps it, which states
   groups outside the view change, and what a decal and a Render without a
   group do, on Windows 98 SE. */
#define BUILDER_PART
#include "builder.c"

static IDirect3DRMMesh *sheet;
static IDirect3DRMMaterial *shiny;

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
/* Wraps, perspective, fill and shade modes, highlights, filters, blending. */
static void log_states(const char *tag) {
  static const DWORD s[] = {4, 5, 6, 8, 9, 17, 18, 19, 20, 27, 29, 41};
  char t[200];
  int i, n = wsprintfA(t, "%s:", tag);
  for (i = 0; i < 12; ++i) n += wsprintfA(t + n, " %lu=%lu", s[i], state(s[i]));
  line("%s", t);
}
static void look_up(void) {
  IDirect3DRMPickedArray *a = NULL;
  IDirect3DRMViewport_Pick(view, 320, 240, &a);
  if (a) IDirect3DRMPickedArray_Release(a);
}
static const char *const NAMES[] = {
    "nothing", "a pick", "the projection", "a viewport", "4 buffers", "a second device", "render mode 1 and 0",
    "a pick in mode 1", "a pick without light", "a pick of points", "a new group and a pick", "the frame moved and back",
    "the camera moved and back", "a frame among the visuals", "the program's 0", "the second device's Render",
    "the device's quality", "GetDevices", "out of the view", "nothing shown", "the program's 0, nothing shown"};
static void step(int i) {
  static unsigned face[] = {0, 1, 2};
  IDirect3DRMViewport *v = NULL;
  IDirect3DRMDevice2 *other = NULL;
  IDirect3DRMFrame2 *f = NULL;
  IDirect3DRMDeviceArray *list = NULL;
  D3DRMVERTEX at[4];
  D3DRMGROUPINDEX id;
  switch (i) {
    case 1: look_up(); break;
    case 2:
      IDirect3DRMViewport_SetProjection(view, D3DRMPROJECT_ORTHOGRAPHIC);
      look_up();
      IDirect3DRMViewport_SetProjection(view, D3DRMPROJECT_PERSPECTIVE);
      break;
    case 3:
      IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 64, 64, &v);
      if (v) IDirect3DRMViewport_Release(v);
      break;
    case 4: IDirect3DRMDevice2_SetBufferCount(rdev, 4); break;
    case 5: case 15:
      if (IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &other)) break;
      if (i == 15 && !IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)other, (IDirect3DRMFrame *)cam, 0, 0, 64, 64, &v)) {
        IDirect3DRMViewport_Render(v, (IDirect3DRMFrame *)scene);
        IDirect3DRMViewport_Release(v);
      }
      IDirect3DRMDevice2_Release(other);
      break;
    case 6: IDirect3DRMDevice2_SetRenderMode(rdev, 1); IDirect3DRMDevice2_SetRenderMode(rdev, 0); break;
    case 7:
      IDirect3DRMDevice2_SetRenderMode(rdev, 1);
      IDirect3DRMMesh_SetGroupColor(sheet, 0, 0x00ffffff);
      look_up();
      IDirect3DRMMesh_SetGroupColor(sheet, 0, 0xffffffff);
      IDirect3DRMDevice2_SetRenderMode(rdev, 0);
      break;
    case 8: case 9:
      IDirect3DRMMesh_SetGroupQuality(sheet, 0, i == 8 ? D3DRMRENDER_UNLITFLAT : D3DRMSHADE_GOURAUD | D3DRMLIGHT_ON | D3DRMFILL_POINTS);
      look_up();
      IDirect3DRMMesh_SetGroupQuality(sheet, 0, D3DRMRENDER_GOURAUD);
      break;
    case 10:
      IDirect3DRMMesh_GetVertices(sheet, 0, 0, 4, at);
      IDirect3DRMMesh_AddGroup(sheet, 4, 1, 3, face, &id);
      IDirect3DRMMesh_SetVertices(sheet, id, 0, 4, at);
      look_up();
      break;
    case 11: place(body, 0, 0, 20, 1, 0); look_up(); place(body, 0, 0, 0, 1, 0); break;
    case 12: place(cam, 5, 0, 0, 1, 0); look_up(); place(cam, 0, 0, 0, 1, 0); break;
    case 13:
      IDirect3DRM2_CreateFrame(rm, NULL, &f);
      IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)f);
      look_up();
      IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)f);
      IDirect3DRMFrame2_Release(f);
      break;
    case 14: set_state(29, 0); break;
    case 16: IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_FLAT); IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD); break;
    case 17:
      IDirect3DRM2_GetDevices(rm, &list);
      if (list) IDirect3DRMDeviceArray_Release(list);
      break;
    case 18: place(body, 1000, 0, 0, 1, 0); render(); place(body, 0, 0, 0, 1, 0); break;
    case 19: case 20:
      IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)sheet);
      if (i == 20) set_state(29, 0);
      render();
      line(" shown nothing, state %lu", state(29));
      IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)sheet);
      break;
  }
}
/* A picture with a material, one step, and pictures without a material. */
static void steps(void) {
  int i;
  for (i = 0; i <= 20; ++i) {
    DWORD first, after;
    sheet = square(3, 10, 0);
    put(sheet);
    IDirect3DRMMesh_SetGroupMaterial(sheet, 0, shiny);
    render();
    first = state(29);
    step(i);
    after = state(29);
    IDirect3DRMMesh_SetGroupMaterial(sheet, 0, NULL);
    render();
    line("%s: drawn %lu, after it %lu, lit without a material %lu", NAMES[i], first, after, state(29));
    set_state(29, 0);
    render();
    line(" the program's 0, again %lu", state(29));
    /* The same step with the highlights off. */
    IDirect3DRMMesh_SetGroupQuality(sheet, 0, D3DRMRENDER_UNLITFLAT);
    render();
    line(" unlit %lu", state(29));
    take(sheet);
  }
}
/* What makes a group without its material turn the highlights off: one call
   between two pictures, before or after the material is taken away. */
static void calls(void) {
  static const char *const what[] = {"no call", "SetGroupColor", "SetGroupQuality, the same", "SetGroupQuality there and back",
                                     "SetVertices", "AddGroup", "SetGroupMapping", "SetGroupTexture", "Translate", "Scale",
                                     "SetGroupMaterial none twice", "SetGroupColor, the same", "taken away and shown again"};
  static unsigned face[] = {0, 1, 2};
  char tag[100];
  int i, k;
  for (i = 0; i < 13; ++i)
    for (k = 0; k < 4; ++k) {
      IDirect3DRMMesh *m = square(3, 10, 0);
      D3DRMVERTEX v[4];
      D3DRMGROUPINDEX id;
      DWORD first, now;
      if (k & 2) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
      IDirect3DRMMesh_SetGroupMaterial(m, 0, shiny);
      put(m);
      render();
      first = state(29);
      if (k & 1) IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
      switch (i) {
        case 1: IDirect3DRMMesh_SetGroupColor(m, 0, 0xff00ff00); break;
        case 2: IDirect3DRMMesh_SetGroupQuality(m, 0, k & 2 ? D3DRMRENDER_UNLITFLAT : D3DRMRENDER_GOURAUD); break;
        case 3:
          IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_FLAT);
          IDirect3DRMMesh_SetGroupQuality(m, 0, k & 2 ? D3DRMRENDER_UNLITFLAT : D3DRMRENDER_GOURAUD);
          break;
        case 4: IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v); IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v); break;
        case 5: IDirect3DRMMesh_AddGroup(m, 3, 1, 3, face, &id); break;
        case 6: IDirect3DRMMesh_SetGroupMapping(m, 0, D3DRMMAP_PERSPCORRECT); break;
        case 7: IDirect3DRMMesh_SetGroupTexture(m, 0, NULL); break;
        case 8: IDirect3DRMMesh_Translate(m, 0, 0, 1); break;
        case 9: IDirect3DRMMesh_Scale(m, 1, 1, 1); break;
        case 10: IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL); IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL); break;
        case 11: IDirect3DRMMesh_SetGroupColor(m, 0, IDirect3DRMMesh_GetGroupColor(m, 0)); break;
        case 12: IDirect3DRMMesh_AddRef(m); take(m); put(m); break;
      }
      now = state(29);
      if (!(k & 1)) IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
      render();
      wsprintfA(tag, "%s, %s, %s the material went: drawn %lu, after it %lu", what[i], k & 2 ? "unlit" : "lit",
                k & 1 ? "after" : "before", first, now);
      line("%s, then %lu", tag, state(29));
      render();
      line(" again %lu", state(29));
      take(m);
    }
}
/* Render without anything to show after one with a material, with a Lock
   between them or without one. */
static void empty(void) {
  int k;
  for (k = 0; k < 6; ++k) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    if (k & 1) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    IDirect3DRMMesh_SetGroupMaterial(m, 0, shiny);
    put(m);
    if (k & 2) frame("shown"); else render();
    line("%d: drawn %lu", k, state(29));
    if (k & 4) place(body, 1000, 0, 0, 1, 0); else IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
    line(" gone %lu", state(29));
    render();
    line(" nothing drawn %lu", state(29));
    render();
    line(" again %lu", state(29));
    set_state(29, 1); render(); line(" the program's 1, %lu", state(29));
    set_state(29, 0); render(); line(" the program's 0, %lu", state(29));
    if (k & 4) { place(body, 0, 0, 0, 1, 0); take(m); } else IDirect3DRMMesh_Release(m);
  }
}
/* A group outside the view, alone or in a mesh with one inside it. */
static void outside(void) {
  static const float at[][3] = {{1000, 0, 0}, {0, 0, -30}, {0, 0, 2000}};
  static const D3DRMRENDERQUALITY q[] = {D3DRMRENDER_GOURAUD, D3DRMRENDER_UNLITFLAT, D3DRMRENDER_WIREFRAME,
                                         D3DRMSHADE_GOURAUD | D3DRMLIGHT_ON | D3DRMFILL_POINTS};
  static unsigned face[] = {0, 1, 2, 3};
  char tag[80];
  int i, k, j;
  for (k = 0; k < 4; ++k) {
    for (i = 0; i < 3; ++i) {
      IDirect3DRMMesh *before = square(1, 10, 0), *m = square(3, 10, 0);
      put(before);
      render();
      log_states("a plain one");
      take(before);
      IDirect3DRMMesh_SetGroupMaterial(m, 0, shiny);
      IDirect3DRMMesh_SetGroupMapping(m, 0, D3DRMMAP_WRAPU | D3DRMMAP_WRAPV | D3DRMMAP_PERSPCORRECT);
      IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ffffff);
      IDirect3DRMMesh_SetGroupQuality(m, 0, q[k]);
      place(body, at[i][0], at[i][1], at[i][2], 1, 0);
      put(m);
      render();
      wsprintfA(tag, " quality %lx, outside %d", (DWORD)q[k], i);
      log_states(tag);
      place(body, 0, 0, 0, 1, 0);
      render();
      log_states(" inside");
      take(m);
    }
    for (i = 0; i < 2; ++i) {
      /* The group outside is the mesh's last, or its first. */
      IDirect3DRMMesh *before = square(1, 10, 0), *m = square(3, 10, 0);
      D3DRMVERTEX v[4];
      D3DRMGROUPINDEX id, out;
      put(before);
      render();
      take(before);
      IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
      IDirect3DRMMesh_AddGroup(m, 4, 1, 4, face, &id);
      IDirect3DRMMesh_SetVertices(m, id, 0, 4, v);
      out = i ? 0 : id;
      for (j = 0; j < 4; ++j) v[j].position.x += 1000;
      IDirect3DRMMesh_SetVertices(m, out, 0, 4, v);
      IDirect3DRMMesh_SetGroupMaterial(m, out, shiny);
      IDirect3DRMMesh_SetGroupMapping(m, out, D3DRMMAP_WRAPU | D3DRMMAP_WRAPV | D3DRMMAP_PERSPCORRECT);
      IDirect3DRMMesh_SetGroupColor(m, out, 0x80ffffff);
      IDirect3DRMMesh_SetGroupQuality(m, out, q[k]);
      put(m);
      render();
      wsprintfA(tag, " quality %lx, the %s group is outside", (DWORD)q[k], i ? "first" : "last");
      log_states(tag);
      take(m);
    }
  }
}
/* Whether a group that is outside is made ready for its light: unlit after
   it was only seen outside, or not at all. */
static void readied(void) {
  static const char *const how[] = {"never drawn", "drawn", "drawn outside", "outside beside one inside"};
  int i, j;
  char tag[80];
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    D3DRMVERTEX v[4];
    D3DRMGROUPINDEX id;
    static unsigned face[] = {0, 1, 2, 3};
    put(m);
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    for (j = 0; j < 4; ++j) { v[j].color = 0xff0000ff; v[j].normal.z = 1; }
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    if (i == 1) render();
    if (i == 2) { place(body, 1000, 0, 0, 1, 0); render(); place(body, 0, 0, 0, 1, 0); }
    if (i == 3) {
      for (j = 0; j < 4; ++j) v[j].position.x += 1000;
      IDirect3DRMMesh_AddGroup(m, 4, 1, 4, face, &id);
      IDirect3DRMMesh_SetVertices(m, id, 0, 4, v);
      place(body, -1000, 0, 0, 1, 0);
      render();
      place(body, 0, 0, 0, 1, 0);
    }
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    wsprintfA(tag, "%s, then unlit", how[i]);
    frame(tag);
    take(m);
  }
}
/* A decal's states, and render mode 1 with nothing to draw. */
static void others(void) {
  static BYTE pixels[64];
  static D3DRMPALETTEENTRY colors[256];
  static D3DRMIMAGE i;
  IDirect3DRMTexture3 *t = NULL;
  IDirect3DRMMesh *m = square(3, 10, 0);
  int k;
  for (k = 0; k < 64; ++k) pixels[k] = 1;
  colors[1].red = colors[1].green = colors[1].blue = 255;
  i.width = i.height = i.bytes_per_line = 8;
  i.aspectx = i.aspecty = 1; i.depth = 8; i.buffer1 = pixels;
  i.red_mask = i.green_mask = i.blue_mask = i.alpha_mask = 0xfc;
  i.palette_size = 256; i.palette = colors;
  IDirect3DRM3_CreateTexture(rm3, &i, &t);
  IDirect3DRMTexture3_SetDecalOrigin(t, 4, 4);
  IDirect3DRMTexture3_SetDecalSize(t, 6, 6);
  for (k = 0; k < 2; ++k) {
    IDirect3DRMMesh_SetGroupMaterial(m, 0, k ? shiny : NULL);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    put(m);
    render();
    log_states(k ? "a group with a material" : "one without, unlit");
    IDirect3DRMMesh_AddRef(m);
    take(m);
    place(body, 0, 0, 10, 1, 0);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t);
    render();
    log_states(" then a decal");
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t);
    place(body, 0, 0, 0, 1, 0);
  }
  set_state(19, 2); set_state(20, 1);
  IDirect3DRMDevice2_SetRenderMode(rdev, 1);
  log_states("mode 1 set");
  render();
  log_states("mode 1, nothing drawn");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  put(m);
  place(body, 1000, 0, 0, 1, 0);
  render();
  log_states("mode 1, one outside");
  place(body, 0, 0, 0, 1, 0);
  render();
  log_states("mode 1, a plain one");
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\KEEPS.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    IDirect3DRM3_CreateMaterial(rm3, 5, (void *)&shiny);
    light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
    light(D3DRMLIGHT_DIRECTIONAL, .8f, .8f, .8f, scene);
    line("# others"); TRY("others", others());
    line("# outside"); TRY("outside", outside());
    line("# readied"); TRY("readied", readied());
    line("# calls"); TRY("calls", calls());
    line("# empty"); TRY("empty", empty());
    line("# steps"); TRY("steps", steps());
  }
  line("done");
  ExitProcess(0);
}
