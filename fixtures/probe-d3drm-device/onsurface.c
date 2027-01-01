/* CreateDeviceFromSurface of each version of Retained Mode, and the
   functions a device calls when it goes, on Windows 98 SE. The helpers are
   those of ../probe-d3drm-render/render.c. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain
#include "../probe-d3drm-places/common.h"

static const GUID ramp = {0xf2086b20, 0x259f, 0x11cf, {0xa3, 0x1a, 0, 0xaa, 0, 0xb9, 0x33, 0x56}};
static const GUID odd = {0x12345678, 0, 0, {0}};

static HRESULT chain(void) {
  static DDSURFACEDESC s;
  DDSCAPS caps = {DDSCAPS_BACKBUFFER};
  HWND w = CreateWindowA("STATIC", "device", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, GetModuleHandleA(0), 0);
  DrawCreate mk = (DrawCreate)GetProcAddress(LoadLibraryA("ddraw"), "DirectDrawCreate");
  HRESULT hr = mk(NULL, &dd, NULL);
  if (!hr) hr = IDirectDraw_SetCooperativeLevel(dd, w, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
  if (!hr) hr = IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
  s.dwSize = sizeof s;
  s.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
  s.dwBackBufferCount = 1;
  s.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_VIDEOMEMORY | DDSCAPS_3DDEVICE;
  if (!hr) hr = IDirectDraw_CreateSurface(dd, &s, &front, NULL);
  if (!hr) hr = IDirectDrawSurface_GetAttachedSurface(front, &caps, &back);
  return hr;
}
static IDirectDrawSurface *plain(DWORD width, DWORD height, DWORD caps) {
  DDSURFACEDESC s;
  IDirectDrawSurface *p = NULL;
  HRESULT hr;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
  s.dwWidth = width; s.dwHeight = height;
  s.ddsCaps.dwCaps = caps;
  if (caps & DDSCAPS_ZBUFFER) { s.dwFlags |= DDSD_ZBUFFERBITDEPTH; s.dwZBufferBitDepth = 16; }
  hr = IDirectDraw_CreateSurface(dd, &s, &p, NULL);
  if (hr) line(" surface=%08lx", hr);
  return p;
}
static void depth_of(const char *tag, IDirectDrawSurface *p) {
  DDSCAPS caps = {DDSCAPS_ZBUFFER};
  IDirectDrawSurface *z = NULL;
  DDSURFACEDESC s;
  HRESULT hr = IDirectDrawSurface_GetAttachedSurface(p, &caps, &z);
  if (hr) { line(" %s depth buffer=%08lx", tag, hr); return; }
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  IDirectDrawSurface_GetSurfaceDesc(z, &s);
  line(" %s depth buffer %lux%lu bits=%lu flags=%lx caps=%lx refs=%lu", tag, s.dwWidth, s.dwHeight, s.dwZBufferBitDepth,
       s.dwFlags, s.ddsCaps.dwCaps, refs(z) - 1);
  IDirectDrawSurface_Release(z);
}
static HRESULT make(int version, const GUID *g, IDirectDraw *d, IDirectDrawSurface *p, DWORD flags, void *out) {
  HRESULT hr = 0xdead;
  if (version == 1) TRY(" create", hr = IDirect3DRM_CreateDeviceFromSurface(rm1, (GUID *)g, d, p, (IDirect3DRMDevice **)out));
  if (version == 2) TRY(" create", hr = IDirect3DRM2_CreateDeviceFromSurface(rm, (GUID *)g, d, p, (IDirect3DRMDevice2 **)out));
  if (version == 3) TRY(" create", hr = IDirect3DRM3_CreateDeviceFromSurface(rm3, (GUID *)g, d, p, flags, (IDirect3DRMDevice3 **)out));
  return hr;
}
static void counts(const char *tag, IDirectDrawSurface *p) {
  IDirectDraw2 *d2 = NULL;
  IDirect3D *one = NULL;
  IDirect3D2 *two = NULL;
  ULONG a, b, c;
  IDirectDraw_QueryInterface(dd, &IID_IDirectDraw2, (void **)&d2);
  IDirectDraw_QueryInterface(dd, &IID_IDirect3D, (void **)&one);
  IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&two);
  a = refs(d2); b = refs(one); c = refs(two);
  if (d2) IDirectDraw2_Release(d2);
  if (one) IDirect3D_Release(one);
  if (two) IDirect3D2_Release(two);
  line(" %s root=%lu,%lu,%lu dd=%lu (dd2=%lu d3d=%lu d3d2=%lu, each held) surface=%lu", tag, refs(rm1), refs(rm), refs(rm3),
       refs(dd), a, b, c, refs(p));
}
static void render_states(IDirect3DRMDevice2 *d) {
  static const DWORD s[] = {1, 4, 7, 8, 9, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 41, 42};
  IDirect3DDevice2 *i = NULL;
  unsigned k;
  IDirect3DRMDevice2_GetDirect3DDevice2(d, &i);
  if (!i) return;
  fprintf(out, " states");
  for (k = 0; k < sizeof s / sizeof *s; ++k) {
    DWORD v = 0;
    IDirect3DDevice2_GetRenderState(i, s[k], &v);
    fprintf(out, " %lu:%lx", s[k], s[k] == 1 ? !!v : v);
  }
  fputc('\n', out);
  out_flush();
  IDirect3DDevice2_Release(i);
}
static const char *const guids[] = {"HAL", "RGB", "ramp", "null", "unknown"};
static const GUID *guid(int i) {
  return i == 0 ? &IID_IDirect3DHALDevice : i == 1 ? &IID_IDirect3DRGBDevice : i == 2 ? &ramp : i == 3 ? NULL : &odd;
}
static void one(int version, int g, IDirectDrawSurface *p, DWORD flags) {
  IDirect3DRMDevice *d = (void *)0x55;
  IDirect3DRMDevice2 *d2 = NULL;
  void *as[3] = {0};
  static const GUID *const ids[] = {&IID_IDirect3DRMDevice, &IID_IDirect3DRMDevice2, &IID_IDirect3DRMDevice3};
  int i;
  HRESULT hr;
  counts("before", p);
  hr = make(version, guid(g), dd, p, flags, &d);
  line("version %d %s flags %lx=%08lx null=%d kept=%d", version, guids[g], flags, hr, !d, d == (void *)0x55);
  counts("with", p);
  depth_of("with", p);
  if (hr || !d || d == (void *)0x55) return;
  for (i = 0; i < 3; ++i) IDirect3DRMDevice_QueryInterface(d, ids[i], &as[i]);
  line(" is Device %d, Device2 %d, Device3 %d", as[0] == d, as[1] == d, as[2] == d);
  for (i = 0; i < 3; ++i) if (as[i]) IUnknown_Release(U(as[i]));
  LOG(" refs=%lu width=%lu height=%lu quality=%lx shades=%lu dither=%ld texture quality=%lx buffers=%lu model=%lx", refs(d),
      IDirect3DRMDevice_GetWidth(d), IDirect3DRMDevice_GetHeight(d), IDirect3DRMDevice_GetQuality(d), IDirect3DRMDevice_GetShades(d),
      IDirect3DRMDevice_GetDither(d), IDirect3DRMDevice_GetTextureQuality(d), IDirect3DRMDevice_GetBufferCount(d),
      IDirect3DRMDevice_GetColorModel(d));
  {
    IDirect3DDevice *i1 = (void *)0x55;
    IDirect3DDevice2 *i2 = (void *)0x55;
    hr = IDirect3DRMDevice_GetDirect3DDevice(d, &i1);
    line(" GetDirect3DDevice=%08lx null=%d", hr, !i1);
    if (!hr && i1) { line("  refs=%lu surface=%lu", refs(i1), refs(p)); IDirect3DDevice_Release(i1); }
    IDirect3DRMDevice_QueryInterface(d, &IID_IDirect3DRMDevice2, (void **)&d2);
    if (d2) {
      hr = IDirect3DRMDevice2_GetDirect3DDevice2(d2, &i2);
      line(" GetDirect3DDevice2=%08lx null=%d", hr, !i2);
      if (!hr && i2) { line("  refs=%lu surface=%lu", refs(i2), refs(p)); IDirect3DDevice2_Release(i2); render_states(d2); }
      IDirect3DRMDevice2_Release(d2);
    }
  }
  LOG(" left=%lu", IDirect3DRMDevice_Release(d));
  counts("after", p);
  depth_of("after", p);
}
#define PLAIN (DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE)
static void kinds(void) {
  int v, g;
  for (v = 1; v <= 3; ++v)
    for (g = 0; g < 5; ++g) {
      IDirectDrawSurface *p = plain(128, 96, PLAIN | (g == 1 || g == 2 ? DDSCAPS_SYSTEMMEMORY : DDSCAPS_VIDEOMEMORY));
      one(v, g, p, 0);
      LOG("surface left=%lu", IDirectDrawSurface_Release(p));
    }
}
static void with_depth(void) {
  int v;
  for (v = 1; v <= 3; ++v) {
    IDirectDrawSurface *p = plain(128, 96, PLAIN | DDSCAPS_VIDEOMEMORY), *z = plain(128, 96, DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY);
    LOG("attach=%08lx", IDirectDrawSurface_AddAttachedSurface(p, z));
    IDirectDrawSurface_Release(z);
    one(v, 0, p, 0);
    LOG("surface left=%lu", IDirectDrawSurface_Release(p));
  }
}
static void flags(void) {
  static const DWORD f[] = {1, 2, 0xffffffff};
  int i;
  for (i = 0; i < 3; ++i) {
    IDirectDrawSurface *p = plain(128, 96, PLAIN | DDSCAPS_VIDEOMEMORY);
    one(3, 0, p, f[i]);
    IDirectDrawSurface_Release(p);
  }
}
/* The color model of a wrapper around the program's own device. */
static void wrapped(void) {
  int g;
  for (g = 0; g < 3; ++g) {
    IDirectDrawSurface *p = plain(128, 96, PLAIN | (g ? DDSCAPS_SYSTEMMEMORY : DDSCAPS_VIDEOMEMORY));
    IDirect3D2 *d3d2 = NULL;
    IDirect3DDevice2 *i = NULL;
    IDirect3DRMDevice2 *d = NULL;
    HRESULT hr;
    IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3d2);
    hr = IDirect3D2_CreateDevice(d3d2, guid(g), p, &i);
    if (!hr) hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d2, i, &d);
    line("%s device=%08lx", guids[g], hr);
    if (d) { LOG(" model=%lx", IDirect3DRMDevice2_GetColorModel(d)); IDirect3DRMDevice2_Release(d); }
    if (i) IDirect3DDevice2_Release(i);
    IDirect3D2_Release(d3d2);
    IDirectDrawSurface_Release(p);
  }
}
static void errors(void) {
  int v;
  for (v = 1; v <= 3; ++v) {
    void *d = (void *)0x55;
    IDirectDrawSurface *p = plain(128, 96, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY), *s = plain(128, 96, PLAIN | DDSCAPS_SYSTEMMEMORY),
                       *good = plain(128, 96, PLAIN | DDSCAPS_VIDEOMEMORY);
    HRESULT hr = make(v, guid(0), dd, p, 0, &d);
    line("version %d not for 3D=%08lx null=%d kept=%d", v, hr, !d, d == (void *)0x55);
    depth_of("not for 3D", p);
    d = (void *)0x55; hr = make(v, guid(0), dd, s, 0, &d);
    line(" HAL in system memory=%08lx null=%d kept=%d", hr, !d, d == (void *)0x55);
    depth_of("system memory", s);
    d = (void *)0x55; hr = make(v, guid(0), NULL, good, 0, &d);
    line(" no DirectDraw=%08lx null=%d kept=%d", hr, !d, d == (void *)0x55);
    d = (void *)0x55; hr = make(v, guid(0), dd, NULL, 0, &d);
    line(" no surface=%08lx null=%d kept=%d", hr, !d, d == (void *)0x55);
    hr = make(v, guid(0), dd, good, 0, NULL);
    line(" no output=%08lx", hr);
    counts("after the errors", good);
    IDirectDrawSurface_Release(p); IDirectDrawSurface_Release(s); IDirectDrawSurface_Release(good);
  }
}
/* What a device made so draws: a red square, a green one before it that is
   drawn first, on the back buffer with a depth buffer of its own. */
