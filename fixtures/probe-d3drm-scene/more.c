/* What the other programs here, mesh.c and render.c leave open on
   Windows 98 SE: a camera under a moved frame, changes around a camera
   that has one pending, the interfaces that lists give, visuals that are
   there twice, and more of what Render draws. */
#define COBJMACROS
#define CINTERFACE
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>
#include <d3drm.h>
#include "guard.h"

#define U(p) ((IUnknown *)(p))
#define F1(p) ((IDirect3DRMFrame *)(p))
#define V(p) ((IDirect3DRMVisual *)(p))
typedef HRESULT (WINAPI *DrawCreate)(GUID *, IDirectDraw **, IUnknown *);
static IDirectDraw *dd;
static IDirect3D2 *d3d;
static IDirect3DDevice2 *dev;
static IDirectDrawSurface *back, *front;
static IDirect3DRM *rm1;
static IDirect3DRM2 *rm;
static IDirect3DRM3 *rm3;
static IDirect3DRMDevice2 *rdev;

static HRESULT screen(void) {
  static DDSURFACEDESC s;
  DDSCAPS caps = {DDSCAPS_BACKBUFFER};
  IDirectDrawSurface *z;
  HWND w = CreateWindowA("STATIC", "more", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, GetModuleHandleA(0), 0);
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
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH;
  s.dwWidth = 640; s.dwHeight = 480; s.dwZBufferBitDepth = 16;
  s.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_VIDEOMEMORY;
  if (!hr) hr = IDirectDraw_CreateSurface(dd, &s, &z, NULL);
  if (!hr) hr = IDirectDrawSurface_AddAttachedSurface(back, z);
  if (!hr) hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3d);
  if (!hr) hr = IDirect3D2_CreateDevice(d3d, &IID_IDirect3DHALDevice, back, &dev);
  if (!hr) hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &rdev);
  return hr;
}
static ULONG refs(void *p) {
  if (!p) return 0;
  IUnknown_AddRef(U(p));
  return IUnknown_Release(U(p));
}
static void *as(void *p, const GUID *g) {
  void *q = NULL;
  if (IUnknown_QueryInterface(U(p), g, &q)) return NULL;
  return q;
}
static IDirect3DRMFrame2 *frame(void *parent) {
  IDirect3DRMFrame2 *f = NULL;
  IDirect3DRM2_CreateFrame(rm, F1(parent), &f);
  return f;
}
static IDirect3DRMLight *light(D3DRMLIGHTTYPE t, float v, void *f) {
  IDirect3DRMLight *l = NULL;
  IDirect3DRM2_CreateLightRGB(rm, t, v, v, v, &l);
  if (f) IDirect3DRMFrame2_AddLight((IDirect3DRMFrame2 *)f, l);
  return l;
}
static IDirect3DRMViewport *port(void *cam, DWORD x, DWORD y, DWORD w, DWORD h) {
  IDirect3DRMViewport *v = NULL;
  HRESULT hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, F1(cam), x, y, w, h, &v);
  if (hr) line("viewport=%08lx", hr);
  return v;
}
/* Scaled by sx, sy and sz, turned about Y by the angle of cosine c and
   sine s, and moved. */
