/* When a group that is see-through in its color blends: each render mode on
   a device of its own, modes that follow each other, and several devices of
   Retained Mode on one of Direct3D, on Windows 98 SE. */
#define BUILDER_PART
#include "builder.c"

static IDirect3DRMDevice2 *first_device;
static IDirect3DRMViewport *first_view;

/* Another device of Retained Mode, with a view of its own, for `shot`. */
static HRESULT other_device(void) {
  HRESULT hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &rdev);
  if (hr) return hr;
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRMDevice2_SetDither(rdev, FALSE);
  return IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &view);
}
static void first_again(void) {
  if (view != first_view) IDirect3DRMViewport_Release(view);
  if (rdev != first_device) IDirect3DRMDevice2_Release(rdev);
  view = first_view;
  rdev = first_device;
}
static DWORD state(DWORD s) {
  DWORD v = 0xdead;
  IDirect3DDevice2_GetRenderState(dev, s, &v);
  return v;
}
static void factors(DWORD from, DWORD to) {
  IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_SRCBLEND, from);
  IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_DESTBLEND, to);
}
/* A square before the blue background, new for this picture, and the render
   states 27 (blending), 19 and 20 (its two factors) and 41 (color keys). */
static void shot_of(const char *tag, DWORD color) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  char t[160];
  IDirect3DRMMesh_SetGroupColor(m, 0, color);
  put(m);
  IDirect3DRMViewport_Clear(view);
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  wsprintfA(t, "%s, mode %lx, states %lu %lu %lu %lu:", tag, IDirect3DRMDevice2_GetRenderMode(rdev), state(27), state(19), state(20), state(41));
  sample(t);
  take(m);
}
static void shot(const char *tag) { shot_of(tag, 0x80ff0000); }
/* Solid groups with and without a texture, by their vertices' alpha. */
static void vertices_alpha(IDirect3DRMTexture3 *t) {
  char tag[80];
  int k, j;
  for (k = 0; k < 16; ++k) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    D3DRMVERTEX v[4];
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    for (j = 0; j < 4; ++j) v[j].color = k & 1 ? 0x40ffffff : 0xffffffff;
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    if (k & 2) IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
    if (k & 4) IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    factors(5, 6);
    IDirect3DRMDevice2_SetRenderMode(rdev, k & 8 ? 1 : 0);
    put(m);
    IDirect3DRMViewport_Clear(view);
    IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
    wsprintfA(tag, "%s, %s, vertices %s, mode %d, states %lu %lu %lu %lu:", k & 2 ? "textured" : "plain",
              k & 4 ? "unlit" : "lit", k & 1 ? "40" : "ff", k >> 3, state(27), state(19), state(20), state(41));
    sample(tag);
    take(m);
  }
}
/* A texture with a color key, or as a decal among the frame's visuals. */
static void keyed(void) {
  static BYTE pixels[64];
  static D3DRMPALETTEENTRY colors[256];
  static D3DRMIMAGE i;
  IDirect3DRMTexture3 *t = NULL;
  char tag[80];
  int k;
  for (k = 0; k < 64; ++k) pixels[k] = (k & 7) >= 4;
  colors[1].red = colors[1].green = colors[1].blue = 255;
  i.width = i.height = i.bytes_per_line = 8;
  i.aspectx = i.aspecty = 1; i.depth = 8; i.buffer1 = pixels;
  i.red_mask = i.green_mask = i.blue_mask = i.alpha_mask = 0xfc;
  i.palette_size = 256; i.palette = colors;
  IDirect3DRM3_CreateTexture(rm3, &i, &t);
  vertices_alpha(t);
  IDirect3DRMTexture3_SetDecalOrigin(t, 4, 4);
  IDirect3DRMTexture3_SetDecalSize(t, 6, 6);
  for (k = 0; k < 16; ++k) {
    IDirect3DRMMesh *m = square(3, 10, 0);
    D3DRMVERTEX v[4];
    int j;
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    for (j = 0; j < 4; ++j) v[j].color = 0x40ffffff;
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    IDirect3DRMTexture3_SetDecalTransparency(t, k & 1);
    IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    if (k & 2) factors(5, 6); else factors(2, 1);
    IDirect3DRMDevice2_SetRenderMode(rdev, k & 4 ? 1 : 0);
    place(body, 0, 0, k & 8 ? 10 : 0, 1, 0);
    if (k & 8) IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t); else put(m);
    IDirect3DRMViewport_Clear(view);
    IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
    wsprintfA(tag, "%s, key %d, factors %s, mode %d, states %lu %lu %lu %lu:", k & 8 ? "decal" : "group", k & 1,
              k & 2 ? "5 6" : "2 1", k >> 2 & 1, state(27), state(19), state(20), state(41));
    sample(tag);
    if (k & 8) { IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t); IDirect3DRMMesh_Release(m); } else take(m);
  }
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  factors(2, 1);
}
static void set_mode(DWORD m) { IDirect3DRMDevice2_SetRenderMode(rdev, m); }

