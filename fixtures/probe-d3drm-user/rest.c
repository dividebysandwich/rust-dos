/* What user.c, states.c and ticks.c leave open, on Windows 98 SE: the
   result of a Render whose function fails, what a mesh with a texture and
   one out of the view do to the states, the depth buffer in a Tick, how far
   it clears for other shapes, two scenes, a function that gives everything
   up, and files that are damaged. On top of ticks.c. */
#define TICKS_PART
#include "ticks.c"

static const int logged[] = {1, 4, 7, 8, 9, 14, 17, 18, 19, 20, 21, 22, 23, 27, 28, 29, 41};
static void few(const char *tag) {
  int i;
  fprintf(out, "    %s", tag);
  for (i = 0; i < (int)(sizeof logged / sizeof *logged); ++i) {
    DWORD v = 0xdeadbeef;
    IDirect3DDevice2_GetRenderState(dev, logged[i], &v);
    fprintf(out, " %d=%lx", logged[i], logged[i] == 1 ? v != 0 : v);
  }
  fputc('\n', out);
  out_flush();
}
/* What a visual's function does. */
enum { LOGS = 1, LEAVES, FAILS, REFUSES, QUIET, LIGHT_OUT, GIVES_UP, DRAWS, PRIMITIVE };
static D3DRENDERSTATETYPE left_state;
static DWORD left_value;
static HRESULT error;
static IDirect3DRMLight *lamp;
static int CDECL does(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  int what = (int)arg & 0xff, id = (int)arg >> 8;
  if (id) line("  %d why=%d view=%d", id, (int)why, p == view);
  if (why == D3DRMUSERVISUAL_CANSEE) return what == REFUSES ? (int)error : 1;
  switch (what) {
  case LOGS: few("states"); break;
  case LEAVES: if (left_state) IDirect3DDevice2_SetRenderState(dev, left_state, left_value); break;
  case FAILS: return error;
  case LIGHT_OUT: LOG("  light=%08lx", IDirect3DRMLight_SetColorRGB(lamp, 0, 0, 0)); break;
  case DRAWS: { HRESULT hr = quad(d, p, 0xffff0000, 0.f); if (hr) line("  draws=%08lx", hr); break; }
  case GIVES_UP: LOG("  view=%lu device=%lu", IDirect3DRMViewport_Release(p), IDirect3DRMDevice2_Release(rdev)); break;
  case PRIMITIVE: {
    static D3DTLVERTEX t[3];
    t[0].sx = 300; t[0].sy = 200; t[1].sx = 340; t[1].sy = 200; t[2].sx = 320; t[2].sy = 280;
    t[0].rhw = t[1].rhw = t[2].rhw = 1;
    TRY("  DrawPrimitive", LOG("  DrawPrimitive=%08lx", IDirect3DDevice2_DrawPrimitive(dev, D3DPT_TRIANGLELIST, D3DVT_TLVERTEX, t, 3, 0)));
    break; }
  }
  return 0;
}
static IDirect3DRMUserVisual *doer(int what, int id) {
  IDirect3DRMUserVisual *v = NULL;
  IDirect3DRM_CreateUserVisual(first, does, (void *)(what | id << 8), &v);
  return v;
}
static IDirect3DRMTexture *checks(void) {
  IDirect3DRMTexture *t = NULL;
  int i;
  for (i = 0; i < 64; ++i) tex[i] = 1 + ((i & 7) >= 4) + 2 * (i >= 32);
  pal[1].red = 255; pal[2].green = 255; pal[3].blue = 255;
  pal[4].red = pal[4].green = pal[4].blue = 255;
  memset(&image, 0, sizeof image);
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  IDirect3DRM_CreateTexture(first, &image, &t);
  return t;
}

