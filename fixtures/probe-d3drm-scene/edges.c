/* Retained Mode scene calls with what a careful program doesn't pass, on
   Windows 98 SE: other objects in place of frames, pointers the program
   can't read or write, and null outputs. Those come last, since Windows
   may not go on after them. */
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
#define BAD ((void *)16)
#define ASK(tag, ...) do { line("try %s", tag); TRY(tag, line("%s=%08lx", tag, (DWORD)(__VA_ARGS__))); } while (0)
typedef HRESULT (WINAPI *Two)(void *, void *);
typedef HRESULT (WINAPI *Three)(void *, void *, void *);
typedef HRESULT (WINAPI *Mode)(void *, DWORD, void *);
#define METHOD(p, n) ((*(void ***)(p))[n])
static void outlived(Root r) {
  void *a = frame(r, NULL), *b = frame(r, a), *c = frame(r, NULL);
  D3DRMMATRIX4D m = {{0}};
  line("outlived v%d", r.v);
  m[0][0] = m[1][1] = m[2][2] = m[3][3] = 1;
  place(a, 10, 20, 30, 2); place(b, 1, 2, 3, 1);
  LOG("delete=%08lx", F1(HRESULT, a, r.v, DeleteChild, b));
  matrix("deleted", b);
  LOG("mode 3=%08lx", ((Mode)FN(b, r.v, AddTransform))(b, 3, m));
  matrix("mode 3", b);
  F1(HRESULT, a, r.v, AddChild, b);
  matrix("added", b);
  drop(a);
  matrix("parent gone", b);
  F1(HRESULT, c, r.v, AddChild, b);
  matrix("under another", b);
  F1(HRESULT, c, r.v, DeleteChild, b);
  matrix("deleted again", b);
  drop(b); drop(c);
}
static void strangers(Root r) {
  void *f = frame(r, NULL), *g = frame(r, f), *l = NULL, *k = NULL, *list = NULL;
  void *f3 = as(f, &IID_IDirect3DRMFrame3);
  D3DRMMATRIX4D m = {{0}};
  DWORD n = 1;
  int v = r.v;
  line("strangers v%d", v);
  ((HRESULT (WINAPI *)(void *, DWORD, D3DCOLOR, void **))METHOD(r.p, 11))(r.p, 0, 0xffffff, &l);
  ((HRESULT (WINAPI *)(void *, void **))METHOD(r.p, 5))(r.p, &k);
  ASK("child light", F1(HRESULT, f, v, AddChild, l));
  ASK("child mesh", F1(HRESULT, f, v, AddChild, k));
  ASK("delete child light", F1(HRESULT, f, v, DeleteChild, l));
  ASK("light frame", F1(HRESULT, f, v, AddLight, g));
  ASK("visual light", F1(HRESULT, f, v, AddVisual, l));
  LOG("light refs=%lu mesh=%lu frame=%lu", refs(l), refs(k), refs(g));
  ASK("reference light", ((Three)METHOD(f3, 29))(f3, l, m));
  ASK("reference mesh", ((Three)METHOD(f3, 29))(f3, k, m));
  ASK("reference root", ((Three)METHOD(f3, 29))(f3, r.p, m));
  /* Pointers to nothing. */
  ASK("bad matrix", ((Mode)FN(f, v, AddTransform))(f, 0, BAD));
  matrix("after bad matrix", f);
  ASK("bad output", ((Three)METHOD(f3, 29))(f3, NULL, BAD));
  ASK("bad source", ((Three)FN(f, v, Transform))(f, m, BAD));
  ASK("bad destination", ((Three)FN(f, v, Transform))(f, BAD, m));
  ASK("bad inverse source", ((Three)FN(f, v, InverseTransform))(f, m, BAD));
  ASK("bad children", F1(HRESULT, f, v, GetChildren, BAD));
  ASK("bad parent", F1(HRESULT, f, v, GetParent, BAD));
  if (v == 3) {
    ASK("bad visuals count", ((Three)METHOD(f, 32))(f, BAD, m));
    F1(HRESULT, f, v, AddVisual, g);
    ASK("bad visuals", ((Three)METHOD(f, 32))(f, &n, BAD));
    F1(HRESULT, f, v, DeleteVisual, g);
  }
  if (!F1(HRESULT, f, v, GetChildren, &list)) {
    ASK("bad element", ((HRESULT (WINAPI *)(void *, DWORD, void *))METHOD(list, 4))(list, 0, BAD));
    ASK("null element", ((HRESULT (WINAPI *)(void *, DWORD, void *))METHOD(list, 4))(list, 0, NULL));
    LOG("list release=%lu", IUnknown_Release(U(list)));
  }
  LOG("after f=%lu g=%lu l=%lu k=%lu", refs(f), refs(g), refs(l), refs(k));
  drop(l); drop(k); drop(f3); drop(g); drop(f);
}
static void views(Root r) {
  void *rdev = NULL, *cam = frame(r, NULL), *l = NULL, *w = NULL;
  float p[4] = {0, 0, 0, 1};
  HRESULT hr = ((HRESULT (WINAPI *)(void *, void *, void *, void **))METHOD(r.p, 16))(r.p, d3d, dev, &rdev);
  line("views v%d device=%08lx", r.v, hr);
  if (hr) return;
  ((HRESULT (WINAPI *)(void *, void *, void *, DWORD, DWORD, DWORD, DWORD, void **))METHOD(r.p, 20))
      (r.p, rdev, cam, 0, 0, 640, 480, &w);
  ((HRESULT (WINAPI *)(void *, DWORD, D3DCOLOR, void **))METHOD(r.p, 11))(r.p, 0, 0xffffff, &l);
  ASK("camera light", ((Two)METHOD(w, 18))(w, l));
  LOG("light refs=%lu camera=%lu", refs(l), refs(cam));
  ASK("negative x", ((HRESULT (WINAPI *)(void *, LONG, LONG, DWORD, DWORD))METHOD(w, 22))(w, -1, 0, 10, 10));
  ASK("bad source", ((Three)METHOD(w, 20))(w, p, BAD));
  ASK("bad destination", ((Three)METHOD(w, 20))(w, BAD, p));
  ASK("bad inverse source", ((Three)METHOD(w, 21))(w, p, BAD));
  ASK("bad inverse destination", ((Three)METHOD(w, 21))(w, BAD, p));
  ASK("bad camera output", ((Two)METHOD(w, 25))(w, BAD));
  p[3] = 0;
  ASK("w of 0", ((Three)METHOD(w, 21))(w, p, p));
  line("point %08lx %08lx %08lx", bits(p[0]), bits(p[1]), bits(p[2]));
  /* The wrapper goes first: whether the viewport can still move. */
  LOG("device release=%lu", IUnknown_Release(U(rdev)));
  ASK("configure alone", ((HRESULT (WINAPI *)(void *, LONG, LONG, DWORD, DWORD))METHOD(w, 22))(w, 0, 0, 10, 10));
  drop(w); drop(l); drop(cam);
}
static void nulls(Root r) {
  void *f = frame(r, NULL), *g = frame(r, f), *f3 = as(f, &IID_IDirect3DRMFrame3), *g3 = as(g, &IID_IDirect3DRMFrame3);
  D3DRMMATRIX4D m = {{0}};
  int v = r.v;
  line("nulls v%d", v);
  place(f, 1, 2, 3, 2); place(g, 1, 2, 3, 2);
  ASK("null output, null reference", ((Three)METHOD(f3, 29))(f3, NULL, NULL));
  ASK("null output, child", ((Three)METHOD(f3, 29))(f3, g3, NULL));
  ASK("null output, itself", ((Three)METHOD(f3, 29))(f3, f3, NULL));
  ASK("null output, parent", ((Three)METHOD(g3, 29))(g3, f3, NULL));
  ASK("null source", ((Three)FN(f, v, Transform))(f, m, NULL));
  ASK("null inverse source", ((Three)FN(f, v, InverseTransform))(f, m, NULL));
  ASK("null children", F1(HRESULT, f, v, GetChildren, NULL));
  ASK("null parent", F1(HRESULT, f, v, GetParent, NULL));
  ASK("null scene", F1(HRESULT, f, v, GetScene, NULL));
  ASK("null texture", F1(HRESULT, f, v, GetTexture, NULL));
  ASK("null destination", ((Three)FN(f, v, Transform))(f, NULL, m));
  drop(f3); drop(g3); drop(g); drop(f);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  IDirect3DRM *rm = NULL;
  Root r[3];
  int i;
  guard_start("C:\\EDGES.TXT");
  make_rm = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make_rm || make_rm(&rm)) return 1;
  r[0].p = rm; r[0].v = 1;
  r[1].p = as(rm, &IID_IDirect3DRM2); r[1].v = 2;
  r[2].p = as(rm, &IID_IDirect3DRM3); r[2].v = 3;
  for (i = 0; i < 3; ++i) TRY("outlived", outlived(r[i]));
  LOG("screen=%08lx", screen());
  for (i = 0; i < 3; ++i) TRY("strangers", strangers(r[i]));
  if (dev) for (i = 1; i < 3; ++i) TRY("views", views(r[i]));
  for (i = 0; i < 3; ++i) TRY("nulls", nulls(r[i]));
  line("done");
  fclose(out);
  ExitProcess(0);
}
