/* Retained Mode meshes and image textures on Windows 98 SE: identity,
   lifetime, groups, vertices, attributes and callbacks. Draws nothing. */
#define COBJMACROS
#define CINTERFACE
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>
#include <d3drm.h>
#include <stdarg.h>
#include <stdio.h>

#include "../probe-d3drm-scene/guard.h"
#define U(p) ((IUnknown *)(p))
static ULONG refs(void *p) {
  if (!p) return 0;
  IUnknown_AddRef(U(p));
  return IUnknown_Release(U(p));
}
static DWORD bits(float f) { DWORD d; memcpy(&d, &f, 4); return d; }
static HRESULT (WINAPI *make_rm)(IDirect3DRM **);
typedef struct { void *p; int v; } Root;
static IDirect3DRM *rm;
#define ROOT(r, n) (*(void ***)(r).p)[n]
static void drop(void *p) { if (p) IUnknown_Release(U(p)); }
static const GUID *const ids[] = {
  &IID_IDirect3DRMMesh, &IID_IDirect3DRMTexture, &IID_IDirect3DRMTexture2, &IID_IDirect3DRMTexture3,
  &IID_IDirect3DRMVisual, &IID_IDirect3DRMObject, &IID_IDirect3DRMObject2, &IID_IUnknown, &IID_IDirect3DRMFrame };
