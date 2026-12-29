/* Retained Mode scene state on Windows 98 SE: children and lights of
   frames, frame and scene colors, material modes, viewport cameras,
   projections and coordinate transforms. Draws nothing. */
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
static const GUID *const frame_iid[] = {
  &IID_IDirect3DRMFrame, &IID_IDirect3DRMFrame2, &IID_IDirect3DRMFrame3 };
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
static void parentage(const char *tag, void *f) {
  IDirect3DRMFrame *g = as(f, &IID_IDirect3DRMFrame), *p = NULL, *s = NULL;
  IDirect3DRMFrame_GetParent(g, &p);
  IDirect3DRMFrame_GetScene(g, &s);
  line("%s parent=%d scene=%d", tag, name(p), name(s));
  drop(p); drop(s); drop(g);
}
static void children(Root r) {
  int v = r.v;
  void *a = frame(r, NULL), *b = frame(r, NULL), *c = frame(r, NULL), *d = frame(r, NULL);
  known[0] = a; known[1] = b; known[2] = c; known[3] = d;
  line("children v%d", v);
  array("none", a, v, 0);
  place(a, 10, 20, 30, 2); place(b, 1, 2, 3, 1); place(c, 5, 6, 7, 4); place(d, -1, -2, -3, 1);
  LOG("add b=%08lx refs a=%lu b=%lu", F1(HRESULT, a, v, AddChild, b), refs(a), refs(b));
  matrix("b in a", b);
  parentage("b", b);
  LOG("add c=%08lx", F1(HRESULT, a, v, AddChild, c));
  LOG("add d=%08lx", F1(HRESULT, a, v, AddChild, d));
  array("a", a, v, 0);
  LOG("again b=%08lx refs=%lu", F1(HRESULT, a, v, AddChild, b), refs(b));
  array("a", a, v, 0);
  matrix("b again", b);
  LOG("move b to c=%08lx refs b=%lu", F1(HRESULT, c, v, AddChild, b), refs(b));
  array("a", a, v, 0); array("c", c, v, 0);
  matrix("b in c", b);
  parentage("b", b);
  TRY("null child", LOG("null child=%08lx", F1(HRESULT, a, v, AddChild, NULL)));
  LOG("delete b from a=%08lx refs=%lu", F1(HRESULT, a, v, DeleteChild, b), refs(b));
  array("c", c, v, 0);
  LOG("delete b from c=%08lx refs=%lu", F1(HRESULT, c, v, DeleteChild, b), refs(b));
  matrix("b deleted", b);
  parentage("b", b);
  LOG("delete again=%08lx refs=%lu", F1(HRESULT, c, v, DeleteChild, b), refs(b));
  TRY("delete null", LOG("delete null=%08lx", F1(HRESULT, c, v, DeleteChild, NULL)));
  LOG("readd b=%08lx", F1(HRESULT, a, v, AddChild, b));
  matrix("b readded", b);
  array("a", a, v, 0);
  LOG("only owner: release b=%lu", IUnknown_Release(U(b)));
  known[1] = NULL;
  array("a", a, v, 0);
  LOG("release a=%lu refs c=%lu d=%lu", IUnknown_Release(U(a)), refs(c), refs(d));
  known[0] = NULL;
  parentage("c", c);
  LOG("release c=%lu d=%lu", IUnknown_Release(U(c)), IUnknown_Release(U(d)));
  known[2] = known[3] = NULL;
}
static void lights(Root r) {
  int v = r.v;
  void *a = frame(r, NULL), *b = frame(r, NULL);
  IDirect3DRMLight *l = NULL, *k = NULL;
  ((HRESULT (WINAPI *)(void *, DWORD, D3DCOLOR, void **))(*(void ***)r.p)[11])(r.p, 0, 0xffffff, (void **)&l);
  ((HRESULT (WINAPI *)(void *, DWORD, D3DCOLOR, void **))(*(void ***)r.p)[11])(r.p, 1, 0xffffff, (void **)&k);
  known[0] = a; known[1] = b; known[2] = l; known[3] = k;
  line("lights v%d", v);
  array("none", a, v, 2);
  F1(HRESULT, a, v, AddLight, l); F1(HRESULT, a, v, AddLight, k);
  array("a", a, v, 2);
  F1(HRESULT, a, v, AddLight, l);
  array("again", a, v, 2);
  TRY("wrong frame", LOG("wrong frame=%08lx refs=%lu", F1(HRESULT, b, v, DeleteLight, l), refs(l)));
  LOG("delete=%08lx refs=%lu", F1(HRESULT, a, v, DeleteLight, l), refs(l));
  array("a", a, v, 2);
  LOG("twice=%08lx refs=%lu null=%08lx add null=%08lx", F1(HRESULT, a, v, DeleteLight, l), refs(l),
       F1(HRESULT, a, v, DeleteLight, NULL), F1(HRESULT, a, v, AddLight, NULL));
  drop(a); drop(b); drop(l); drop(k);
  memset(known, 0, sizeof known);
}
#define RGB3(p, v, m, r, g, b) (((HRESULT (WINAPI *)(void *, float, float, float))FN(p, v, m))(p, r, g, b))
static void colors(Root r) {
  int v = r.v, i;
  static const float c[][3] = {{1, 0, .5f}, {.25f, .75f, .1f}, {2, -1, .999f}, {.0019f, .0021f, .5019f}};
  void *a = frame(r, NULL), *b = frame(r, a);
  IDirect3DRMTexture *t = (void *)1;
  line("colors v%d", v);
  LOG("default color=%08lx background=%08lx mode=%lu sort=%lu z=%lu app=%08lx",
       F0(DWORD, a, v, GetColor), F0(DWORD, a, v, GetSceneBackground), F0(DWORD, a, v, GetMaterialMode),
       F0(DWORD, a, v, GetSortMode), F0(DWORD, a, v, GetZbufferMode), F0(DWORD, a, v, GetAppData));
  LOG("child color=%08lx background=%08lx mode=%lu", F0(DWORD, b, v, GetColor),
       F0(DWORD, b, v, GetSceneBackground), F0(DWORD, b, v, GetMaterialMode));
  LOG("set color=%08lx got=%08lx child=%08lx", F1(HRESULT, a, v, SetColor, 0x12345678),
       F0(DWORD, a, v, GetColor), F0(DWORD, b, v, GetColor));
  for (i = 0; i < 4; ++i) {
    HRESULT h1 = RGB3(a, v, SetColorRGB, c[i][0], c[i][1], c[i][2]);
    HRESULT h2 = RGB3(a, v, SetSceneBackgroundRGB, c[i][0], c[i][1], c[i][2]);
    LOG("rgb %d=%08lx %08lx background=%08lx %08lx", i, h1, F0(DWORD, a, v, GetColor), h2,
         F0(DWORD, a, v, GetSceneBackground));
  }
  LOG("child background now=%08lx", F0(DWORD, b, v, GetSceneBackground));
  LOG("set background=%08lx got=%08lx", F1(HRESULT, a, v, SetSceneBackground, 0x12345678),
       F0(DWORD, a, v, GetSceneBackground));
  LOG("on child=%08lx child=%08lx parent=%08lx", F1(HRESULT, b, v, SetSceneBackground, 0x00abcdef),
       F0(DWORD, b, v, GetSceneBackground), F0(DWORD, a, v, GetSceneBackground));
  F1(HRESULT, a, v, DeleteChild, b);
  LOG("detached child=%08lx parent=%08lx", F0(DWORD, b, v, GetSceneBackground),
       F0(DWORD, a, v, GetSceneBackground));
  for (i = 0; i < 5; ++i) {
    HRESULT hr = F1(HRESULT, a, v, SetMaterialMode, i == 4 ? -1 : i);
    LOG("mode %d=%08lx got=%lu", i, hr, F0(DWORD, a, v, GetMaterialMode));
  }
  LOG("app=%08lx got=%08lx", F1(HRESULT, a, v, SetAppData, 0xcafe1234), F0(DWORD, a, v, GetAppData));
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFrame *q = as(a, frame_iid[i]);
    LOG("view %d app=%08lx", i + 1, IDirect3DRMFrame_GetAppData(q));
    drop(q);
  }
  LOG("texture=%08lx", F1(HRESULT, a, v, GetTexture, &t));
  TRY("null", LOG("null=%d kept=%d", !t, t == (void *)1));
  TRY("set null texture", LOG("set null texture=%08lx", F1(HRESULT, a, v, SetTexture, NULL)));
  {
    D3DVECTOR s = {1, 2, 3}, d = {9, 9, 9};
    place(a, 10, 20, 30, 2); place(b, 1, 2, 3, 1);
    F1(HRESULT, a, v, AddChild, b);
    i = ((HRESULT (WINAPI *)(void *, D3DVECTOR *, D3DVECTOR *))FN(b, v, Transform))(b, &d, &s);
    LOG("transform=%08x %08lx %08lx %08lx", i, bits(d.x), bits(d.y), bits(d.z));
    i = ((HRESULT (WINAPI *)(void *, D3DVECTOR *, D3DVECTOR *))FN(b, v, InverseTransform))(b, &d, &s);
    LOG("inverse=%08x %08lx %08lx %08lx", i, bits(d.x), bits(d.y), bits(d.z));
    d = s;
    i = ((HRESULT (WINAPI *)(void *, D3DVECTOR *, D3DVECTOR *))FN(b, v, Transform))(b, &d, &d);
    LOG("in place=%08x %08lx %08lx %08lx", i, bits(d.x), bits(d.y), bits(d.z));
  }
  drop(b); drop(a);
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
static void viewports(Root r) {
  void *rdev = NULL, *cam = frame(r, NULL), *cam2, *scene = frame(r, NULL);
  void *vp = NULL, *w2;
  IDirect3DRMViewport *w;
  IDirect3DRMFrame *got = NULL;
  int v = r.v, i;
  HRESULT hr;
  known[0] = cam; known[1] = scene;
  cam2 = frame(r, scene);
  known[2] = cam2;
  hr = ((HRESULT (WINAPI *)(void *, void *, void *, void **))(*(void ***)r.p)[16])(r.p, d3d, dev, &rdev);
  line("viewports v%d device=%08lx", v, hr);
  if (hr) return;
  hr = ((HRESULT (WINAPI *)(void *, void *, void *, DWORD, DWORD, DWORD, DWORD, void **))(*(void ***)r.p)[20])
       (r.p, rdev, cam, 0, 0, 640, 480, &vp);
  LOG("viewport=%08lx cam refs=%lu cam2 refs=%lu", hr, refs(cam), refs(cam2));
  w = as(vp, &IID_IDirect3DRMViewport);
  points("default", w);
  IDirect3DRMViewport_SetFront(w, 2); IDirect3DRMViewport_SetBack(w, 50); IDirect3DRMViewport_SetField(w, .75f);
  points("ranges", w);
  place(cam, 1, 2, 3, 1);
  points("camera moved", w);
  LOG("scale off=%08lx got=%d", IDirect3DRMViewport_SetUniformScaling(w, 0), IDirect3DRMViewport_GetUniformScaling(w));
  points("nonuniform", w);
  IDirect3DRMViewport_SetUniformScaling(w, 1);
  for (i = 0; i < 6; ++i) {
    hr = IDirect3DRMViewport_SetProjection(w, i == 5 ? -1 : i);
    LOG("projection %d=%08lx got=%d", i, hr, IDirect3DRMViewport_GetProjection(w));
    if (i > 0 && i < 4) points("projected", w);
  }
  IDirect3DRMViewport_SetProjection(w, 0);
  place(scene, 0, 0, -20, 1); place(cam2, 2, 0, 0, 1);
  LOG("camera=%08lx refs cam=%lu cam2=%lu", IDirect3DRMViewport_SetCamera(w, (IDirect3DRMFrame *)cam2), refs(cam), refs(cam2));
  IDirect3DRMViewport_GetCamera(w, &got);
  LOG("get camera=%d", name(got));
  drop(got);
  points("child camera", w);
  LOG("same camera=%08lx refs=%lu", IDirect3DRMViewport_SetCamera(w, (IDirect3DRMFrame *)cam2), refs(cam2));
  TRY("null camera", LOG("null camera=%08lx refs=%lu", IDirect3DRMViewport_SetCamera(w, NULL), refs(cam2)));
  got = (void *)1;
  hr = IDirect3DRMViewport_GetCamera(w, &got);
  LOG("camera after null=%08lx %d", hr, got == (void *)1 ? -2 : name(got));
  if (got && got != (void *)1) drop(got);
  w2 = as(vp, &IID_IDirect3DRMViewport2);
  hr = IDirect3DRMViewport2_SetCamera((IDirect3DRMViewport2 *)w2, as(cam, &IID_IDirect3DRMFrame3));
  LOG("second view camera=%08lx refs=%lu (one extra)", hr, refs(cam));
  drop(cam);
  drop(w2);
  for (i = 0; i < 3; ++i) {
    static const LONG box[][4] = {{10, 20, 300, 200}, {0, 0, 640, 480}, {600, 0, 100, 10}};
    hr = IDirect3DRMViewport_Configure(w, box[i][0], box[i][1], box[i][2], box[i][3]);
    LOG("configure %d=%08lx %ld,%ld %lux%lu", i, hr, IDirect3DRMViewport_GetX(w), IDirect3DRMViewport_GetY(w),
         IDirect3DRMViewport_GetWidth(w), IDirect3DRMViewport_GetHeight(w));
    if (i == 0) points("configured", w);
  }
  drop(w);
  LOG("release viewport=%lu cam=%lu cam2=%lu device=%lu", IUnknown_Release(U(vp)), refs(cam), refs(cam2),
       IUnknown_Release(U(rdev)));
  drop(cam); drop(cam2); drop(scene);
  memset(known, 0, sizeof known);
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
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  IDirect3DRM *rm = NULL;
  Root r[3];
  int i;
  guard_start("C:\\SCENE.TXT");
  make_rm = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make_rm || make_rm(&rm)) return 1;
  r[0].p = rm; r[0].v = 1;
  r[1].p = as(rm, &IID_IDirect3DRM2); r[1].v = 2;
  r[2].p = as(rm, &IID_IDirect3DRM3); r[2].v = 3;
  for (i = 0; i < 3; ++i) {
    TRY("children", children(r[i]));
    TRY("lights", lights(r[i]));
    TRY("colors", colors(r[i]));
  }
  LOG("screen=%08lx", screen());
  if (dev) for (i = 1; i < 3; ++i) TRY("viewports", viewports(r[i]));
  line("done");
  fclose(out);
  ExitProcess(0);
}