static void put(IDirect3DRMFrame2 *f, float sx, float sy, float sz, float c, float s, float x, float y, float z) {
  D3DRMMATRIX4D m = {{0}};
  m[0][0] = sx * c; m[0][2] = sx * -s; m[1][1] = sy;
  m[2][0] = sz * s; m[2][2] = sz * c; m[3][3] = 1;
  m[3][0] = x; m[3][1] = y; m[3][2] = z;
  IDirect3DRMFrame2_AddTransform(f, D3DRMCOMBINE_REPLACE, m);
}
static void at(IDirect3DRMFrame2 *f, float z) { put(f, 1, 1, 1, 1, 0, 0, 0, z); }
/* Read a frame's place in the scene. */
static void world(IDirect3DRMFrame2 *f) {
  D3DRMMATRIX4D m;
  IDirect3DRMFrame3 *w = as(f, &IID_IDirect3DRMFrame3);
  IDirect3DRMFrame3_GetTransform(w, NULL, m);
  IDirect3DRMFrame3_Release(w);
}
static D3DVECTOR vec(float x, float y, float z) {
  D3DVECTOR v;
  v.x = x; v.y = y; v.z = z;
  return v;
}
/* Where a viewport sees one point of the scene. */
static void look(const char *tag, IDirect3DRMViewport *v) {
  D3DVECTOR p = vec(1, 2, 10);
  D3DRMVECTOR4D d = {7, 7, 7, 7};
  HRESULT hr = IDirect3DRMViewport_Transform(v, &d, &p);
  line("%s=%08lx %g %g %g %g", tag, hr, d.x, d.y, d.z, d.w);
}
static void both(const char *tag, IDirect3DRMViewport *v) {
  static const float p[][3] = {{0, 0, 10}, {1, 2, 10}, {-3, 1, 2}};
  static const D3DRMVECTOR4D q[] = {{0, 0, 0, 1}, {639, 479, 1, 1}, {100, 50, .5f, 2}};
  int i;
  for (i = 0; i < 3; ++i) {
    D3DRMVECTOR4D d = {7, 7, 7, 7}, s = q[i];
    D3DVECTOR b = vec(7, 7, 7), a = vec(p[i][0], p[i][1], p[i][2]);
    IDirect3DRMViewport_Transform(v, &d, &a);
    IDirect3DRMViewport_InverseTransform(v, &b, &s);
    line("%s %d to %g %g %g %g from %g %g %g", tag, i, d.x, d.y, d.z, d.w, b.x, b.y, b.z);
  }
}

static void born(void) {
  IDirect3DRMFrame2 *s = frame(NULL), *c, *k;
  IDirect3DRMViewport *v;
  at(s, -20);
  c = frame(s);
  v = port(c, 0, 0, 640, 480);
  look("camera made under a moved frame", v);
  look("again", v);
  world(c);
  look("after its place was read", v);
  s = frame(NULL); c = frame(s);
  at(s, -20);
  v = port(c, 0, 0, 640, 480);
  look("parent moved before the viewport", v);
  s = frame(NULL); c = frame(s);
  v = port(c, 0, 0, 640, 480);
  at(s, -20);
  look("parent moved after the viewport", v);
  s = frame(NULL); c = frame(s);
  v = port(c, 0, 0, 640, 480);
  look("nothing moved", v);
  at(s, -20);
  look("then the parent", v);
  at(s, -30);
  look("then again", v);
  k = frame(NULL); at(k, -7);
  IDirect3DRMFrame2_AddChild(k, F1(c));
  look("under another", v);
}

/* The camera c, under s and above k, stands at -5 for the viewport and
   has a move to -9 pending. */
static void pending(void) {
  static const char *what[] = {
    "nothing", "child AddTransform", "child Transform", "child InverseTransform", "child gets a child",
    "camera gets a child", "camera gets a new child", "camera loses its child", "camera gets a visual",
    "camera gets a light", "parent AddTransform", "parent's place read", "parent gets a child",
    "parent loses the camera", "sibling's place read", "child GetScene", "camera GetPosition", "parent released"};
  int i;
  for (i = 0; i < 18; ++i) {
    IDirect3DRMFrame2 *s = frame(NULL), *c = frame(s), *k = frame(c), *o = frame(NULL), *b = frame(s);
    IDirect3DRMViewport *v;
    D3DVECTOR p = vec(1, 2, 3), q;
    at(s, 1); at(c, -5); at(k, 2); at(o, 3);
    world(k); world(b);
    v = port(c, 0, 0, 640, 480);
    look("before", v);
    at(c, -9);
    look("moved", v);
    switch (i) {
    case 1: at(k, 4); break;
    case 2: IDirect3DRMFrame2_Transform(k, &q, &p); break;
    case 3: IDirect3DRMFrame2_InverseTransform(k, &q, &p); break;
    case 4: IDirect3DRMFrame2_AddChild(k, F1(o)); break;
    case 5: IDirect3DRMFrame2_AddChild(c, F1(o)); break;
    case 6: frame(c); break;
    case 7: IDirect3DRMFrame2_DeleteChild(c, F1(k)); break;
    case 8: IDirect3DRMFrame2_AddVisual(c, V(o)); break;
    case 9: light(D3DRMLIGHT_AMBIENT, 1, c); break;
    case 10: at(s, 2); break;
    case 11: world(s); break;
    case 12: IDirect3DRMFrame2_AddChild(s, F1(o)); break;
    case 13: IDirect3DRMFrame2_DeleteChild(s, F1(c)); break;
    case 14: world(b); break;
    case 15: { IDirect3DRMFrame *r = NULL; IDirect3DRMFrame2_GetScene(k, &r); break; }
    case 16: IDirect3DRMFrame2_GetPosition(c, F1(s), &q); break;
    case 17: IDirect3DRMFrame2_Release(s); break;
    }
    look(what[i], v);
  }
}

