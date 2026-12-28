/* What a Render does after a user visual's function that changed the scene,
   rendered itself or gave an error, viewports of other shapes, and
   pictures of few and of many colors, on Windows 98 SE. On top of
   user.c. */
#define PARTS
#include "user.c"

enum { NOTHING, DELETE_SELF, ADD_AFTER, DELETE_BEFORE, DELETE_MESH, MOVE, TAKE_FRAME, TAKE_OWN, NEW_FRAME, CURRENT,
       NEST, NEST_SAME, GIVES, ACTS };
static const char *const names[] = {"nothing", "deletes itself", "adds a visual after it", "deletes the visual before it",
  "deletes the mesh after it", "moves its frame", "takes the next frame away", "takes its own frame away",
  "adds a frame with a mesh", "makes its viewport current", "renders another frame", "renders the scene again",
  "gives a value"};
static int act, act_why, depth, gives;
static IDirect3DRMFrame2 *lefts, *rights, *other;
static IDirect3DRMMesh *yellow, *blue, *green;
static IDirect3DRMUserVisual *one, *two, *three, *four;

static int CDECL acts(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  int id = (int)arg, r = why == D3DRMUSERVISUAL_CANSEE;
  line("  %d why=%d", id, (int)why);
  if (id != 1 || (int)why != act_why || depth) return r;
  ++depth;
  switch (act) {
  case DELETE_SELF: LOG("    %08lx", DEL(lefts, one)); break;
  case ADD_AFTER: LOG("    %08lx", ADD(lefts, three)); break;
  case DELETE_BEFORE: LOG("    %08lx", DEL(lefts, four)); break;
  case DELETE_MESH: LOG("    %08lx", DEL(lefts, yellow)); break;
  case MOVE: place(lefts, 0, 0, 0, 1, 0); break;
  case TAKE_FRAME: LOG("    %08lx", IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)rights)); break;
  case TAKE_OWN: LOG("    %08lx", IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)lefts)); break;
  case NEW_FRAME: LOG("    %08lx", IDirect3DRMFrame2_AddChild(scene, (IDirect3DRMFrame *)other)); break;
  case NEST: LOG("    %08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)other)); break;
  case NEST_SAME: LOG("    %08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene)); break;
  case CURRENT: {
    IDirect3DViewport *vp = NULL;
    IDirect3DViewport2 *vp2 = NULL;
    IDirect3DRMViewport_GetDirect3DViewport(p, &vp);
    IDirect3DViewport_QueryInterface(vp, &IID_IDirect3DViewport2, (void **)&vp2);
    LOG("    %08lx", IDirect3DDevice2_SetCurrentViewport(dev, vp2));
    IDirect3DViewport2_Release(vp2);
    IDirect3DViewport_Release(vp);
    break; }
  case GIVES: r = gives; break;
  }
  --depth;
  return r;
}
static IDirect3DRMUserVisual *actor(int id) {
  IDirect3DRMUserVisual *v = NULL;
  IDirect3DRM_CreateUserVisual(first, acts, (void *)id, &v);
  return v;
}
/* Two frames: 4, 1, a yellow mesh and 2 in the left one, a blue mesh in the
   right one. A third one, out of the scene, has a green mesh and 3. */