static void results(void) {
  static const HRESULT all[] = {1, -1, DDERR_GENERIC, D3DRMERR_BADVALUE};
  static const char *const tags[] = {"alone", "after a mesh", "after a visual", "after a mesh and a visual", "before a visual",
    "CANSEE gives it"};
  IDirect3DRMMesh *m = square(1, 10, 0);
  IDirect3DRMUserVisual *f = doer(FAILS, 1), *q = doer(QUIET, 2), *r = doer(REFUSES, 3);
  int i, k;
  for (k = 0; k < 6; ++k) {
    if (k == 1 || k == 3) ADD(body, m);
    if (k == 2 || k == 3) ADD(body, q);
    ADD(body, k == 5 ? r : f);
    if (k == 4) ADD(body, q);
    for (i = 0; i < 4; ++i) {
      error = all[i];
      LOG("%s", (DWORD)tags[k]);
      LOG(" %08lx: Clear=%08lx Render=%08lx", error, IDirect3DRMViewport_Clear(view), IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene));
      LOG(" Tick=%08lx", IDirect3DRM_Tick(first, 0.f));
      LOG(" EndScene=%08lx", IDirect3DDevice2_EndScene(dev));
    }
    DEL(body, k == 5 ? r : f); DEL(body, q); DEL(body, m);
  }
}
static void textured(void) {
  static const DWORD s[][2] = {
    {D3DRENDERSTATE_TEXTUREMAPBLEND, 1}, {D3DRENDERSTATE_TEXTUREMAPBLEND, 3}, {D3DRENDERSTATE_TEXTUREMAPBLEND, 7},
    {D3DRENDERSTATE_TEXTUREMAG, 2}, {D3DRENDERSTATE_TEXTUREMIN, 2}, {D3DRENDERSTATE_TEXTUREMIN, 5},
    {D3DRENDERSTATE_CULLMODE, 1}, {D3DRENDERSTATE_SRCBLEND, 1}, {D3DRENDERSTATE_TEXTUREHANDLE, 0}};
  IDirect3DRMMesh *m = square(1.4f, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
  IDirect3DRMTexture *t = checks();
  int i;
  IDirect3DRMMesh_SetGroupTexture(m, 0, t);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, 1, 0);
  ADD(body, doer(LEAVES, 0)); ADD(body, doer(LOGS, 0)); ADD(body, m); ADD(body, doer(LOGS, 0));
  frame("textured, nothing left");
  few("outside");
  for (i = 0; i < (int)(sizeof s / sizeof *s); ++i) {
    DWORD was = 0;
    IDirect3DDevice2_GetRenderState(dev, s[i][0], &was);
    line("state %lu, %lx left for %lx", s[i][0], s[i][1], s[i][0] == 1 ? was != 0 : was);
    left_state = s[i][0]; left_value = s[i][1];
    frame("  this Render");
    left_state = 0;
    IDirect3DDevice2_SetRenderState(dev, s[i][0], was);
  }
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
}
/* A frame of its own, to take away at once. */
static IDirect3DRMFrame2 *alone_in(float x, void *a, void *b, void *c) {
  IDirect3DRMFrame2 *f = child(scene);
  place(f, x, 0, 0, 1, 0);
  if (a) ADD(f, a);
  if (b) ADD(f, b);
  if (c) ADD(f, c);
  return f;
}
static void drop(IDirect3DRMFrame2 *f) { IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)f); }
static void out_of_view(void) {
  static const DWORD s[][2] = {{7, 0}, {14, 0}, {23, 1}, {4, 0}, {8, 2}, {9, 1}, {27, 1}, {29, 1}, {41, 0}};
  IDirect3DRMMesh *m = square(1, 10, 0), *n = square(1, 10, 0);
  IDirect3DRMFrame2 *a = alone_in(0, m, doer(LEAVES, 0), doer(LOGS, 0)), *b = alone_in(100, n, NULL, NULL),
    *c = alone_in(0, doer(LOGS, 0), NULL, NULL);
  int i, away;
  for (away = 1; away >= 0; --away) {
    place(b, away ? 100 : 1, 0, 0, 1, 0);
    line(away ? "a mesh out of the view follows" : "a mesh in the view follows");
    for (i = 0; i < (int)(sizeof s / sizeof *s); ++i) {
      line(" %lu=%lx", s[i][0], s[i][1]);
      left_state = s[i][0]; left_value = s[i][1];
      frame("");
    }
  }
  left_state = 0;
  frame("nothing left");
  drop(a); drop(b); drop(c);
}
static void depth(void) {
  IDirect3DRMMesh *aside = square(.5f, 10, 0), *m = square(.5f, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMFrame2 *a = alone_in(-4, aside, NULL, NULL), *b, *c;
  int k;
  IDirect3DRMMesh_SetGroupColorRGB(aside, 0, 0, 0, 1);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 1, 0);
  for (k = 0; k < 4; ++k) {
    IDirect3DRM_Tick(first, 0.f); IDirect3DRM_Tick(first, 0.f);
    b = alone_in(0, doer(DRAWS, 0), NULL, NULL);
    paint(0x1234);
    if (k == 3) { IDirect3DRMViewport_Clear(view); IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene); }
    else IDirect3DRM_Tick(first, 0.f);
    sample("a near quad");
    drop(b);
    c = alone_in(0, m, NULL, NULL);
    paint(0x1234);
    if (k == 0) { IDirect3DRM_Tick(first, 0.f); sample("then a Tick with a mesh behind it"); changed(" "); }
    if (k == 1) { IDirect3DRMViewport_Clear(view); IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene); sample("then Clear and Render"); }
    if (k == 2) { IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene); sample("then a Render alone"); }
    if (k == 3) { IDirect3DRM_Tick(first, 0.f); sample("a Tick after Clear and Render"); }
    IDirect3DRM_Tick(first, 0.f); sample("and a Tick after that");
    drop(c);
  }
  drop(a);
  IDirect3DRMFrame2_DeleteLight(scene, l);
}
static void twice(const char *tag) {
  paint(0x1234); IDirect3DRM_Tick(first, 0.f); changed(tag);
  paint(0x1234); IDirect3DRM_Tick(first, 0.f); changed(" and again");
}
/* A flat mesh of these corners, x and y. */
static IDirect3DRMMesh *flat(const float *at, int n) {
  static unsigned f[] = {0, 1, 2, 0, 2, 3};
  D3DRMVERTEX v[4];
  IDirect3DRMMesh *m = NULL;
  D3DRMGROUPINDEX id;
  int i;
  memset(v, 0, sizeof v);
  IDirect3DRM2_CreateMesh(rm, &m);
  IDirect3DRMMesh_AddGroup(m, n, n - 2, 3, f, &id);
  for (i = 0; i < n; ++i) {
    v[i].position.x = at[2 * i]; v[i].position.y = at[2 * i + 1]; v[i].position.z = 10;
    v[i].normal.z = -1;
  }
  IDirect3DRMMesh_SetVertices(m, 0, 0, n, v);
  return m;
}
static void nothing(void) { IDirect3DRM_Tick(first, 0.f); IDirect3DRM_Tick(first, 0.f); }
static void cleared_shapes(void) {
  static const float diamond[] = {0, 1, 1, 0, 0, -1, -1, 0}, half[] = {-1, 1, 1, 1, 1, -1};
  static const int force[][4] = {{10, 20, 110, 90}, {200, 200, 256, 256}, {33, 33, 64, 64}, {320, 240, 321, 241}, {600, 440, 640, 480}};
  IDirect3DRMTexture *t = checks();
  IDirect3DRMMesh *m;
  IDirect3DRMFrame2 *f, *g;
  int i;
  nothing();
  twice("nothing");
  f = alone_in(-3, square(.3f, 10, 0), NULL, NULL); g = alone_in(3, square(.3f, 10, 0), NULL, NULL);
  twice("two meshes");
  drop(f); drop(g); nothing();
  IDirect3DRMTexture_SetDecalSize(t, 1, 1);
  f = child(scene); place(f, 0, 0, 10, 1, 0); ADD(f, t);
  twice("a decal of 1 by 1");
  drop(f); nothing();
  f = alone_in(0, flat(diamond, 4), NULL, NULL);
  twice("a diamond");
  IDirect3DRMFrame2_AddRotation(f, D3DRMCOMBINE_REPLACE, 0, 0, 1, .7853982f);
  twice("the diamond turned upright");
  drop(f); nothing();
  f = alone_in(0, flat(half, 3), NULL, NULL);
  IDirect3DRMFrame2_AddRotation(f, D3DRMCOMBINE_REPLACE, 0, 0, 1, .7853982f);
  twice("half a square, turned");
  drop(f); nothing();
  m = square(1, 0, 0);
  f = child(scene); ADD(f, m);
  IDirect3DRMFrame2_AddRotation(f, D3DRMCOMBINE_REPLACE, 0, 1, 0, 1.4f);
  IDirect3DRMFrame2_AddTranslation(f, D3DRMCOMBINE_AFTER, .5f, 0, .8f);
  twice("a corner behind the camera");
  drop(f); nothing();
  for (i = 0; i < 5; ++i) {
    LOG("ForceUpdate %d %d %d %d", force[i][0], force[i][1], force[i][2], force[i][3]);
    LOG(" %08lx", IDirect3DRMViewport_ForceUpdate(view, force[i][0], force[i][1], force[i][2], force[i][3]));
    twice("");
  }
}
static void scenes(void) {
  IDirect3DRMFrame2 *hidden = NULL, *in = NULL, *top = NULL, *eye2 = NULL, *b2;
  IDirect3DRMViewport *view2 = NULL;
  IDirect3DRMUserVisual *v = doer(QUIET, 1), *w = doer(QUIET, 2), *f = doer(FAILS, 3);
  IDirect3DRM2_CreateFrame(rm, NULL, &hidden); in = child(hidden);
  IDirect3DRMFrame2_SetVelocity(in, NULL, 1, 0, 0, FALSE);
  LOG("Tick=%08lx", IDirect3DRM_Tick(first, 1.f));
  where("a frame of a scene that isn't shown", in);
  IDirect3DRM2_CreateFrame(rm, NULL, &top); eye2 = child(top); b2 = child(top);
  IDirect3DRMFrame2_SetVelocity(b2, NULL, 1, 0, 0, FALSE);
  IDirect3DRMFrame2_SetVelocity(body, NULL, 0, 0, 0, FALSE);
  ADD(b2, w); ADD(body, v);
  LOG("a second viewport=%08lx", IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)eye2, 0, 0, 320, 240, &view2));
  LOG("Tick=%08lx", IDirect3DRM_Tick(first, 1.f));
  where("in the second scene", b2);
  error = DDERR_GENERIC;
  ADD(body, f);
  LOG("Tick, an error in the first=%08lx", IDirect3DRM_Tick(first, 1.f));
  DEL(body, f); ADD(b2, f);
  LOG("Tick, an error in the second=%08lx", IDirect3DRM_Tick(first, 1.f));
  LOG("EndScene=%08lx", IDirect3DDevice2_EndScene(dev));
  DEL(b2, f); DEL(b2, w); DEL(body, v);
  LOG("release=%lu", IDirect3DRMViewport_Release(view2));
  LOG("Tick=%08lx", IDirect3DRM_Tick(first, 1.f));
  where("its viewport is gone", b2);
}
static void image_of(const char *tag, const char *name) {
  IDirect3DRMTexture *t = load(tag, name);
  D3DRMIMAGE *i;
  int k, n;
  if (!t) return;
  i = IDirect3DRMTexture_GetImage(t);
  n = i->bytes_per_line * i->height;
  fprintf(out, "  last bytes");
  for (k = n > 12 ? n - 12 : 0; k < n; ++k) fprintf(out, " %02x", ((unsigned char *)i->buffer1)[k]);
  fprintf(out, "\n  colors 14 to 19");
  for (k = 14; k < 20 && k < i->palette_size; ++k)
    fprintf(out, " %02x%02x%02x%02x", i->palette[k].red, i->palette[k].green, i->palette[k].blue, i->palette[k].flags);
  fputc('\n', out);
  out_flush();
}
static void cut_off(const char *name, int by) {
  HANDLE h = CreateFileA(name, GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
  SetFilePointer(h, -by, NULL, FILE_END);
  SetEndOfFile(h);
  CloseHandle(h);
}
static void files_left(void) {
  static const int by[] = {1, 8, 40, 64, 200};
  static const int most[] = {1, 15, 127, 255, 1023};
  const char *name = "C:\\PRB\\REST.PIC";
  char tag[60], got[80];
  DWORD n = sizeof got;
  IDirect3DRMTexture *t;
  FILE *f;
  int i, k;
  for (i = 0; i < 5; ++i) {
    bitmap(name, 8, 8, 8, 0, 0, 0); cut_off(name, by[i]);
    sprintf(tag, "8 bit, %d bytes short", by[i]);
    TRY(tag, image_of(tag, name));
  }
  bitmap(name, 8, 8, 24, 0, 0, 0); cut_off(name, 9);
  TRY("24 bit", image_of("24 bit, 9 bytes short", name));
  bitmap(name, 8, 8, 8, 16, 0, 0);
  TRY("16 colors", image_of("8 bit, 16 colors", name));
  bitmap(name, 8, 8, 4, 4, 0, 0);
  TRY("4 colors", image_of("4 bit, 4 colors", name));
  for (i = 0; i < 5; ++i) {
    f = fopen(name, "wb");
    fprintf(f, "P6\n4 2\n%d\n", most[i]);
    for (k = 0; k < 24; ++k) fputc(k, f);
    fclose(f);
    sprintf(tag, "ppm up to %d", most[i]);
    TRY(tag, image_of(tag, name));
  }
  f = fopen(name, "wb"); fprintf(f, "P6\n# a comment\n4 2\n255\n"); for (k = 0; k < 20; ++k) fputc(k, f); fclose(f);
  TRY("ppm", image_of("ppm with a comment, 4 bytes short", name));
  bitmap(name, 4097, 1, 8, 0, 0, 0);
  TRY("wide", image_of("4097 wide", name));
  bitmap("C:\\PRB\\REL2.BMP", 8, 8, 8, 0, 0, 0);
  SetCurrentDirectoryA("C:\\PRB");
  t = load("relative", "rel2.bmp");
  got[0] = 0;
  if (t) { LOG("  name=%08lx", IDirect3DRMTexture_GetName(t, &n, got)); line("  '%s'", got); }
  SetCurrentDirectoryA("C:\\");
}
static void fog(void) {
  IDirect3DRMUserVisual *v = doer(LEAVES, 0), *w = doer(LOGS, 0);
  ADD(body, v); ADD(body, w);
  left_state = D3DRENDERSTATE_FOGENABLE; left_value = 1;
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  left_state = 0;
  few("after the Render that leaves fog");
  IDirect3DRMViewport_Clear(view);
  few("after Clear");
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  DEL(body, v); DEL(body, w);
}
static void lights(void) {
  IDirect3DRMMesh *m = square(1, 10, 0);
  IDirect3DRMUserVisual *v = doer(LIGHT_OUT, 0);
  lamp = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 1, 0);
  ADD(body, m);
  frame("lit");
  DEL(body, m); ADD(body, v); ADD(body, m);
  frame("its function turns the light off");
  frame("the next one");
  DEL(body, v);
  IDirect3DRMLight_SetColorRGB(lamp, 1, 1, 1);
  frame("on again");
  DEL(body, m);
}
/* The last case: the program's own viewport and device go in the function. */
static void given_up(void) {
  IDirect3DRMMesh *m = square(1, 10, 0);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 1, 0);
  ADD(body, doer(GIVES_UP, 1)); ADD(body, m);
  IDirect3DRMViewport_Clear(view);
  LOG("Render=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene));
  sample("a mesh after it");
  LOG("BeginScene=%08lx", IDirect3DDevice2_BeginScene(dev));
  LOG("Tick=%08lx", IDirect3DRM_Tick(first, 0.f));
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  IDirect3DRMUserVisual *p;
  guard_start("C:\\REST.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  TRY("Tick before a device", LOG("Tick before a device=%08lx", IDirect3DRM_Tick(first, 1.f)));
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    CreateDirectoryA("C:\\PRB", NULL);
    TRY("setup", setup());
    line("# results"); TRY("results", results());
    line("# textured"); TRY("textured", textured());
    line("# out of the view"); TRY("out of the view", out_of_view());
    line("# depth"); TRY("depth", depth());
    line("# shapes"); TRY("shapes", cleared_shapes());
    line("# scenes"); TRY("scenes", scenes());
    line("# fog"); TRY("fog", fog());
    line("# lights"); TRY("lights", lights());
    line("# files"); TRY("files", files_left());
    line("# DrawPrimitive");
    p = doer(PRIMITIVE, 0); ADD(body, p); frame("DrawPrimitive"); DEL(body, p);
    line("# given up"); TRY("given up", given_up());
  }
  line("done");
  ExitProcess(0);
}