static void turned(void) {
  IDirect3DRMFrame2 *s = frame(NULL), *c = frame(s);
  IDirect3DRMViewport *v = port(c, 0, 0, 640, 480);
  char tag[40];
  int i;
  put(c, 1, 1, 1, .8660254f, .5f, 3, -1, -9);
  world(c);
  both("turned", v);
  put(c, 2, 1, .5f, .8660254f, .5f, 3, -1, -9);
  world(c);
  both("turned, scaled", v);
  at(c, -9);
  world(c);
  IDirect3DRMViewport_SetUniformScaling(v, FALSE);
  for (i = 0; i < 4; ++i) {
    IDirect3DRMViewport_SetProjection(v, i);
    wsprintfA(tag, "not uniform, projection %d", i);
    both(tag, v);
  }
}

/* Which of an object's interfaces a pointer is, a bit each: Frame,
   Frame2, Frame3, Visual, Object, IUnknown, Light. */
static int which(void *p) {
  static const GUID *g[] = {&IID_IDirect3DRMFrame, &IID_IDirect3DRMFrame2, &IID_IDirect3DRMFrame3, &IID_IDirect3DRMVisual,
                            &IID_IDirect3DRMObject, &IID_IUnknown, &IID_IDirect3DRMLight};
  int i, r = 0;
  if (!p) return -1;
  for (i = 0; i < 7; ++i) {
    void *q = as(p, g[i]);
    if (q == p) r |= 1 << i;
    if (q) IUnknown_Release(U(q));
  }
  return r;
}
static void kinds(void) {
  int r;
  for (r = 1; r < 4; ++r) {
    void *root = r == 1 ? (void *)rm1 : r == 2 ? (void *)rm : (void *)rm3, *f = NULL, *c = NULL, *e;
    IDirect3DRMFrame *g;
    IDirect3DRMFrame2 *h;
    IDirect3DRMFrame3 *w;
    IDirect3DRMFrameArray *a;
    IDirect3DRMVisualArray *b;
    IDirect3DRMLightArray *n;
    DWORD count = 1;
    IUnknown *got = NULL;
    HRESULT (WINAPI *make)(void *, void *, void **) = (void *)(*(void ***)root)[4];
    make(root, NULL, &f); make(root, f, &c);
    line("root %d frame=%x child=%x", r, which(f), which(c));
    g = as(f, &IID_IDirect3DRMFrame); h = as(f, &IID_IDirect3DRMFrame2); w = as(f, &IID_IDirect3DRMFrame3);
    IDirect3DRMFrame2_AddVisual(h, as(c, &IID_IDirect3DRMVisual));
    light(D3DRMLIGHT_AMBIENT, 1, h);
    a = NULL; e = NULL;
    IDirect3DRMFrame_GetChildren(g, &a); IDirect3DRMFrameArray_GetElement(a, 0, (IDirect3DRMFrame **)&e);
    line(" child of Frame=%x same=%d", which(e), e == c);
    a = NULL; e = NULL;
    IDirect3DRMFrame3_GetChildren(w, &a); IDirect3DRMFrameArray_GetElement(a, 0, (IDirect3DRMFrame **)&e);
    line(" child of Frame3=%x same=%d", which(e), e == c);
    b = NULL; e = NULL;
    IDirect3DRMFrame_GetVisuals(g, &b); IDirect3DRMVisualArray_GetElement(b, 0, (IDirect3DRMVisual **)&e);
    line(" visual of Frame=%x same=%d", which(e), e == c);
    IDirect3DRMFrame3_GetVisuals(w, &count, &got);
    line(" visual of Frame3=%x same=%d n=%lu", which(got), (void *)got == c, count);
    n = NULL; e = NULL;
    IDirect3DRMFrame_GetLights(g, &n); IDirect3DRMLightArray_GetElement(n, 0, (IDirect3DRMLight **)&e);
    line(" light of Frame=%x", which(e));
    e = NULL;
    ((HRESULT (WINAPI *)(void *, void **))(*(void ***)c)[23])(c, &e);
    line(" parent=%x same=%d", which(e), e == f);
  }
}