static void fresh(void) {
  if (lefts) {
    IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)lefts);
    IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)rights);
    IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)other);
  }
  lefts = child(scene); rights = child(scene); other = child(scene);
  one = actor(1); two = actor(2); three = actor(3); four = actor(4);
  yellow = square(1.4f, 10, 0); blue = square(1.4f, 10, 0); green = square(.35f, 9, 0);
  IDirect3DRMMesh_SetGroupColorRGB(yellow, 0, 1, 1, 0);
  IDirect3DRMMesh_SetGroupColorRGB(blue, 0, 0, 0, 1);
  IDirect3DRMMesh_SetGroupColorRGB(green, 0, 0, 1, 0);
  place(lefts, -1.5f, 0, 0, 1, 0); place(rights, 1.5f, 0, 0, 1, 0);
  ADD(lefts, four); ADD(lefts, one); ADD(lefts, yellow); ADD(lefts, two);
  ADD(rights, blue);
  ADD(other, green); ADD(other, three);
  IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)other);
}
static void changes(void) {
  act = GIVES; act_why = 1;
  {
    static const int r[] = {1, -1, DDERR_GENERIC, D3DRMERR_BADVALUE, 0x7fffffff};
    int i;
    for (i = 0; i < 5; ++i) {
      gives = r[i];
      line("RENDER gives %08x", gives);
      fresh();
      frame("  this Render");
    }
  }
  for (act = 0; act < GIVES; ++act)
    for (act_why = 1; act_why >= 0; --act_why) {
      if (act_why == 0 && act != DELETE_SELF && act != DELETE_BEFORE && act != MOVE) continue;
      line("%s at %d", names[act], act_why);
      fresh();
      if (act == CURRENT) {
        IDirect3DViewport *vp = NULL;
        IDirect3DViewport2 *now = NULL;
        int i;
        IDirect3DRMViewport_GetDirect3DViewport(view, &vp);
        for (i = 0; i < 3; ++i) { frame("  "); line("  refs=%lu", refs(vp)); }
        LOG("  current=%08lx", IDirect3DDevice2_GetCurrentViewport(dev, &now));
        if (now) IDirect3DViewport2_Release(now);
        IDirect3DViewport_Release(vp);
        LOG("  BeginScene=%08lx", IDirect3DDevice2_BeginScene(dev));
        LOG("  EndScene=%08lx", IDirect3DDevice2_EndScene(dev));
        continue;
      }
      frame("  this Render");
      frame("  the next one");
      LOG("  BeginScene=%08lx", IDirect3DDevice2_BeginScene(dev));
      LOG("  EndScene=%08lx", IDirect3DDevice2_EndScene(dev));
    }
}
static void shape(const char *tag) {
  IDirect3DViewport *vp = NULL;
  D3DVIEWPORT w;
  IDirect3DRMViewport_GetDirect3DViewport(view, &vp);
  memset(&w, 0, sizeof w);
  w.dwSize = sizeof w;
  IDirect3DViewport_GetViewport(vp, &w);
  line("%s %lu,%lu %lux%lu scale %.3f %.3f max %.3f %.3f z %.3f %.3f", tag, w.dwX, w.dwY, w.dwWidth, w.dwHeight, w.dvScaleX,
       w.dvScaleY, w.dvMaxX, w.dvMaxY, w.dvMinZ, w.dvMaxZ);
  IDirect3DViewport_Release(vp);
}
static void shapes(void) {
  static const int at[][4] = {{0, 0, 640, 480}, {0, 0, 400, 100}, {0, 0, 100, 400}, {40, 30, 300, 300}};
  IDirect3DRMUserVisual *v = user(12);
  IDirect3DViewport *vp = NULL;
  D3DVIEWPORT w;
  int i;
  ADD(body, v);
  verbose = 1;
  for (i = 0; i < 4; ++i) {
    LOG("configure=%08lx", IDirect3DRMViewport_Configure(view, at[i][0], at[i][1], at[i][2], at[i][3]));
    shape("before a Render");
    frame("rendered");
    shape("after it");
  }
  IDirect3DRMViewport_Configure(view, 0, 0, 640, 480);
  IDirect3DRMViewport_SetField(view, .25f);
  frame("field .25");
  shape("field .25");
  IDirect3DRMViewport_SetField(view, .5f);
  verbose = 0;
  DEL(body, v);
  frame("whole again");
  IDirect3DRMViewport_GetDirect3DViewport(view, &vp);
  memset(&w, 0, sizeof w);
  w.dwSize = sizeof w;
  w.dwX = 10; w.dwY = 20; w.dwWidth = 200; w.dwHeight = 100; w.dvScaleX = 50; w.dvScaleY = 60;
  w.dvMaxX = 2; w.dvMaxY = 3; w.dvMaxZ = 1;
  LOG("SetViewport=%08lx", IDirect3DViewport_SetViewport(vp, &w));
  shape("asked again");
  IDirect3DViewport_Release(vp);
  shape("after a release");
  frame("rendered");
  shape("after a Render");
}
/* A picture whose pixel x, y has color (x + y * w) % colors, as a bitmap of
   24 bits or a PPM file. */
