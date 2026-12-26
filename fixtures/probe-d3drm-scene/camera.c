/* What brings a Retained Mode camera's place up to date for a viewport
   on Windows 98 SE, and the lists of a frame's children and visuals.
   Render draws empty scenes only. */
#define COBJMACROS
#define CINTERFACE
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>
#include <d3drm.h>
#include <stddef.h>
#include <stdarg.h>
#include <stdio.h>

#include "guard.h"
#define U(p) ((IUnknown *)(p))
static ULONG refs(void *p) {
  if (!p) return 0;
  IUnknown_AddRef(U(p));
  return IUnknown_Release(U(p));
}
static DWORD bits(float f) { DWORD d; memcpy(&d, &f, 4); return d; }
static HRESULT (WINAPI *make_rm)(IDirect3DRM **);
typedef HRESULT (WINAPI *DrawCreate)(GUID *, IDirectDraw **, IUnknown *);

/* A slot of the frame interface that version v of the root returns. */
#define SLOT(v, m) ((v) == 3 ? offsetof(IDirect3DRMFrame3Vtbl, m) \
                             : offsetof(IDirect3DRMFrame2Vtbl, m))
#define FN(p, v, m) (*(void **)(*(char **)(p) + SLOT(v, m)))
#define F0(t, p, v, m) (((t (WINAPI *)(void *))FN(p, v, m))(p))
#define F1(t, p, v, m, a) (((t (WINAPI *)(void *, void *))FN(p, v, m))(p, (void *)(a)))
typedef struct { void *p; int v; } Root;
static void *frame(Root r, void *parent) {
  void *f = NULL;
  HRESULT hr = ((HRESULT (WINAPI *)(void *, void *, void **))(*(void ***)r.p)[4])(r.p, parent, &f);
  if (hr) line("create frame %08lx", hr);
  return f;
}
static void drop(void *p) { if (p) IUnknown_Release(U(p)); }
static void *as(void *p, const GUID *g) {
  void *q = NULL;
  if (IUnknown_QueryInterface(U(p), g, &q)) return NULL;
  return q;
}
static int same(void *a, void *b) {
  IUnknown *x, *y;
  int r;
  if (!a || !b) return a == b;
  x = as(a, &IID_IUnknown); y = as(b, &IID_IUnknown);
  r = x == y;
  drop(x); drop(y);
  return r;
}
static void *known[8];
static int name(void *p) {
  int i;
  if (!p) return -1;
  for (i = 0; i < 8; ++i) if (known[i] && same(p, known[i])) return i;
  return 9;
}
/* 0 children, 1 visuals, 2 lights */
static void array(const char *tag, void *f, int v, int which) {
  IDirect3DRMFrameArray *a = (void *)1;
  HRESULT hr;
  DWORD n, i, s = 0;
  void *(*unused)(void) = 0;
  (void)unused;
  if (which == 0) hr = F1(HRESULT, f, v, GetChildren, &a);
  else if (which == 2) hr = F1(HRESULT, f, v, GetLights, &a);
  else if (v == 3) {
    void *got[8] = {0};
    n = 8;
    hr = IDirect3DRMFrame3_GetVisuals((IDirect3DRMFrame3 *)f, &n, (IUnknown **)got);
    fprintf(out, "%s hr=%08lx n=%lu:", tag, hr, n);
    if (!hr) for (i = 0; i < n && i < 8; ++i) {
      fprintf(out, " %d(%lu)", name(got[i]), refs(got[i]));
      drop(got[i]);
    }
    fputc('\n', out);
    return;
  } else hr = F1(HRESULT, f, v, GetVisuals, &a);
  if (hr) { line("%s hr=%08lx null=%d", tag, hr, !a); return; }
  n = IDirect3DRMFrameArray_GetSize(a);
  fprintf(out, "%s n=%lu refs=%lu:", tag, n, refs(a));
  for (i = 0; i < n; ++i) {
    IDirect3DRMFrame *e = NULL;
    IDirect3DRMFrameArray_GetElement(a, i, &e);
    fprintf(out, " %d(%lu)", name(e), refs(e));
    drop(e);
  }
  {
    IDirect3DRMFrame *e = (void *)1;
    hr = IDirect3DRMFrameArray_GetElement(a, n, &e);
    fprintf(out, " past=%08lx null=%d", hr, !e);
    s = (DWORD)(e == (void *)1);
    fprintf(out, " kept=%lu", s);
  }
  fprintf(out, " drop=%lu\n", IUnknown_Release(U(a)));
  
}
static void matrix(const char *tag, void *f) {
  D3DRMMATRIX4D m;
  IDirect3DRMFrame *g = as(f, &IID_IDirect3DRMFrame);
  IDirect3DRMFrame3 *w = as(f, &IID_IDirect3DRMFrame3);
  D3DRMMATRIX4D n;
  HRESULT hr = IDirect3DRMFrame_GetTransform(g, m);
  HRESULT h3 = IDirect3DRMFrame3_GetTransform(w, NULL, n);
  line("%s hr=%08lx %08lx local diag %08lx %08lx %08lx pos %08lx %08lx %08lx world diag %08lx %08lx %08lx pos %08lx %08lx %08lx",
       tag, hr, h3, bits(m[0][0]), bits(m[1][1]), bits(m[2][2]), bits(m[3][0]), bits(m[3][1]), bits(m[3][2]),
       bits(n[0][0]), bits(n[1][1]), bits(n[2][2]), bits(n[3][0]), bits(n[3][1]), bits(n[3][2]));
  drop(g); drop(w);
}
static void place(void *f, float x, float y, float z, float s) {
  D3DRMMATRIX4D m = {{0}};
  IDirect3DRMFrame *g = as(f, &IID_IDirect3DRMFrame);
  m[0][0] = m[1][1] = m[2][2] = s; m[3][3] = 1;
  m[3][0] = x; m[3][1] = y; m[3][2] = z;
  IDirect3DRMFrame_AddTransform(g, D3DRMCOMBINE_REPLACE, m);
  drop(g);
}
static IDirectDraw *dd;
static IDirect3D2 *d3d;
static IDirect3DDevice2 *dev;
static IDirectDrawSurface *back;
static void points(const char *tag, IDirect3DRMViewport *w) {
  static const D3DVECTOR p[] = {{0, 0, 10}, {1, 2, 10}, {-3, 1, 2}, {0, 0, .5f}, {1, 1, -5}, {4, -4, 100}};
  static const D3DRMVECTOR4D q[] = {{320, 240, 0, 1}, {0, 0, 0, 1}, {639, 479, 1, 1}, {100, 50, .5f, 2}};
  int i;
  for (i = 0; i < 6; ++i) {
    D3DRMVECTOR4D d = {7, 7, 7, 7};
    D3DVECTOR s = p[i];
    HRESULT hr = IDirect3DRMViewport_Transform(w, &d, &s);
    line("%s to %d=%08lx %.6g %.6g %.6g %.6g", tag, i, hr, d.x, d.y, d.z, d.w);
  }
  for (i = 0; i < 4; ++i) {
    D3DVECTOR d = {7, 7, 7};
    D3DRMVECTOR4D s = q[i];
    HRESULT hr = IDirect3DRMViewport_InverseTransform(w, &d, &s);
    line("%s from %d=%08lx %.6g %.6g %.6g", tag, i, hr, d.x, d.y, d.z);
  }
}
static HRESULT screen(void) {
  static DDSURFACEDESC s;
  DDSCAPS caps = {DDSCAPS_BACKBUFFER};
  IDirectDrawSurface *front, *z;
  HWND w = CreateWindowA("STATIC", "scene", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, GetModuleHandleA(0), 0);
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
  return hr;
}