static IDirect3DRMFrame2 *known[3];
static int name(void *p) {
  int i;
  void *u = as(p, &IID_IUnknown);
  for (i = 0; i < 3; ++i) if (known[i]) {
    void *k = as(known[i], &IID_IUnknown);
    IUnknown_Release(U(k));
    if (k == u) break;
  }
  IUnknown_Release(U(u));
  return i;
}
static void list(const char *tag, IDirect3DRMFrame2 *f) {
  IDirect3DRMFrameArray *c = NULL;
  IDirect3DRMVisualArray *v = NULL;
  IDirect3DRMFrame3 *w = as(f, &IID_IDirect3DRMFrame3);
  IUnknown *got[8] = {0};
  DWORD i, n = 0;
  void *e;
  IDirect3DRMFrame2_GetChildren(f, &c);
  IDirect3DRMFrame2_GetVisuals(f, &v);
  fprintf(out, "%s: children", tag);
  for (i = 0; i < IDirect3DRMFrameArray_GetSize(c); ++i) {
    IDirect3DRMFrameArray_GetElement(c, i, (IDirect3DRMFrame **)&e);
    fprintf(out, " %d", name(e)); IUnknown_Release(U(e));
  }
  fprintf(out, " visuals");
  for (i = 0; i < IDirect3DRMVisualArray_GetSize(v); ++i) {
    IDirect3DRMVisualArray_GetElement(v, i, (IDirect3DRMVisual **)&e);
    fprintf(out, " %d", name(e)); IUnknown_Release(U(e));
  }
  IDirect3DRMFrame3_GetVisuals(w, &n, NULL);
  IDirect3DRMFrame3_GetVisuals(w, &n, got);
  fprintf(out, " Frame3");
  for (i = 0; i < n && i < 8; ++i) { fprintf(out, " %d", name(got[i])); IUnknown_Release(got[i]); }
  fprintf(out, " array refs=%lu", refs(v));
  IUnknown_Release(U(c)); IUnknown_Release(U(v)); IUnknown_Release(U(w));
  line(" refs %lu %lu %lu", refs(known[0]), refs(known[1]), refs(known[2]));
}
static void twice(void) {
  IDirect3DRMFrame2 *a = known[0] = frame(NULL), *b = known[1] = frame(NULL), *d = known[2] = frame(NULL);
  IDirect3DRMFrame *p = (void *)1;
  IDirect3DRMLight *l, *k;
  IDirect3DRMLightArray *n = NULL;
  DWORD i;
  LOG("add=%08lx %08lx %08lx", IDirect3DRMFrame2_AddVisual(a, V(b)), IDirect3DRMFrame2_AddVisual(a, V(d)),
      IDirect3DRMFrame2_AddVisual(a, V(b)));
  list("b d b", a);
  LOG("parent=%08lx", IDirect3DRMFrame2_GetParent(b, &p));
  line("null=%d", !p);
  LOG("delete=%08lx", IDirect3DRMFrame2_DeleteVisual(a, V(b)));
  list("less b", a);
  LOG("delete=%08lx", IDirect3DRMFrame2_DeleteVisual(a, V(b)));
  list("less b", a);
  LOG("delete=%08lx", IDirect3DRMFrame2_DeleteVisual(a, V(b)));
  LOG("child too=%08lx", IDirect3DRMFrame2_AddChild(a, F1(d)));
  list("d both", a);
  LOG("delete child=%08lx", IDirect3DRMFrame2_DeleteChild(a, F1(d)));
  list("d visual", a);
  l = light(D3DRMLIGHT_AMBIENT, 1, a); k = light(D3DRMLIGHT_POINT, 1, b);
  LOG("move light=%08lx", IDirect3DRMFrame2_AddLight(a, k));
  IDirect3DRMFrame2_GetLights(a, &n);
  for (i = 0; i < IDirect3DRMLightArray_GetSize(n); ++i) {
    IDirect3DRMLight *e = NULL;
    IDirect3DRMLightArray_GetElement(n, i, &e);
    line("light %lu first=%d second=%d refs=%lu", i, e == l, e == k, refs(e));
  }
}