static void picture(const char *name, int w, int h, int colors, int ppm) {
  FILE *f = fopen(name, "wb");
  int x, y, n;
  if (ppm) fprintf(f, "P6\n%d %d\n255\n", w, h);
  else {
    int row = (w * 3 + 3) & ~3;
    fputs("BM", f);
    put32(f, 54 + row * h); put32(f, 0); put32(f, 54);
    put32(f, 40); put32(f, w); put32(f, h); put16(f, 1); put16(f, 24);
    put32(f, 0); put32(f, row * h); put32(f, 0); put32(f, 0); put32(f, 0); put32(f, 0);
  }
  for (y = 0; y < h; ++y) {
    for (x = 0; x < w; ++x) {
      int c = (x + y * w) % colors;
      fputc((c * 7) & 255, f); fputc(c & 255, f); fputc(c >> 8, f);
    }
    for (n = w * 3; !ppm && n & 3; ++n) fputc(0, f);
  }
  fclose(f);
}
static void pictures(void) {
  static const int colors[] = {1, 2, 3, 15, 16, 17, 255, 256, 257, 300, 1024};
  IDirect3DRMTexture *t;
  char tag[40];
  int i, ppm;
  for (ppm = 0; ppm < 2; ++ppm)
    for (i = 0; i < (int)(sizeof colors / sizeof *colors); ++i) {
      picture("C:\\PRB\\COL.PIC", 32, 32, colors[i], ppm);
      sprintf(tag, "%s of %d colors", ppm ? "ppm" : "24 bit", colors[i]);
      t = load(tag, "C:\\PRB\\COL.PIC");
      if (!t) continue;
      if (colors[i] > 256) {
        /* What stands for the colors after the first 256. */
        D3DRMIMAGE *m = IDirect3DRMTexture_GetImage(t);
        int k;
        fprintf(out, "  pixels 250 to 299:");
        for (k = 250; k < 300; ++k) fprintf(out, " %02x", ((unsigned char *)m->buffer1)[k]);
        fprintf(out, "\n  last colors:");
        for (k = 252; k < 256 && k < m->palette_size; ++k)
          fprintf(out, " %02x%02x%02x", m->palette[k].red, m->palette[k].green, m->palette[k].blue);
        fputc('\n', out);
        out_flush();
      }
      LOG("  release=%lu", IDirect3DRMTexture_Release(t));
    }
}
/* Which half of a byte is the left pixel of a picture of 4 bits, on a mesh
   of its own. */
static void drawn4(void) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMTexture *t;
  int kind;
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, 1, 1);
  put(m);
  for (kind = 0; kind < 3; ++kind) {
    if (kind == 0) bitmap("C:\\PRB\\TWO.BMP", 2, 2, 4, 0, 0, 0);
    if (kind == 1) picture("C:\\PRB\\TWO.BMP", 2, 2, 4, 1);
    if (kind == 2) bitmap("C:\\PRB\\TWO.BMP", 16, 16, 4, 0, 0, 0);
    t = load(kind == 1 ? "ppm" : "4 bit", "C:\\PRB\\TWO.BMP");
    if (!t) continue;
    LOG("  set=%08lx", IDirect3DRMMesh_SetGroupTexture(m, 0, t));
    frame("  drawn");
    IDirect3DRMMesh_SetGroupTexture(m, 0, NULL);
  }
  take(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  guard_start("C:\\CHANGES.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    CreateDirectoryA("C:\\PRB", NULL);
    TRY("setup", setup());
    TRY("pictures", pictures());
    TRY("drawn4", drawn4());
    TRY("shapes", shapes());
    light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
    TRY("changes", changes());
  }
  line("done");
  ExitProcess(0);
}