/* The first two sections are before and after a mode was set. */
static void whose(void) {
  shot_of("solid", 0xffff0000);
  shot("half red");
  factors(5, 6); shot(" the program's 5 and 6");
  shot(" once more");
  shot_of(" solid", 0xffff0000);
  factors(2, 1); shot(" the program's 2 and 1");
  factors(2, 2); shot(" the program's 2 and 2");
  shot_of(" solid", 0xffff0000);
  IDirect3DDevice2_SetRenderState(dev, 27, 0); shot(" 27 off");
  factors(2, 1); shot(" back");
}
static void whose_with_modes(void) {
  set_mode(1); shot("mode 1");
  factors(2, 1); shot(" the program's 2 and 1");
  shot_of(" solid", 0xffff0000);
  shot(" half red");
  set_mode(0); shot(" mode 0");
  factors(2, 1); shot(" the program's 2 and 1");
  shot_of(" solid", 0xffff0000);
  factors(2, 1); set_mode(4); shot("mode 4 after 2 and 1");
  set_mode(0); shot_of(" mode 0, solid", 0xffff0000);
  factors(2, 1); shot(" half red after 2 and 1");
}
static void alone(void) {
  static const DWORD mode[] = {1, 2, 3, 4, 5, 6, 8, 16, 32, 33, 64, 0x80000000};
  char t[60];
  int i, k;
  for (i = 0; i < 12; ++i)
    for (k = 0; k < 2; ++k) {
      if (other_device()) { line("no device"); return; }
      factors(2, 1);
      wsprintfA(t, "%08lx%s", mode[i], k ? ", drawn in mode 0 before" : "");
      if (k) shot("new");
      set_mode(mode[i]);
      shot(t);
      shot(" again");
      set_mode(0);
      shot(" 0 after it");
      set_mode(0);
      shot(" 0 again");
      set_mode(32);
      shot(" then 32");
      first_again();
    }
}
/* Mode 3, in which a see-through group doesn't show at once. */
static void sorted(void) {
  static const DWORD mode[] = {3, 7, 0x23, 1};
  IDirect3DRMMesh *far_one = square(6, 20, 0), *m = square(3, 10, 0), *n = square(1, 8, 0);
  int i;
  IDirect3DRMMesh_SetGroupColor(far_one, 0, 0xff00ff00);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0x800000ff);
  for (i = 0; i < 4; ++i) {
    if (other_device()) return;
    factors(2, 1);
    set_mode(mode[i]);
    line("mode %lx", mode[i]);
    shot_of("solid", 0xffff0000);
    shot("half red");
    IDirect3DRMDevice2_Update(rdev);
    sample(" after Update");
    put(m);
    IDirect3DRMViewport_Clear(view);
    IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
    sample("one Render");
    IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
    sample(" two");
    put(far_one);
    frame("before a solid one");
    put(n);
    frame("two see-through ones");
    IDirect3DRMMesh_AddRef(m); take(m); put(m);
    frame(" in the other order");
    IDirect3DRMMesh_AddRef(m); take(m);
    IDirect3DRMMesh_AddRef(n); take(n);
    IDirect3DRMMesh_AddRef(far_one); take(far_one);
    first_again();
  }
  IDirect3DRMMesh_Release(m); IDirect3DRMMesh_Release(n); IDirect3DRMMesh_Release(far_one);
}
/* A mode that is set and taken back before anything is drawn. */
static void not_drawn(void) {
  other_device();
  factors(2, 1);
  set_mode(1); set_mode(0);
  shot("1 and 0 before the first picture");
  first_again();
  factors(2, 1);
  other_device();
  shot("the next device");
  set_mode(0);
  shot(" 0 set");
  first_again();
  shot("the first device");
}
/* What takes the blending back, if anything does. */
static void taken_back(void) {
  IDirect3DRMViewport *seen = NULL;
  other_device();
  set_mode(1); shot("mode 1"); set_mode(0); shot(" 0");
  IDirect3DDevice2_SetRenderState(dev, 27, 0);
  shot(" the program's 27 off");
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_FLAT); shot(" flat");
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD); shot(" gouraud");
  IDirect3DRMDevice2_SetShades(rdev, 16); shot(" shades");
  IDirect3DRMDevice2_SetTextureQuality(rdev, D3DRMTEXTURE_LINEAR); shot(" texture quality");
  IDirect3DRMDevice2_SetBufferCount(rdev, 2); shot(" buffers");
  IDirect3DRMDevice2_Update(rdev); shot(" update");
  if (!IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &seen)) {
    IDirect3DRMViewport_Release(view);
    view = seen;
    shot(" a new view");
  }
  /* Another device while this one lives. */
  {
    IDirect3DRMDevice2 *mine = rdev;
    IDirect3DRMViewport *my_view = view;
    other_device();
    shot("a device beside it");
    first_again();
    rdev = mine; view = my_view;
    shot(" this one after that");
    first_again();
  }
}
/* A material's alpha and a mesh that was blended before. */
static void one_mesh(void) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  static const DWORD mode[] = {0, 1, 0, 8, 0};
  char t[60];
  int i;
  other_device();
  IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ff0000);
  put(m);
  for (i = 0; i < 5; ++i) {
    set_mode(mode[i]);
    wsprintfA(t, "one mesh, mode %lu", mode[i]);
    frame(t);
  }
  first_again();
  other_device();
  frame("the mesh on a new device");
  first_again();
  take(m);
}
/* The first device, once others were made and released. */
static void first_one(void) {
  shot("others were made");
  set_mode(8); shot("8"); set_mode(0); shot(" 0");
  set_mode(1); shot("1"); set_mode(0); shot(" 0");
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\MODES.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    first_device = rdev;
    first_view = view;
    light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
    IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
    shot("the first picture");
    line("# whose"); TRY("whose", whose());
    line("# with modes"); TRY("with modes", whose_with_modes());
    line("# alone"); TRY("alone", alone());
    line("# sorted"); TRY("sorted", sorted());
    line("# not drawn"); TRY("not drawn", not_drawn());
    line("# back"); TRY("back", taken_back());
    line("# one mesh"); TRY("one mesh", one_mesh());
    line("# keyed"); TRY("keyed", keyed());
    line("# the first device"); TRY("first", first_one());
  }
  line("done");
  ExitProcess(0);
}