/* What the back buffer holds: ten of its pixels as 565 words. */
static IDirect3DRMFrame2 *scene, *cam, *body;
static IDirect3DRMViewport *view;
static void sample(const char *tag) {
  static const int spot[][2] = {{320, 240}, {250, 170}, {390, 170}, {250, 310}, {390, 310},
                                {285, 205}, {355, 275}, {320, 150}, {10, 10}, {620, 470}};
  DDSURFACEDESC s;
  HRESULT hr;
  int i;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  /* The lock doesn't wait for what the card still draws. */
  while (IDirectDrawSurface_GetBltStatus(back, DDGBS_ISBLTDONE) == DDERR_WASSTILLDRAWING) {}
  Sleep(200);
  hr = IDirectDrawSurface_Lock(back, NULL, &s, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
  if (hr) { line("%s lock=%08lx", tag, hr); return; }
  fprintf(out, "%s", tag);
  for (i = 0; i < 10; ++i)
    fprintf(out, " %04x", *(unsigned short *)((char *)s.lpSurface + spot[i][1] * s.lPitch + spot[i][0] * 2));
  fputc('\n', out);
  IDirectDrawSurface_Unlock(back, NULL);
  out_flush();
}
static void draw(const char *tag, IDirect3DRMViewport *v, void *f) {
  HRESULT a = IDirect3DRMViewport_Clear(v), b = IDirect3DRMViewport_Render(v, F1(f));
  if (a || b) line("%s clear=%08lx render=%08lx", tag, a, b);
  sample(tag);
}
static void corners(D3DRMVERTEX *v, float h, float z, float uv, float tilt) {
  int i;
  for (i = 0; i < 4; ++i) {
    int right = i == 1 || i == 2;
    v[i].position.x = right ? h : -h;
    v[i].position.y = i < 2 ? h : -h;
    v[i].position.z = z;
    v[i].normal.x = right ? tilt : -tilt;
    v[i].normal.y = 0; v[i].normal.z = -1;
    v[i].tu = right ? uv : 0; v[i].tv = i >= 2 ? uv : 0;
    v[i].color = 0;
  }
}
static IDirect3DRMMesh *square(float h, float z, float uv, float tilt) {
  static unsigned faces[] = {0, 1, 2, 0, 2, 3};
  D3DRMVERTEX v[4];
  IDirect3DRMMesh *m = NULL;
  D3DRMGROUPINDEX id;
  IDirect3DRM2_CreateMesh(rm, &m);
  IDirect3DRMMesh_AddGroup(m, 4, 2, 3, faces, &id);
  corners(v, h, z, uv, tilt);
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  return m;
}
/* An image whose quarters are red, green, blue and white. The red one is
   black, the palette's entry 0, with a hole. */
static IDirect3DRMTexture2 *picture(int w, int h, int bytes, int hole) {
  static D3DRMPALETTEENTRY pal[256];
  static const DWORD c16[] = {0, 0xf800, 0x7e0, 0x1f, 0xffff}, c32[] = {0, 0xff0000, 0xff00, 0xff, 0xffffff};
  D3DRMIMAGE *im = calloc(1, sizeof *im);
  unsigned char *p = calloc(w * h, bytes);
  IDirect3DRMTexture2 *t = NULL;
  HRESULT hr;
  int x, y;
  for (y = 0; y < h; ++y) for (x = 0; x < w; ++x) {
    int i = 1 + (x >= w / 2) + 2 * (y >= h / 2);
    DWORD c;
    if (hole && i == 1) i = 0;
    c = bytes == 1 ? (DWORD)i : bytes == 2 ? c16[i] : c32[i];
    memcpy(p + (y * w + x) * bytes, &c, bytes);
  }
  pal[1].red = 255; pal[2].green = 255; pal[3].blue = 255;
  pal[4].red = pal[4].green = pal[4].blue = 255;
  im->width = w; im->height = h; im->bytes_per_line = w * bytes;
  im->aspectx = im->aspecty = 1;
  im->depth = 8 * bytes; im->rgb = bytes > 1; im->buffer1 = p;
  if (bytes == 1) {
    im->red_mask = im->green_mask = im->blue_mask = im->alpha_mask = 0xfc;
    im->palette_size = 256; im->palette = pal;
  } else {
    im->red_mask = bytes == 2 ? 0xf800 : 0xff0000;
    im->green_mask = bytes == 2 ? 0x7e0 : 0xff00;
    im->blue_mask = bytes == 2 ? 0x1f : 0xff;
  }
  hr = IDirect3DRM2_CreateTexture(rm, im, (void *)&t);
  if (hr) line("texture %dx%dx%d=%08lx", w, h, 8 * bytes, hr);
  return t;
}
static int updates;
static void __cdecl updated(IDirect3DRMDevice *d, void *arg, int n, D3DRECT *r) {
  (void)d; (void)arg;
  if (++updates < 6)
    line("callback n=%d %ld %ld %ld %ld", n, r ? r->x1 : -1, r ? r->y1 : -1, r ? r->x2 : -1, r ? r->y2 : -1);
}
static void start(void) {
  scene = frame(NULL); cam = frame(scene); body = frame(scene);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 1, 0, 1);
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRMDevice2_SetDither(rdev, FALSE);
  view = port(cam, 0, 0, 640, 480);
}
static void show(IDirect3DRMMesh *m) { IDirect3DRMFrame2_AddVisual(body, V(m)); }
static void hide(IDirect3DRMMesh *m) { IDirect3DRMFrame2_DeleteVisual(body, V(m)); IDirect3DRMMesh_Release(m); }
static void skin(IDirect3DRMMesh *m, IDirect3DRMTexture2 *t) {
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
}
static void skins(void) {
  static const int size[][3] = {{8, 8, 2}, {8, 8, 4}, {8, 8, 3}, {16, 8, 1}, {6, 6, 1}, {512, 4, 1}};
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, scene);
  IDirect3DRMMesh *m = square(3, 10, 1, 0);
  IDirect3DRMTexture2 *t;
  D3DRMVERTEX v[4];
  char tag[40];
  int i;
  show(m);
  t = picture(8, 8, 1, 1);
  t->lpVtbl->SetDecalTransparency(t, TRUE);
  skin(m, t);
  draw("transparent from the start", view, scene);
  t = picture(8, 8, 1, 0);
  t->lpVtbl->SetDecalTransparency(t, TRUE);
  LOG("transparent color=%08lx", t->lpVtbl->SetDecalTransparentColor(t, 0xff00ff00));
  skin(m, t);
  draw("green transparent", view, scene);
  for (i = 0; i < 6; ++i) {
    wsprintfA(tag, "%dx%d, %d bits", size[i][0], size[i][1], 8 * size[i][2]);
    TRY(tag, skin(m, picture(size[i][0], size[i][1], size[i][2], 0)); draw(tag, view, scene));
  }
  hide(m);
  t = picture(8, 8, 1, 0);
  m = square(3, 10, 2, 0);
  show(m);
  skin(m, t);
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh_SetGroupMapping(m, 0, i);
    wsprintfA(tag, "twice over, mapping %d", i);
    draw(tag, view, scene);
  }
  skin(m, NULL);
  draw("texture taken off", view, scene);
  corners(v, 1, 10, 1, 0);
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  draw("smaller", view, scene);
  hide(m);
  IDirect3DRMFrame2_SetSceneBackgroundImage(scene, (IDirect3DRMTexture *)t);
  draw("background image", view, scene);
  draw("background image again", view, scene);
  IDirect3DRMFrame2_SetSceneBackgroundImage(scene, NULL);
  draw("background image gone", view, scene);
  draw("background image gone again", view, scene);
  IDirect3DRMFrame2_DeleteLight(scene, l);
}
static void views(void) {
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, scene);
  IDirect3DRMMesh *m = square(1, 10, 1, 0);
  IDirect3DRMFrame2 *o = frame(NULL), *u = frame(scene);
  IDirect3DRMViewport *v;
  show(m);
  /* A viewport on part of the target. */
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 1, 0);
  v = port(cam, 160, 120, 320, 240);
  draw("part of the target", v, scene);
  draw("part of the target again", v, scene);
  IDirect3DRMViewport_SetUniformScaling(v, FALSE);
  draw("part, not uniform", v, scene);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 1, 0, 1);
  draw("all of it", view, scene);
  /* A turned camera, a nearer one, and one under a moved frame. */
  put(cam, 1, 1, 1, .9950042f, .0998334f, 0, 0, 0);
  draw("camera turned a little", view, scene);
  at(cam, 5);
  draw("camera nearer", view, scene);
  at(cam, 0);
  IDirect3DRMFrame2_AddChild(u, F1(cam));
  at(u, 5);
  draw("camera under a moved frame", view, scene);
  at(u, 0);
  /* A frame as a visual, and a frame that isn't the scene. */
  IDirect3DRMFrame2_DeleteVisual(body, V(m));
  IDirect3DRMFrame2_AddVisual(o, V(m));
  put(o, 1, 1, 1, 1, 0, 1.5f, 0, 0);
  IDirect3DRMFrame2_AddVisual(body, V(o));
  put(body, 1, 1, 1, 1, 0, 0, 1.5f, 0);
  draw("frame as a visual", view, scene);
  IDirect3DRMFrame2_DeleteVisual(body, V(o));
  show(m);
  put(body, 1, 1, 1, 1, 0, 0, 1.5f, 0);
  draw("render of the body", view, body);
  draw("render of the scene", view, scene);
  at(body, 0);
  hide(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
}
static void lights(void) {
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, .25f, scene), *k = light(D3DRMLIGHT_AMBIENT, .5f, body);
  IDirect3DRMMesh *m = square(3, 10, 1, 0), *n = square(3, 10, 1, 1);
  IDirect3DRMMaterial *mat = NULL;
  char tag[40];
  int i;
  show(m);
  draw("two ambient", view, scene);
  IDirect3DRMFrame2_DeleteLight(body, k);
  LOG("color=%08lx", IDirect3DRMLight_SetColorRGB(l, .75f, .5f, .25f));
  draw("ambient changed", view, scene);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  l = light(D3DRMLIGHT_DIRECTIONAL, 1, scene);
  IDirect3DRMFrame2_DeleteVisual(body, V(m));
  show(n);
  draw("tilted normals", view, scene);
  hide(n);
  show(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  l = light(D3DRMLIGHT_SPOT, 1, scene);
  draw("spot", view, scene);
  LOG("umbra=%08lx penumbra=%08lx", IDirect3DRMLight_SetUmbra(l, .1f), IDirect3DRMLight_SetPenumbra(l, .4f));
  draw("narrow spot", view, scene);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  l = light(D3DRMLIGHT_PARALLELPOINT, 1, scene);
  draw("parallel point", view, scene);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  l = light(D3DRMLIGHT_DIRECTIONAL, 1, scene);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  draw("red", view, scene);
  LOG("create material=%08lx", IDirect3DRM2_CreateMaterial(rm, 5, &mat));
  LOG("material=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 0, mat));
  draw("red with a material", view, scene);
  LOG("no material=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL));
  IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ff0000);
  for (i = 0; i < 4; ++i) {
    LOG("mode=%08lx", IDirect3DRMDevice2_SetRenderMode(rdev, i));
    wsprintfA(tag, "half alpha, render mode %d", i);
    draw(tag, view, scene);
  }
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  LOG("fog=%08lx %08lx", IDirect3DRMFrame2_SetSceneFogEnable(scene, TRUE),
      IDirect3DRMFrame2_SetSceneFogColor(scene, 0xff00ff00));
  LOG("fog=%08lx", IDirect3DRMFrame2_SetSceneFogMode(scene, D3DRMFOG_LINEAR));
  line("fog=%08lx", IDirect3DRMFrame2_SetSceneFogParams(scene, 5, 15, 1));
  draw("fog", view, scene);
  IDirect3DRMFrame2_SetSceneFogEnable(scene, FALSE);
  draw("fog off", view, scene);
  /* What Update tells the program. */
  LOG("callback=%08lx", IDirect3DRMDevice2_AddUpdateCallback(rdev, updated, NULL));
  LOG("update=%08lx", IDirect3DRMDevice2_Update(rdev));
  LOG("force=%08lx update=%08lx", IDirect3DRMViewport_ForceUpdate(view, 10, 20, 30, 40), IDirect3DRMDevice2_Update(rdev));
  draw("with the callback", view, scene);
  LOG("update=%08lx", IDirect3DRMDevice2_Update(rdev));
  line("updates=%d", updates);
}

/* Wrong objects, last: a call may end the program. */
static void wrong(void) {
  IDirect3DRMFrame2 *a = frame(NULL), *n = NULL;
  IDirect3DRMFrame3 *w = as(a, &IID_IDirect3DRMFrame3);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, NULL);
  IDirect3DRMViewport *v = NULL;
  IDirect3DRMFrame *g = NULL;
  LOG("camera=%08lx", IDirect3DRMViewport_GetCamera(view, &g));
  line("camera is=%x", which(g));
  TRY("delete light", LOG("delete light, a frame=%08lx", IDirect3DRMFrame2_DeleteLight(a, (IDirect3DRMLight *)scene)));
  TRY("delete visual", LOG("delete visual, a light=%08lx", IDirect3DRMFrame2_DeleteVisual(a, V(l))));
  TRY("frame under a light", LOG("frame under a light=%08lx", IDirect3DRM2_CreateFrame(rm, F1(l), &n)));
  TRY("light as camera", LOG("light as camera=%08lx",
      IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, F1(l), 0, 0, 640, 480, &v)));
  TRY("camera to null", LOG("camera to null=%08lx", IDirect3DRMViewport_GetCamera(view, NULL)));
  TRY("device to null", LOG("device to null=%08lx", IDirect3DRMViewport_GetDevice(view, NULL)));
  TRY("lights to null", LOG("lights to null=%08lx", IDirect3DRMFrame2_GetLights(a, NULL)));
  TRY("visuals to null", LOG("visuals to null=%08lx", IDirect3DRMFrame2_GetVisuals(a, NULL)));
  TRY("null visual", LOG("null visual=%08lx", IDirect3DRMFrame2_AddVisual(a, NULL)));
  TRY("null visual of Frame3", LOG("null visual of Frame3=%08lx", IDirect3DRMFrame3_AddVisual(w, NULL)));
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\MORE.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&rm1)) return 1;
  IDirect3DRM_QueryInterface(rm1, &IID_IDirect3DRM2, (void **)&rm);
  IDirect3DRM_QueryInterface(rm1, &IID_IDirect3DRM3, (void **)&rm3);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("born", born());
    TRY("pending", pending());
    TRY("turned", turned());
    TRY("kinds", kinds());
    TRY("twice", twice());
    TRY("start", start());
    TRY("views", views());
    TRY("skins", skins());
    TRY("lights", lights());
    TRY("wrong", wrong());
  }
  line("done");
  ExitProcess(0);
}