static void one(const char *tag, IDirect3DRMViewport *w) {
  D3DRMVECTOR4D d = {7, 7, 7, 7};
  D3DVECTOR s = {0, 0, 10}, e = {7, 7, 7};
  D3DRMVECTOR4D q = {320, 240, 0, 1};
  HRESULT hr = IDirect3DRMViewport_Transform(w, &d, &s);
  HRESULT h2 = IDirect3DRMViewport_InverseTransform(w, &e, &q);
  line("%s %08lx %08lx: %.6g %.6g %.6g %.6g back %.6g %.6g %.6g", tag, hr, h2, d.x, d.y, d.z, d.w, e.x, e.y, e.z);
}
static HRESULT port(Root r, void *rdev, void *cam, DWORD x, DWORD y, DWORD w, DWORD h, IDirect3DRMViewport **o) {
  void *vp = NULL;
  HRESULT hr = ((HRESULT (WINAPI *)(void *, void *, void *, DWORD, DWORD, DWORD, DWORD, void **))(*(void ***)r.p)[20])
       (r.p, rdev, cam, x, y, w, h, &vp);
  *o = NULL;
  if (!hr) { *o = as(vp, &IID_IDirect3DRMViewport); drop(vp); }
  return hr;
}
static HRESULT render(IDirect3DRMViewport *w, void *scene, int v) {
  HRESULT hr;
  if (v == 3) {
    IDirect3DRMViewport2 *w2 = as(w, &IID_IDirect3DRMViewport2);
    void *s = as(scene, &IID_IDirect3DRMFrame3);
    IDirect3DRMViewport2_Clear(w2, D3DRMCLEAR_ALL);
    hr = IDirect3DRMViewport2_Render(w2, s);
    drop(s); drop(w2);
  } else {
    void *s = as(scene, &IID_IDirect3DRMFrame);
    IDirect3DRMViewport_Clear(w);
    hr = IDirect3DRMViewport_Render(w, s);
    drop(s);
  }
  return hr;
}
static void cameras(Root r) {
  void *rdev = NULL, *scene = frame(r, NULL), *cam = frame(r, scene), *deep, *root = frame(r, NULL);
  IDirect3DRMViewport *w, *w2;
  HRESULT hr = ((HRESULT (WINAPI *)(void *, void *, void *, void **))(*(void ***)r.p)[16])(r.p, d3d, dev, &rdev);
  line("cameras v%d device=%08lx", r.v, hr);
  if (hr) return;
  place(cam, 2, 1, -5, 1);
  LOG("viewport=%08lx", port(r, rdev, cam, 0, 0, 640, 480, &w));
  one("placed before", w);
  place(cam, 0, 0, -30, 1);
  one("moved after", w);
  matrix("camera", cam);
  one("after reading it", w);
  LOG("render=%08lx", render(w, scene, r.v));
  one("rendered", w);
  place(cam, 0, 0, -40, 1);
  one("moved again", w);
  IDirect3DRMViewport_SetFront(w, 1);
  one("front set", w);
  LOG("force=%08lx", IDirect3DRMViewport_ForceUpdate(w, 0, 0, 639, 479));
  one("forced", w);
  LOG("camera=%08lx", IDirect3DRMViewport_SetCamera(w, (IDirect3DRMFrame *)cam));
  one("set again", w);
  LOG("tick=%08lx", ((HRESULT (WINAPI *)(void *, float))(*(void ***)r.p)[34])(r.p, 1.0f));
  one("ticked", w);
  place(scene, 0, 0, 7, 1);
  one("scene moved", w);
  LOG("render=%08lx", render(w, scene, r.v));
  one("rendered", w);
  deep = frame(r, cam);
  place(deep, 1, 0, 0, 2);
  LOG("deep camera=%08lx", IDirect3DRMViewport_SetCamera(w, (IDirect3DRMFrame *)deep));
  one("deep", w);
  LOG("render=%08lx", render(w, scene, r.v));
  one("deep rendered", w);
  LOG("root camera=%08lx", IDirect3DRMViewport_SetCamera(w, (IDirect3DRMFrame *)root));
  place(root, 3, 0, -9, 1);
  one("root", w);
  LOG("render=%08lx", render(w, scene, r.v));
  one("root rendered", w);
  LOG("other=%08lx", port(r, rdev, cam, 0, 0, 640, 480, &w2));
  one("second viewport", w2);
  place(cam, 0, 0, -50, 1);
  LOG("null render=%08lx", IDirect3DRMViewport_Render(w2, NULL));
  one("null rendered", w2);
  drop(w2);
  LOG("tall=%08lx", IDirect3DRMViewport_Configure(w, 100, 0, 200, 400));
  points("tall", w);
  IDirect3DRMViewport_SetProjection(w, 4);
  points("projection 4", w);
  IDirect3DRMViewport_SetProjection(w, (D3DRMPROJECTIONTYPE)-1);
  one("projection -1", w);
  IDirect3DRMViewport_SetUniformScaling(w, 7);
  LOG("uniform 7 got=%d", IDirect3DRMViewport_GetUniformScaling(w));
  TRY("null output", LOG("null output=%08lx", IDirect3DRMViewport_Transform(w, NULL, (D3DVECTOR *)&dd)));
  TRY("null input", LOG("null input=%08lx", IDirect3DRMViewport_Transform(w, (D3DRMVECTOR4D *)known, NULL)));
  memset(known, 0, sizeof known);
  TRY("bad configure", LOG("empty=%08lx", IDirect3DRMViewport_Configure(w, 0, 0, 0, 0)));
  drop(w); drop(deep); drop(cam); drop(root); drop(scene); drop(rdev);
}
static void local(void *f) {
  D3DRMMATRIX4D m;
  IDirect3DRMFrame *g = as(f, &IID_IDirect3DRMFrame);
  IDirect3DRMFrame_GetTransform(g, m);
  drop(g);
}
static void world(void *f, void *reference) {
  D3DRMMATRIX4D m;
  IDirect3DRMFrame3 *g = as(f, &IID_IDirect3DRMFrame3);
  void *h = reference ? as(reference, &IID_IDirect3DRMFrame3) : NULL;
  IDirect3DRMFrame3_GetTransform(g, h, m);
  drop(h); drop(g);
}
static void point(Root r, void *f, int inverse) {
  D3DVECTOR s = {1, 2, 3}, t;
  void *m = inverse ? FN(f, r.v, InverseTransform) : FN(f, r.v, Transform);
  ((HRESULT (WINAPI *)(void *, D3DVECTOR *, D3DVECTOR *))m)(f, &t, &s);
}
/* What brings the camera's place up to date for a viewport. */
static void stale(Root r) {
  void *rdev = NULL, *scene = frame(r, NULL), *cam = frame(r, scene), *deep = frame(r, cam);
  void *other = frame(r, NULL), *side = frame(r, scene);
  IDirect3DRMViewport *w, *w2;
  HRESULT hr = ((HRESULT (WINAPI *)(void *, void *, void *, void **))(*(void ***)r.p)[16])(r.p, d3d, dev, &rdev);
  line("stale v%d device=%08lx", r.v, hr);
  if (hr) return;
  LOG("viewports=%08lx %08lx", port(r, rdev, cam, 0, 0, 640, 480, &w), port(r, rdev, other, 0, 0, 640, 480, &w2));
  place(cam, 0, 0, -5, 1); one("moved to -5", w);
  local(cam); one("local read", w);
  place(cam, 0, 0, -6, 1); one("moved to -6", w);
  world(cam, NULL); one("world read", w);
  place(scene, 0, 0, 1, 1); one("scene to 1", w);
  place(cam, 0, 0, -7, 1); one("moved to -7", w);
  world(deep, NULL); one("child read", w);
  place(scene, 0, 0, 2, 1); one("scene to 2", w);
  world(deep, NULL); one("child read", w);
  place(cam, 0, 0, -8, 1); world(scene, NULL); one("moved to -8, scene read", w);
  world(side, NULL); one("sibling read", w);
  world(side, cam); one("as reference", w);
  place(cam, 0, 0, -9, 1); point(r, cam, 0); one("moved to -9, transform", w);
  place(cam, 0, 0, -10, 1); point(r, cam, 1); one("moved to -10, inverse", w);
  place(cam, 0, 0, -11, 1); local(deep); one("moved to -11, child local", w);
  place(deep, 1, 1, 1, 1); one("child moved", w);
  place(cam, 0, 0, -12, 1);
  LOG("other render=%08lx", render(w2, other, r.v)); one("moved to -12, other scene rendered", w);
  LOG("other render=%08lx", render(w2, scene, r.v)); one("its scene rendered", w);
  place(cam, 0, 0, -13, 1);
  LOG("add=%08lx", F1(HRESULT, other, r.v, AddChild, cam)); one("moved to -13, new parent", w);
  LOG("delete=%08lx", F1(HRESULT, other, r.v, DeleteChild, cam)); one("deleted", w);
  place(cam, 0, 0, -14, 0); one("collapsed", w);
  world(cam, NULL); one("collapsed, read", w);
  LOG("render=%08lx", render(w, scene, r.v)); one("collapsed, rendered", w);
  place(cam, 0, 0, -15, 1); one("moved to -15", w);
  world(cam, NULL); one("read", w);
  drop(w); drop(w2); drop(deep); drop(cam); drop(side); drop(other); drop(scene); drop(rdev);
}
typedef HRESULT (WINAPI *List)(void *, DWORD *, void **);
static void lists(Root r) {
  void *a = frame(r, NULL), *b = frame(r, a), *c = frame(r, a), *d = frame(r, NULL);
  void *q = as(a, &IID_IDirect3DRMFrame3), *got[4];
  List get = (List)(*(void ***)q)[32];
  int i;
  DWORD n;
  known[0] = a; known[1] = b; known[2] = c; known[3] = d;
  line("lists v%d", r.v);
  array("created", a, r.v, 0);
  F1(HRESULT, a, r.v, AddVisual, b);
  F1(HRESULT, a, r.v, AddVisual, d);
  n = 77;
  TRY("no buffer", LOG("no buffer=%08lx n=%lu", get(q, &n, NULL), n));
  TRY("no count", LOG("no count=%08lx", get(q, NULL, got)));
  for (i = 0; i < 5; ++i) {
    static const DWORD sizes[] = {0, 1, 2, 3, 4};
    memset(got, 0, sizeof got);
    n = sizes[i];
    TRY("list", LOG("list %lu=%08lx n=%lu %d %d %d refs=%lu", sizes[i], get(q, &n, got), n,
        got[0] ? name(got[0]) : -1, got[1] ? name(got[1]) : -1, got[2] ? name(got[2]) : -1, refs(b)));
  }
  {
    void *l[3] = {0};
    F1(HRESULT, a, r.v, GetChildren, &l[0]);
    F1(HRESULT, a, r.v, GetLights, &l[1]);
    if (r.v < 3) F1(HRESULT, a, r.v, GetVisuals, &l[2]);
    for (i = 0; i < 3; ++i) if (l[i]) {
      void *e = NULL;
      TRY("array query", LOG("array query %d=%08lx", i, IUnknown_QueryInterface(U(l[i]), &IID_IUnknown, &e)));
      LOG("array add=%lu", IUnknown_AddRef(U(l[i])));
      LOG("array release=%lu %lu", IUnknown_Release(U(l[i])), IUnknown_Release(U(l[i])));
    }
  }
  TRY("absent visual", LOG("absent visual=%08lx", F1(HRESULT, a, r.v, DeleteVisual, c)));
  if (r.v < 3) TRY("null visual", LOG("null visual=%08lx %08lx", F1(HRESULT, a, r.v, AddVisual, NULL), F1(HRESULT, a, r.v, DeleteVisual, NULL)));
  drop(q);
  LOG("release a=%lu b=%lu c=%lu d=%lu", IUnknown_Release(U(a)), refs(b), refs(c), refs(d));
  memset(known, 0, sizeof known);
}
static void scenes(Root r) {
  int v = r.v, i;
  void *a = frame(r, NULL), *b = frame(r, a), *c = frame(r, b), *d = frame(r, NULL);
  line("scenes v%d", v);
  F1(HRESULT, a, v, SetSceneBackground, 0xff112233);
  LOG("grandchild=%08lx", F0(DWORD, c, v, GetSceneBackground));
  F1(HRESULT, d, v, SetSceneBackground, 0xff445566);
  F1(HRESULT, d, v, AddChild, b);
  LOG("moved b=%08lx c=%08lx", F0(DWORD, b, v, GetSceneBackground), F0(DWORD, c, v, GetSceneBackground));
  LOG("child color=%08lx", F1(HRESULT, b, v, SetColor, 0x80102030));
  LOG("got b=%08lx c=%08lx d=%08lx", F0(DWORD, b, v, GetColor), F0(DWORD, c, v, GetColor), F0(DWORD, d, v, GetColor));
  for (i = 0; i < 4; ++i) {
    static const float z[][3] = {{2, .5f, 3}, {1, 1, 1}, {0, 1, 1}, {-1, 2, 0}};
    D3DVECTOR s = {1, 2, 3}, t = {9, 9, 9}, u = {9, 9, 9};
    D3DRMMATRIX4D m = {{0}};
    IDirect3DRMFrame *g = as(b, &IID_IDirect3DRMFrame);
    m[0][1] = z[i][0]; m[1][0] = -z[i][1]; m[2][2] = z[i][2]; m[3][3] = 1;
    m[3][0] = 5; m[3][1] = 6; m[3][2] = 7;
    IDirect3DRMFrame_AddTransform(g, D3DRMCOMBINE_REPLACE, m);
    drop(g);
    LOG("to %d=%08lx %08lx %08lx %08lx", i, ((HRESULT (WINAPI *)(void *, D3DVECTOR *, D3DVECTOR *))FN(b, v, Transform))(b, &t, &s),
        bits(t.x), bits(t.y), bits(t.z));
    LOG("from %d=%08lx %08lx %08lx %08lx", i, ((HRESULT (WINAPI *)(void *, D3DVECTOR *, D3DVECTOR *))FN(b, v, InverseTransform))(b, &u, &s),
        bits(u.x), bits(u.y), bits(u.z));
  }
  drop(c); drop(b); drop(a); drop(d);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  IDirect3DRM *rm = NULL;
  Root r[3];
  int i;
  guard_start("C:\\CAMERA.TXT");
  make_rm = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make_rm || make_rm(&rm)) return 1;
  r[0].p = rm; r[0].v = 1;
  r[1].p = as(rm, &IID_IDirect3DRM2); r[1].v = 2;
  r[2].p = as(rm, &IID_IDirect3DRM3); r[2].v = 3;
  for (i = 0; i < 3; ++i) { TRY("scenes", scenes(r[i])); TRY("lists", lists(r[i])); }
  LOG("screen=%08lx", screen());
  if (dev) for (i = 1; i < 3; ++i) { TRY("cameras", cameras(r[i])); TRY("stale", stale(r[i])); }
  line("done");
  fclose(out);
  ExitProcess(0);
}