static void drawn(int version) {
  IDirect3DRMMesh *m, *n;
  IDirect3DRMLight *l;
  void *d = NULL;
  HRESULT hr = make(version, guid(0), dd, back, 0, &d);
  line("version %d on the back buffer=%08lx", version, hr);
  if (hr) return;
  counts("on the back buffer", back);
  depth_of("on the back buffer", back);
  IUnknown_QueryInterface(U(d), &IID_IDirect3DRMDevice2, (void **)&rdev);
  IUnknown_Release(U(d));
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRMDevice2_SetDither(rdev, FALSE);
  IDirect3DRM2_CreateFrame(rm, NULL, &scene);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &cam);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &body);
  hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &view);
  line("viewport=%08lx", hr);
  l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  m = square(3, 10, 0); n = square(1, 8, 0);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  put(n); put(m);
  frame("green before red");
  frame("again");
  LOG("update=%08lx", IDirect3DRMDevice2_Update(rdev));
  render_states(rdev);
  take(n); take(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  LOG("light left=%lu viewport left=%lu body=%lu cam=%lu scene=%lu", IDirect3DRMLight_Release(l), IDirect3DRMViewport_Release(view),
      IDirect3DRMFrame2_Release(body), IDirect3DRMFrame2_Release(cam), IDirect3DRMFrame2_Release(scene));
  LOG("device left=%lu", IDirect3DRMDevice2_Release(rdev));
  counts("gone", back);
  depth_of("gone", back);
  {
    DDSCAPS caps = {DDSCAPS_ZBUFFER};
    IDirectDrawSurface *z = NULL;
    if (!IDirectDrawSurface_GetAttachedSurface(back, &caps, &z)) {
      LOG("taken off=%08lx left=%lu", IDirectDrawSurface_DeleteAttachedSurface(back, 0, z), IDirectDrawSurface_Release(z));
    }
  }
}