static void identity(void *p) {
  void *q[9];
  int i, j;
  for (i = 0; i < 9; ++i) {
    HRESULT hr;
    q[i] = (void *)1;
    hr = IUnknown_QueryInterface(U(p), ids[i], &q[i]);
    for (j = 0; j < i && q[j] != q[i]; ++j) {}
    line("query %d=%08lx original=%d alias=%d null=%d", i, hr, q[i] == p, j, !q[i]);
    if (hr) q[i] = NULL;
  }
  for (i = 0; i < 9; ++i) if (q[i]) {
    unsigned m = 0;
    for (j = 0; j < 9; ++j) {
      void *t = NULL;
      if (!IUnknown_QueryInterface(U(q[i]), ids[j], &t)) { if (t == q[j]) m |= 1u << j; drop(t); }
    }
    line("from %d match=%03x", i, m);
  }
  for (i = 0; i < 9; ++i) drop(q[i]);
}
static void __cdecl gone(IDirect3DRMObject *o, void *arg) {
  LOG("destroyed key=%lu app=%08lx", (DWORD)arg, IDirect3DRMObject_GetAppData(o));
}
static void object(IDirect3DRMObject *o) {
  char s[32];
  DWORD n = 32;
  HRESULT hr;
  LOG("app default=%08lx set=%08lx got=%08lx", IDirect3DRMObject_GetAppData(o),
       IDirect3DRMObject_SetAppData(o, 0x1234), IDirect3DRMObject_GetAppData(o));
  hr = IDirect3DRMObject_GetClassName(o, &n, s);
  line("class=%08lx %lu %s", hr, n, hr ? "" : s);
  n = 32;
  hr = IDirect3DRMObject_GetName(o, &n, s);
  line("name=%08lx %lu", hr, n);
  LOG("callbacks=%08lx %08lx %08lx delete=%08lx missing=%08lx",
       IDirect3DRMObject_AddDestroyCallback(o, gone, (void *)1),
       IDirect3DRMObject_AddDestroyCallback(o, gone, (void *)2),
       IDirect3DRMObject_AddDestroyCallback(o, gone, (void *)3),
       IDirect3DRMObject_DeleteDestroyCallback(o, gone, (void *)2),
       IDirect3DRMObject_DeleteDestroyCallback(o, gone, (void *)9));
  TRY("null callback", LOG("null callback=%08lx", IDirect3DRMObject_AddDestroyCallback(o, NULL, NULL)));
}
static void vertex(const char *t, D3DRMVERTEX *v) {
  line("%s %08lx %08lx %08lx n %08lx %08lx %08lx t %08lx %08lx c %08lx", t, bits(v->position.x), bits(v->position.y),
       bits(v->position.z), bits(v->normal.x), bits(v->normal.y), bits(v->normal.z), bits(v->tu), bits(v->tv), v->color);
}
static void group(IDirect3DRMMesh *m, LONG id) {
  unsigned v = 77, f = 77, per = 77, data[32], i;
  DWORD size = 32;
  HRESULT hr;
  memset(data, 0xee, sizeof data);
  hr = IDirect3DRMMesh_GetGroup(m, id, &v, &f, &per, &size, data);
  fprintf(out, "group %ld=%08lx v=%u f=%u per=%u size=%lu:", id, hr, v, f, per, size);
  if (!hr) for (i = 0; i < size && i < 32; ++i) fprintf(out, " %u", data[i]);
  fputc('\n', out);
  size = 99;
  hr = IDirect3DRMMesh_GetGroup(m, id, NULL, NULL, NULL, &size, NULL);
  TRY("size only", line("size only=%08lx %lu", hr, size));
  size = 2; memset(data, 0xee, sizeof data);
  hr = IDirect3DRMMesh_GetGroup(m, id, NULL, NULL, NULL, &size, data);
  line("short=%08lx %lu %08x %08x %08x", hr, size, data[0], data[1], data[2]);
}
static void attributes(IDirect3DRMMesh *m, LONG id) {
  IDirect3DRMTexture *t = (void *)1;
  IDirect3DRMMaterial *k = (void *)1;
  HRESULT h1 = IDirect3DRMMesh_GetGroupTexture(m, id, &t), h2 = IDirect3DRMMesh_GetGroupMaterial(m, id, &k);
  LOG("attributes %ld color=%08lx mapping=%lx quality=%lx texture=%08lx null=%d material=%08lx null=%d", id,
       IDirect3DRMMesh_GetGroupColor(m, id), IDirect3DRMMesh_GetGroupMapping(m, id),
       IDirect3DRMMesh_GetGroupQuality(m, id), h1, !t, h2, !k);
  if (t && t != (void *)1) drop(t);
  if (k && k != (void *)1) drop(k);
}
static void box(IDirect3DRMMesh *m) {
  D3DRMBOX b;
  HRESULT hr;
  memset(&b, 0x55, sizeof b);
  hr = IDirect3DRMMesh_GetBox(m, &b);
  LOG("box=%08lx %08lx %08lx %08lx to %08lx %08lx %08lx", hr, bits(b.min.x), bits(b.min.y), bits(b.min.z),
       bits(b.max.x), bits(b.max.y), bits(b.max.z));
}
static D3DRMIMAGE image;
static unsigned char pixels[64];
static D3DRMPALETTEENTRY pal[256];
static void picture(void) {
  memset(&image, 0, sizeof image);
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = pixels;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
}
static IDirect3DRMTexture *texture(Root r, HRESULT *hr) {
  IDirect3DRMTexture *t = (void *)1;
  *hr = ((HRESULT (WINAPI *)(void *, D3DRMIMAGE *, IDirect3DRMTexture **))ROOT(r, 10))(r.p, &image, &t);
  return t == (void *)1 ? NULL : t;
}
static void mesh(Root r) {
  static unsigned quad[] = {0, 1, 2, 0, 2, 3}, mixed[] = {3, 0, 1, 2, 4, 0, 1, 2, 3}, bad[] = {0, 1, 9};
  IDirect3DRMMesh *m = NULL, *c = NULL, *c2 = NULL;
  IDirect3DRMTexture *t;
  D3DRMVERTEX v[4], w[6];
  D3DRMGROUPINDEX id = 55;
  HRESULT hr = ((HRESULT (WINAPI *)(void *, void **))ROOT(r, 5))(r.p, (void **)&m);
  int i;
  ULONG before = refs(rm);
  LOG("mesh v%d=%08lx refs=%lu root=%lu", r.v, hr, refs(m), before);
  identity(m);
  object((IDirect3DRMObject *)m);
  LOG("count=%u", IDirect3DRMMesh_GetGroupCount(m));
  box(m);
  attributes(m, 0);
  LOG("add=%08lx id=%ld", IDirect3DRMMesh_AddGroup(m, 4, 2, 3, quad, &id), id);
  LOG("add mixed=%08lx id=%ld", IDirect3DRMMesh_AddGroup(m, 4, 2, 0, mixed, &id), id);
  TRY("bad index", LOG("bad index=%08lx id=%ld", IDirect3DRMMesh_AddGroup(m, 4, 1, 3, bad, &id), id));
  TRY("no vertices", LOG("no vertices=%08lx id=%ld", IDirect3DRMMesh_AddGroup(m, 0, 0, 3, quad, &id), id));
  TRY("null data", LOG("null data=%08lx id=%ld", IDirect3DRMMesh_AddGroup(m, 4, 2, 3, NULL, &id), id));
  TRY("null id", LOG("null id=%08lx", IDirect3DRMMesh_AddGroup(m, 4, 2, 3, quad, NULL)));
  LOG("count=%u", IDirect3DRMMesh_GetGroupCount(m));
  for (i = 0; i < 2; ++i) group(m, i);
  group(m, 100);
  attributes(m, 0); attributes(m, 100);
  box(m);
  hr = IDirect3DRMMesh_GetVertices(m, 0, 0, 1, w);
  line("fresh vertices=%08lx", hr);
  if (!hr) vertex("fresh", w);
  for (i = 0; i < 4; ++i) {
    v[i].position.x = i; v[i].position.y = i * i - 2; v[i].position.z = 5 - i;
    v[i].normal.x = 0; v[i].normal.y = 0; v[i].normal.z = -2;
    v[i].tu = i * .25f; v[i].tv = 1 - i * .25f; v[i].color = 0x10203040 + i;
  }
  LOG("set=%08lx", IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v));
  TRY("past end", LOG("past end=%08lx", IDirect3DRMMesh_SetVertices(m, 0, 2, 4, v)));
  TRY("wrong group", LOG("wrong group=%08lx", IDirect3DRMMesh_SetVertices(m, 100, 0, 4, v)));
  memset(w, 0, sizeof w);
  LOG("get=%08lx", IDirect3DRMMesh_GetVertices(m, 0, 0, 4, w));
  for (i = 0; i < 4; ++i) vertex("v", w + i);
  LOG("get part=%08lx", IDirect3DRMMesh_GetVertices(m, 0, 3, 1, w));
  vertex("v3", w);
  TRY("get past", LOG("get past=%08lx", IDirect3DRMMesh_GetVertices(m, 0, 3, 3, w)));
  box(m);
  LOG("color=%08lx", IDirect3DRMMesh_SetGroupColor(m, 0, 0x12345678)); attributes(m, 0);
  LOG("rgb=%08lx", IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, .5f, .25f)); attributes(m, 0);
  LOG("mapping=%08lx", IDirect3DRMMesh_SetGroupMapping(m, 0, 7)); attributes(m, 0);
  LOG("mapping high=%08lx", IDirect3DRMMesh_SetGroupMapping(m, 0, 0x10)); attributes(m, 0);
  LOG("quality=%08lx", IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_FLAT)); attributes(m, 0);
  LOG("quality odd=%08lx", IDirect3DRMMesh_SetGroupQuality(m, 0, 0x12345)); attributes(m, 0);
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_FLAT);
  TRY("wrong color", LOG("wrong color=%08lx rgb=%08lx mapping=%08lx quality=%08lx", IDirect3DRMMesh_SetGroupColor(m, 100, 0),
       IDirect3DRMMesh_SetGroupColorRGB(m, 100, 0, 0, 0), IDirect3DRMMesh_SetGroupMapping(m, 100, 0),
       IDirect3DRMMesh_SetGroupQuality(m, 100, 0)));
  LOG("all colors=%08lx", IDirect3DRMMesh_SetGroupColor(m, D3DRMGROUP_ALLGROUPS, 0xff00ff00));
  attributes(m, 0); attributes(m, 1); attributes(m, D3DRMGROUP_ALLGROUPS);
  picture();
  t = texture(r, &hr);
  LOG("texture=%08lx refs=%lu", hr, refs(t));
  LOG("set texture=%08lx refs=%lu", IDirect3DRMMesh_SetGroupTexture(m, 0, t), refs(t));
  LOG("again=%08lx refs=%lu", IDirect3DRMMesh_SetGroupTexture(m, 0, t), refs(t));
  LOG("other group=%08lx refs=%lu", IDirect3DRMMesh_SetGroupTexture(m, 1, t), refs(t));
  {
    IDirect3DRMTexture *g = NULL;
    hr = IDirect3DRMMesh_GetGroupTexture(m, 0, &g);
    LOG("get texture=%08lx same=%d refs=%lu", hr, g == t, refs(t));
    drop(g);
  }
  hr = IDirect3DRMMesh_Clone(m, NULL, &IID_IDirect3DRMMesh, (void **)&c);
  LOG("clone=%08lx same=%d refs=%lu mesh=%lu texture=%lu app=%08lx", hr, c == m, refs(c), refs(m), refs(t),
       c ? IDirect3DRMMesh_GetAppData(c) : 0);
  if (!hr && c) {
    LOG("clone count=%u", IDirect3DRMMesh_GetGroupCount(c));
    group(c, 0); attributes(c, 0);
    v[0].position.x = 50;
    LOG("change original=%08lx", IDirect3DRMMesh_SetVertices(m, 0, 0, 1, v));
    IDirect3DRMMesh_GetVertices(c, 0, 0, 1, w); vertex("clone v0", w);
    v[1].position.x = 60;
    LOG("change clone=%08lx", IDirect3DRMMesh_SetVertices(c, 0, 1, 1, v + 1));
    IDirect3DRMMesh_GetVertices(m, 0, 1, 1, w); vertex("original v1", w);
    IDirect3DRMMesh_GetVertices(c, 0, 1, 1, w); vertex("clone v1", w);
    IDirect3DRMMesh_SetGroupColor(c, 0, 0xff112233); attributes(m, 0); attributes(c, 0);
    IDirect3DRMMesh_SetGroupTexture(c, 0, NULL);
    LOG("clone texture dropped, refs=%lu", refs(t));
    hr = IDirect3DRMMesh_Clone(c, NULL, &IID_IDirect3DRMMesh, (void **)&c2);
    line("second clone=%08lx", hr);
    LOG("release clone=%lu", IDirect3DRMMesh_Release(c));
    if (c2) { box(c2); drop(c2); }
  }
  LOG("scale=%08lx", IDirect3DRMMesh_Scale(m, 2, 3, 4)); box(m);
  IDirect3DRMMesh_GetVertices(m, 0, 1, 1, w); vertex("scaled", w);
  LOG("translate=%08lx", IDirect3DRMMesh_Translate(m, 1, 2, 3)); box(m);
  IDirect3DRMMesh_GetVertices(m, 0, 1, 1, w); vertex("moved", w);
  TRY("null texture", LOG("null texture=%08lx refs=%lu", IDirect3DRMMesh_SetGroupTexture(m, 0, NULL), refs(t)));
  attributes(m, 0);
  LOG("mesh release=%lu", IDirect3DRMMesh_Release(m));
  LOG("texture left=%lu", refs(t));
  drop(t);
  LOG("root=%lu", refs(rm));
}
static void textures(Root r) {
  static const int sizes[][2] = {{8, 8}, {6, 8}, {8, 6}, {16, 8}, {1, 1}, {256, 256}, {0, 8}, {512, 8}};
  static unsigned char big[1 << 18];
  IDirect3DRMTexture *t;
  D3DRMIMAGE *g;
  HRESULT hr;
  D3DVALUE x = -1, y = -1;
  LONG px = 77, py = 77;
  int i;
  DWORD base;
  picture();
  line("textures v%d", r.v);
  base = refs(rm);
  t = texture(r, &hr);
  LOG("textures v%d=%08lx refs=%lu root=%ld", r.v, hr, refs(t), (long)refs(rm) - (long)base);
  if (!t) return;
  identity(t);
  object((IDirect3DRMObject *)t);
  g = IDirect3DRMTexture_GetImage(t);
  line("image same=%d w=%d buffer=%d", g == &image, g ? g->width : -1, g && g->buffer1 == pixels);
  LOG("colors=%lu shades=%lu decal scale=%ld transparent=%d color=%08lx", IDirect3DRMTexture_GetColors(t),
       IDirect3DRMTexture_GetShades(t), IDirect3DRMTexture_GetDecalScale(t), IDirect3DRMTexture_GetDecalTransparency(t),
       t->lpVtbl->GetDecalTransparentColor(t));
  hr = IDirect3DRMTexture_GetDecalSize(t, &x, &y);
  line("decal size=%08lx %g %g", hr, x, y);
  hr = IDirect3DRMTexture_GetDecalOrigin(t, &px, &py);
  line("origin=%08lx %ld %ld", hr, px, py);
  for (i = 0; i < 4; ++i) {
    static const DWORD n[] = {8, 256, 0, 300};
    HRESULT h1 = IDirect3DRMTexture_SetColors(t, n[i]);
    DWORD a = IDirect3DRMTexture_GetColors(t);
    HRESULT h2 = IDirect3DRMTexture_SetShades(t, n[i]);
    LOG("colors %lu=%08lx %lu shades=%08lx %lu", n[i], h1, a, h2, IDirect3DRMTexture_GetShades(t));
  }
  LOG("transparency=%08lx %d color=%08lx %08lx", IDirect3DRMTexture_SetDecalTransparency(t, 5),
       IDirect3DRMTexture_GetDecalTransparency(t), t->lpVtbl->SetDecalTransparentColor(t, 0x123456),
       t->lpVtbl->GetDecalTransparentColor(t));
  if (r.v != 3) {
    LOG("changed=%08lx %08lx %08lx", IDirect3DRMTexture_Changed(t, TRUE, FALSE),
         IDirect3DRMTexture_Changed(t, FALSE, TRUE), IDirect3DRMTexture_Changed(t, FALSE, FALSE));
    image.width = 6;
    LOG("changed bad size=%08lx", IDirect3DRMTexture_Changed(t, TRUE, FALSE));
    image.width = 8;
    image.buffer1 = NULL;
    LOG("changed no buffer=%08lx", IDirect3DRMTexture_Changed(t, TRUE, FALSE));
    image.buffer1 = pixels;
  }
  LOG("release=%lu", IDirect3DRMTexture_Release(t));
  LOG("root=%ld", (long)refs(rm) - (long)base);
  for (i = 0; i < 8; ++i) {
    picture();
    image.width = image.bytes_per_line = sizes[i][0]; image.height = sizes[i][1];
    image.buffer1 = big;
    if (i == 4) image.bytes_per_line = 4;
    t = texture(r, &hr);
    line("size %dx%d=%08lx made=%d", sizes[i][0], sizes[i][1], hr, !!t);
    drop(t);
  }
  for (i = 0; i < 9; ++i) {
    static const char *tag[] = {"no buffer", "no palette", "size 0", "size 16", "aspect 0", "depth 4", "rgb set", "masks 0", "masks ff"};
    picture();
    if (i == 0) image.buffer1 = NULL;
    if (i == 1) image.palette = NULL;
    if (i == 2) image.palette_size = 0;
    if (i == 3) image.palette_size = 16;
    if (i == 4) image.aspectx = image.aspecty = 0;
    if (i == 5) image.depth = 4;
    if (i == 6) image.rgb = 1;
    if (i == 7) image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0;
    if (i == 8) image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xff;
    t = texture(r, &hr);
    line("%s=%08lx made=%d", tag[i], hr, !!t);
    drop(t);
  }
  t = (void *)1;
  hr = ((HRESULT (WINAPI *)(void *, D3DRMIMAGE *, IDirect3DRMTexture **))ROOT(r, 10))(r.p, NULL, &t);
  TRY("null image", LOG("null image=%08lx null=%d kept=%d", hr, !t, t == (void *)1));
}
/* A frame's texture, and what holds one. */
static void frame_texture(Root r) {
  IDirect3DRMFrame *f = NULL;
  void *raw = NULL;
  IDirect3DRMTexture *t, *g = NULL;
  HRESULT hr;
  picture();
  t = texture(r, &hr);
  ((HRESULT (WINAPI *)(void *, void *, void **))ROOT(r, 4))(r.p, NULL, &raw);
  IUnknown_QueryInterface(U(raw), &IID_IDirect3DRMFrame, (void **)&f);
  LOG("frame texture v%d=%08lx refs=%lu", r.v, IDirect3DRMFrame_SetTexture(f, t), refs(t));
  hr = IDirect3DRMFrame_GetTexture(f, &g);
  LOG("get=%08lx same=%d refs=%lu", hr, g == t, refs(t));
  drop(g);
  LOG("again=%08lx refs=%lu", IDirect3DRMFrame_SetTexture(f, t), refs(t));
  LOG("background image=%08lx refs=%lu", IDirect3DRMFrame_SetSceneBackgroundImage(f, t), refs(t));
  LOG("clear=%08lx refs=%lu", IDirect3DRMFrame_SetTexture(f, NULL), refs(t));
  IDirect3DRMFrame_SetTexture(f, t);
  drop(f);
  LOG("frame release=%lu texture=%lu", IUnknown_Release(U(raw)), refs(t));
  drop(t);
}
typedef HRESULT (WINAPI *DrawCreate)(GUID *, IDirectDraw **, IUnknown *);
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
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  Root r[3];
  int i;
  guard_start("C:\\MESH.TXT");
  make_rm = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make_rm || make_rm(&rm)) return 1;
  r[0].p = rm; r[0].v = 1;
  IDirect3DRM_QueryInterface(rm, &IID_IDirect3DRM2, &r[1].p); r[1].v = 2;
  IDirect3DRM_QueryInterface(rm, &IID_IDirect3DRM3, &r[2].p); r[2].v = 3;
  LOG("screen=%08lx", screen());
  {
    IDirect3DRMDevice *made = NULL;
    LOG("device=%08lx", IDirect3DRM_CreateDeviceFromD3D(rm, (IDirect3D *)d3d, (IDirect3DDevice *)dev, &made));
  }
  for (i = 0; i < 256; ++i) { pal[i].red = i; pal[i].green = 255 - i; pal[i].blue = i / 2; pal[i].flags = 0; }
  for (i = 0; i < 64; ++i) pixels[i] = i * 4;
  for (i = 0; i < 3; ++i) {
    TRY("textures", textures(r[i]));
    TRY("mesh", mesh(r[i]));
    TRY("frame texture", frame_texture(r[i]));
  }
  line("done");
  fclose(out);
  ExitProcess(0);
}
