/* What Tick and Clear clear, on Windows 98 SE: how far around the meshes,
   before anything was cleared, after a Render, with more than one buffer,
   after Configure and ForceUpdate, and without a viewport. Also whether a
   viewport that a function made current is current in the next Render's.
   On top of user.c. */
#define PARTS
#include "user.c"

static IDirect3DRMMesh *shown_mesh;
static float side;

/* The box around the pixels that aren't what paint gave them, and where
   they start and end on the row and the column through its middle. */
static void changed(const char *tag) {
  DDSURFACEDESC s;
  int x, y, box[4] = {640, 480, 0, 0}, was, n;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  if (IDirectDrawSurface_Lock(back, NULL, &s, DDLOCK_WAIT, NULL)) { line("%s: no lock", tag); return; }
#define AT(x, y) (((WORD *)((char *)s.lpSurface + (y) * s.lPitch))[x] != 0x1234)
  for (y = 0; y < 480; ++y)
    for (x = 0; x < 640; ++x)
      if (AT(x, y)) {
        if (x < box[0]) box[0] = x;
        if (y < box[1]) box[1] = y;
        if (x >= box[2]) box[2] = x + 1;
        if (y >= box[3]) box[3] = y + 1;
      }
  fprintf(out, "%s: ", tag);
  if (!box[2]) fprintf(out, "nothing");
  else {
    fprintf(out, "(%d,%d)-(%d,%d) row", box[0], box[1], box[2], box[3]);
    y = (box[1] + box[3]) / 2;
    for (x = was = n = 0; x <= 640 && n < 12; ++x) {
      int is = x < 640 && AT(x, y);
      if (is != was) { fprintf(out, " %d", x); ++n; }
      was = is;
    }
    fprintf(out, " column");
    x = (box[0] + box[2]) / 2;
    for (y = was = n = 0; y <= 480 && n < 12; ++y) {
      int is = y < 480 && AT(x, y);
      if (is != was) { fprintf(out, " %d", y); ++n; }
      was = is;
    }
  }
  IDirectDrawSurface_Unlock(back, NULL);
  fputc('\n', out);
  out_flush();
}
/* Paint, move the mesh there, tick, and say what changed. */
static void tick_at(const char *tag, float x, float y) {
  HRESULT hr;
  paint(0x1234);
  place(body, x, y, 0, 1, 0);
  hr = IDirect3DRM_Tick(first, 0.f);
  if (hr) line("tick=%08lx", hr);
  changed(tag);
}
static void size(float h) {
  if (shown_mesh) take(shown_mesh);
  side = h;
  shown_mesh = square(h, 10, 0);
  put(shown_mesh);
}
static void around(void) {
  static const float h[] = {.05f, .2f, .5f, .8f, 1, 1.05f, 1.1f, 1.2f, 1.5f, 2, 3};
  static const float at[][2] = {{0, 0}, {.05f, 0}, {.1f, 0}, {.15f, 0}, {.25f, 0}, {.4f, 0}, {0, .05f}, {0, .1f},
    {0, .15f}, {0, .25f}, {0, .4f}, {-2, -1}, {4.5f, 0}, {0, 3.5f}, {20, 0}, {0, 0}};
  char tag[60];
  int i;
  size(1);
  tick_at("the first Tick, and nothing was cleared before", 0, 0);
  tick_at("again", 0, 0);
  for (i = 0; i < (int)(sizeof h / sizeof *h); ++i) {
    size(h[i]);
    tick_at("  a new mesh", 0, 0);
    sprintf(tag, "half a side of %.2f", h[i]);
    tick_at(tag, 0, 0);
    paint(0x1234);
    IDirect3DRMViewport_Clear(view);
    changed("  Clear");
    IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  }
  size(.5f);
  tick_at("smaller", 0, 0);
  for (i = 0; i < (int)(sizeof at / sizeof *at); ++i) {
    sprintf(tag, "moves to %.2f %.2f", at[i][0], at[i][1]);
    tick_at(tag, at[i][0], at[i][1]);
    sprintf(tag, "  stays");
    tick_at(tag, at[i][0], at[i][1]);
  }
}
static void others(void) {
  int i;
  size(.5f);
  tick_at("left", -3, 0);
  tick_at("left again", -3, 0);
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  tick_at("Tick on the right after a Render in the middle", 3, 0);
  tick_at("  again", 3, 0);
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMViewport_Clear(view);
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  tick_at("Tick on the left after Clear and Render in the middle", -3, 0);
  tick_at("  again", -3, 0);
  for (i = 1; i <= 3; ++i) {
    char tag[60];
    int k;
    LOG("SetBufferCount=%08lx", IDirect3DRMDevice2_SetBufferCount(rdev, i));
    for (k = -3; k <= 3; ++k) {
      sprintf(tag, "%d buffers, at %d", i, k);
      tick_at(tag, (float)k, 0);
    }
  }
  LOG("SetBufferCount=%08lx", IDirect3DRMDevice2_SetBufferCount(rdev, 2));
  for (i = 0; i < 4; ++i) tick_at("2 buffers, in the middle", 0, 0);
  LOG("ForceUpdate=%08lx", IDirect3DRMViewport_ForceUpdate(view, 10, 20, 110, 90));
  for (i = 0; i < 4; ++i) tick_at("2 buffers, after ForceUpdate of a part", 0, 0);
  LOG("SetBufferCount=%08lx", IDirect3DRMDevice2_SetBufferCount(rdev, 1));
  tick_at("in the middle", 0, 0);
  tick_at("again", 0, 0);
  LOG("ForceUpdate=%08lx", IDirect3DRMViewport_ForceUpdate(view, 10, 20, 110, 90));
  tick_at("after ForceUpdate of a part", 0, 0);
  tick_at("again", 0, 0);
  LOG("ForceUpdate=%08lx", IDirect3DRMViewport_ForceUpdate(view, 0, 0, 640, 480));
  tick_at("after ForceUpdate of all", 0, 0);
  tick_at("again", 0, 0);
  size(2);
  tick_at("a larger mesh", 0, 0);
  LOG("Configure=%08lx", IDirect3DRMViewport_Configure(view, 200, 150, 200, 150));
  tick_at("after Configure", 0, 0);
  tick_at("again", 0, 0);
  LOG("Configure=%08lx", IDirect3DRMViewport_Configure(view, 0, 0, 640, 480));
  tick_at("after Configure back", 0, 0);
  tick_at("again", 0, 0);
  take(shown_mesh);
  shown_mesh = NULL;
  tick_at("the mesh is gone", 0, 0);
  tick_at("again", 0, 0);
}
/* Makes its viewport current the first time, and says what is current. */
static int CDECL currents(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  static int calls;
  IDirect3DViewport2 *now = NULL;
  HRESULT hr;
  if (why == D3DRMUSERVISUAL_CANSEE) return 1;
  hr = IDirect3DDevice2_GetCurrentViewport(dev, &now);
  line("  in the function current=%08lx %d", hr, now != NULL);
  if (now) IDirect3DViewport2_Release(now);
  if (!calls++) {
    IDirect3DViewport *vp = NULL;
    IDirect3DViewport2 *vp2 = NULL;
    IDirect3DRMViewport_GetDirect3DViewport(p, &vp);
    IDirect3DViewport_QueryInterface(vp, &IID_IDirect3DViewport2, (void **)&vp2);
    LOG("  set=%08lx", IDirect3DDevice2_SetCurrentViewport(dev, vp2));
    IDirect3DViewport2_Release(vp2);
    IDirect3DViewport_Release(vp);
  }
  return 0;
}
static void current(void) {
  IDirect3DRMUserVisual *v = NULL;
  int i;
  IDirect3DRM_CreateUserVisual(first, currents, NULL, &v);
  ADD(body, v);
  for (i = 0; i < 3; ++i) {
    IDirect3DViewport2 *now = NULL;
    LOG("Render=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene));
    LOG("  after it current=%08lx", IDirect3DDevice2_GetCurrentViewport(dev, &now));
    if (now) IDirect3DViewport2_Release(now);
  }
  DEL(body, v);
}
#ifndef TICKS_PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  guard_start("C:\\TICKS.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  /* A Tick before there is a device ends in a fault. */
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    TRY("around", around());
    TRY("others", others());
    TRY("current", current());
    LOG("release the viewport=%lu", IDirect3DRMViewport_Release(view));
    TRY("Tick without a viewport", LOG("  %08lx", IDirect3DRM_Tick(first, 1.f)));
  }
  line("done");
  ExitProcess(0);
}
#endif