/* The functions a device calls when it goes. */
static IDirect3DRMDevice *own;
static void __cdecl told(IDirect3DRMObject *o, void *arg) {
  line("  told %ld, the device=%d", (DWORD)arg, (void *)o == (void *)own);
}
static void __cdecl asks(IDirect3DRMObject *o, void *arg) {
  line("  asks %ld width=%lu", (DWORD)arg, IDirect3DRMDevice_GetWidth((IDirect3DRMDevice *)o));
}
static void __cdecl deletes(IDirect3DRMObject *o, void *arg) {
  line("  deletes %ld=%08lx", (DWORD)arg, IDirect3DRMObject_DeleteDestroyCallback(o, told, arg));
}
static void __cdecl eyes(IDirect3DRMObject *o, void *arg) { (void)o; line("  viewport told %ld", (DWORD)arg); }
static void add(IDirect3DRMDevice *d, D3DRMOBJECTCALLBACK f, DWORD arg) {
  line(" add %lu=%08lx", arg, IDirect3DRMDevice_AddDestroyCallback(d, f, (void *)arg));
}
static void callbacks(int version) {
  IDirectDrawSurface *p = plain(128, 96, PLAIN | DDSCAPS_VIDEOMEMORY);
  IDirect3DRMDevice *d = NULL;
  IDirect3DRMDevice3 *d3 = NULL;
  IDirect3DRMFrame *f = NULL;
  IDirect3DRMViewport *v = NULL;
  void *made = NULL;
  int i;
  for (i = 0; i < 5; ++i) {
    line("version %d callbacks %d", version, i);
    made = NULL;
    if (make(version, guid(0), dd, p, 0, &made)) return;
    IUnknown_QueryInterface(U(made), &IID_IDirect3DRMDevice, (void **)&d);
    IUnknown_Release(U(made));
    own = d;
    switch (i) {
    case 0:
      TRY(" null", LOG(" null=%08lx", IDirect3DRMDevice_AddDestroyCallback(d, NULL, (void *)1)));
      add(d, told, 1); add(d, told, 2); add(d, told, 1); add(d, asks, 3);
      line(" refs=%lu", refs(d));
      break;
    case 1:
      add(d, told, 1); add(d, told, 2); add(d, told, 3); add(d, told, 1);
      LOG(" delete=%08lx none=%08lx another=%08lx null=%08lx", IDirect3DRMDevice_DeleteDestroyCallback(d, told, (void *)1),
          IDirect3DRMDevice_DeleteDestroyCallback(d, told, (void *)9), IDirect3DRMDevice_DeleteDestroyCallback(d, asks, (void *)1),
          IDirect3DRMDevice_DeleteDestroyCallback(d, NULL, (void *)1));
      break;
    case 2:
      IDirect3DRMDevice_QueryInterface(d, &IID_IDirect3DRMDevice3, (void **)&d3);
      LOG(" by Device3=%08lx", IDirect3DRMDevice3_AddDestroyCallback(d3, told, (void *)4));
      LOG(" left=%lu", IDirect3DRMDevice_Release(d));
      d = (IDirect3DRMDevice *)d3;
      break;
    case 3:
      IDirect3DRM_CreateFrame(rm1, NULL, &f);
      LOG(" viewport=%08lx", IDirect3DRM_CreateViewport(rm1, d, f, 0, 0, 128, 96, &v));
      LOG(" add=%08lx %08lx", IDirect3DRMDevice_AddDestroyCallback(d, told, (void *)5), IDirect3DRMViewport_AddDestroyCallback(v, eyes, (void *)6));
      break;
    default:
      /* Windows faults here, and where a function adds another one, the
         Release never came back. */
      add(d, told, 1); add(d, deletes, 1);
    }
    LOG(" left=%lu", IDirect3DRMDevice_Release(d));
    if (i == 3) LOG(" viewport left=%lu", IDirect3DRMViewport_Release(v));
    counts("gone", p);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\ONSURF.TXT");
  if (roots()) return 1;
  hr = chain();
  line("screen=%08lx", hr);
  if (!hr) {
    line("# kinds"); TRY("kinds", kinds());
    line("# with a depth buffer"); TRY("with a depth buffer", with_depth());
    line("# flags"); TRY("flags", flags());
    line("# drawn"); TRY("drawn", drawn(1)); TRY("drawn", drawn(2)); TRY("drawn", drawn(3));
    line("# wrapped"); TRY("wrapped", wrapped());
    line("# errors"); TRY("errors", errors());
    line("# callbacks"); TRY("callbacks", callbacks(1)); TRY("callbacks", callbacks(3));
  }
  line("done");
  ExitProcess(0);
}
