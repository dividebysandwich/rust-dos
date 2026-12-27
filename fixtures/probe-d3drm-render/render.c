/* What Retained Mode draws on Windows 98 SE: Clear, Render, lights,
   material modes, qualities, textures, depth and culling, sampled from
   the back buffer of a 640x480x16 HAL device. */
#define COBJMACROS
#define CINTERFACE
#include <windows.h>
#include <initguid.h>
#include <ddraw.h>
#include <d3d.h>
#include <d3drm.h>
#include "../probe-d3drm-scene/guard.h"

typedef HRESULT (WINAPI *DrawCreate)(GUID *, IDirectDraw **, IUnknown *);
static IDirectDraw *dd;
static IDirect3D2 *d3d;
static IDirect3DDevice2 *dev;
static IDirectDrawSurface *back, *front;
static IDirect3DRM2 *rm;
static IDirect3DRMDevice2 *rdev;
static IDirect3DRMViewport *view;
static IDirect3DRMFrame2 *scene, *cam, *body;
static unsigned char tex[64];
static D3DRMPALETTEENTRY pal[256];
static D3DRMIMAGE image;

static HRESULT screen(void) {
  static DDSURFACEDESC s;
  DDSCAPS caps = {DDSCAPS_BACKBUFFER};
  IDirectDrawSurface *z;
  HWND w = CreateWindowA("STATIC", "render", WS_POPUP | WS_VISIBLE, 0, 0, 640, 480, 0, 0, GetModuleHandleA(0), 0);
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
/* Nine points of the back buffer, as 565 words. */
static void sample(const char *tag) {
  static const int at[][2] = {{320, 240}, {250, 170}, {390, 170}, {250, 310}, {390, 310},
                              {320, 170}, {250, 240}, {10, 10}, {620, 470}};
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
  for (i = 0; i < 9; ++i)
    fprintf(out, " %04x", *(unsigned short *)((char *)s.lpSurface + at[i][1] * s.lPitch + at[i][0] * 2));
  fputc('\n', out);
  IDirectDrawSurface_Unlock(back, NULL);
  out_flush();
}
static void paint(DWORD c) {
  DDBLTFX fx;
  memset(&fx, 0, sizeof fx);
  fx.dwSize = sizeof fx;
  fx.dwFillColor = c;
  IDirectDrawSurface_Blt(back, NULL, NULL, NULL, DDBLT_COLORFILL | DDBLT_WAIT, &fx);
}
static void frame(const char *tag) {
  HRESULT h1 = IDirect3DRMViewport_Clear(view);
  HRESULT h2 = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (h1 || h2) line("clear=%08lx render=%08lx", h1, h2);
  sample(tag);
}
/* A square of half size h at depth z facing the camera, or away. */
static IDirect3DRMMesh *square(float h, float z, int away) {
  static unsigned faces[] = {0, 1, 2, 0, 2, 3}, turned[] = {0, 2, 1, 0, 3, 2};
  D3DRMVERTEX v[4];
  IDirect3DRMMesh *m = NULL;
  D3DRMGROUPINDEX id;
  int i;
  IDirect3DRM2_CreateMesh(rm, &m);
  IDirect3DRMMesh_AddGroup(m, 4, 2, 3, away ? turned : faces, &id);
  for (i = 0; i < 4; ++i) {
    v[i].position.x = i == 1 || i == 2 ? h : -h;
    v[i].position.y = i < 2 ? h : -h;
    v[i].position.z = z;
    v[i].normal.x = v[i].normal.y = 0; v[i].normal.z = -1;
    v[i].tu = i == 1 || i == 2; v[i].tv = i >= 2;
    v[i].color = 0xff0000ff;
  }
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  return m;
}
static IDirect3DRMLight *light(D3DRMLIGHTTYPE t, float r, float g, float b, IDirect3DRMFrame2 *f) {
  IDirect3DRMLight *l = NULL;
  IDirect3DRM2_CreateLightRGB(rm, t, r, g, b, &l);
  IDirect3DRMFrame2_AddLight(f, l);
  return l;
}
/* Turned about Y by the angle of cosine c and sine s, at x, y, z. */
static void place(IDirect3DRMFrame2 *f, float x, float y, float z, float c, float s) {
  D3DRMMATRIX4D m = {{0}};
  m[0][0] = m[2][2] = c; m[0][2] = -s; m[2][0] = s;
  m[1][1] = m[3][3] = 1;
  m[3][0] = x; m[3][1] = y; m[3][2] = z;
  IDirect3DRMFrame2_AddTransform(f, D3DRMCOMBINE_REPLACE, m);
}
static void put(IDirect3DRMMesh *m) { IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)m); }
static void take(IDirect3DRMMesh *m) {
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  IDirect3DRMMesh_Release(m);
}
static void clears(void) {
  paint(0x1234);
  sample("painted");
  LOG("clear=%08lx", IDirect3DRMViewport_Clear(view));
  sample("clear before a render");
  LOG("empty render=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene));
  sample("empty render");
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, .25f, .5f, .75f);
  paint(0x1234);
  LOG("render=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene));
  sample("render with background");
  LOG("clear=%08lx", IDirect3DRMViewport_Clear(view));
  sample("clear with background");
  paint(0x1234);
  LOG("force=%08lx update=%08lx", IDirect3DRMViewport_ForceUpdate(view, 0, 0, 100, 100),
      IDirect3DRMDevice2_Update(rdev));
  sample("update alone");
  LOG("force odd=%08lx past=%08lx", IDirect3DRMViewport_ForceUpdate(view, 100, 100, 0, 0),
      IDirect3DRMViewport_ForceUpdate(view, 0, 0, 1000, 1000));
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
}
static void lighting(void) {
  static const D3DRMRENDERQUALITY q[] = {
    D3DRMRENDER_UNLITFLAT, D3DRMRENDER_FLAT, D3DRMRENDER_GOURAUD, D3DRMRENDER_PHONG,
    D3DRMSHADE_GOURAUD | D3DRMLIGHT_OFF | D3DRMFILL_SOLID, D3DRMRENDER_WIREFRAME};
  IDirect3DRMMesh *m = square(3, 10, 0), *n;
  IDirect3DRMLight *l;
  IDirect3DRMFrame2 *lf = NULL;
  char tag[40];
  int i;
  put(m);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, .5f, .25f);
  frame("no lights");
  l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
  frame("ambient half");
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, 1, 1);
  frame("ambient half, white");
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMLight_Release(l);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, (IDirect3DRMFrame2 **)&lf);
  l = light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, lf);
  frame("directional ahead");
  for (i = 1; i < 6; ++i) {
    static const float c[] = {1, .8660254f, .5f, 0, -.5f, .70710678f};
    static const float s[] = {0, .5f, .8660254f, 1, .8660254f, -.70710678f};
    place(lf, 0, 0, 0, c[i], s[i]);
    wsprintfA(tag, "directional turn %d", i);
    frame(tag);
  }
  place(lf, 0, 0, 0, 1, 0);
  for (i = 0; i < 6; ++i) {
    IDirect3DRMMesh_SetGroupQuality(m, 0, q[i]);
    wsprintfA(tag, "group quality %lx", q[i]);
    frame(tag);
  }
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  for (i = 0; i < 6; ++i) {
    IDirect3DRMDevice2_SetQuality(rdev, q[i]);
    wsprintfA(tag, "device quality %lx", q[i]);
    frame(tag);
  }
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRMFrame2_DeleteLight(lf, l);
  IDirect3DRMLight_Release(l);
  l = light(D3DRMLIGHT_POINT, 1, 1, 1, lf);
  frame("point at camera");
  place(lf, 3, 3, 9, 1, 0);
  frame("point by a corner");
  place(lf, 0, 0, 20, 1, 0);
  frame("point behind");
  place(lf, 0, 0, 0, 1, 0);
  /* A turned and a scaled body: whether normals are normalized. */
  place(body, 0, 0, 10, .5f, .8660254f);
  frame("turned body");
  {
    D3DRMMATRIX4D s = {{.5f}};
    s[1][1] = s[2][2] = .5f; s[3][3] = 1;
    IDirect3DRMFrame2_AddTransform(body, D3DRMCOMBINE_REPLACE, s);
    frame("half scale");
  }
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMFrame2_DeleteLight(lf, l);
  IDirect3DRMLight_Release(l);
  l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  frame("ambient full");
  /* Which of the colors counts. */
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMFrame2_SetColorRGB(body, 0, 1, 0);
  IDirect3DRMFrame2_SetColorRGB(scene, 0, 0, 1);
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFrame2_SetMaterialMode(body, i);
    wsprintfA(tag, "material mode %d", i);
    frame(tag);
  }
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMPARENT);
  IDirect3DRMFrame2_SetMaterialMode(scene, D3DRMMATERIAL_FROMFRAME);
  frame("parent from frame");
  IDirect3DRMFrame2_SetMaterialMode(scene, D3DRMMATERIAL_FROMMESH);
  frame("parent from mesh");
  IDirect3DRMFrame2_SetMaterialMode(scene, D3DRMMATERIAL_FROMPARENT);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  for (i = 0; i < 4; ++i) {
    static const DWORD c[] = {0xffffffff, 0x80ffffff, 0x00ffffff, 0x40ff0000};
    IDirect3DRMMesh_SetGroupColor(m, 0, c[i]);
    wsprintfA(tag, "alpha %08lx", c[i]);
    frame(tag);
  }
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  /* Depth and draw order: a nearer green square added last, then first. */
  n = square(1, 8, 0);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  put(n);
  frame("near added last");
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  put(m);
  frame("near added first");
  take(n);
  n = square(1, 8, 1);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  put(n);
  frame("near faces away");
  take(n);
  n = square(3, .5f, 0);
  put(n);
  frame("before the front plane");
  take(n);
  take(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMLight_Release(l);
}
static void textures(void) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMTexture2 *t = NULL;
  char tag[40];
  int i;
  HRESULT hr;
  /* The quarters are red, green, blue and white. */
  for (i = 0; i < 64; ++i) tex[i] = 1 + ((i & 7) >= 4) + 2 * (i >= 32);
  pal[1].red = 255; pal[2].green = 255; pal[3].blue = 255;
  pal[4].red = pal[4].green = pal[4].blue = 255;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  hr = IDirect3DRM2_CreateTexture(rm, &image, (void *)&t);
  line("texture=%08lx", hr);
  if (hr) return;
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
  frame("textured");
  for (i = 0; i < 8; i += 4) {
    IDirect3DRMMesh_SetGroupMapping(m, 0, i);
    wsprintfA(tag, "mapping %d", i);
    frame(tag);
  }
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
  frame("textured, gray");
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  frame("textured, red");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
  frame("textured, unlit");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  /* When a change to the image reaches the picture. */
  for (i = 0; i < 64; ++i) tex[i] = 5 - tex[i];
  frame("pixels rewritten");
  t->lpVtbl->Changed(t, TRUE, FALSE);
  frame("pixels changed");
  pal[1].red = 0; pal[1].green = pal[1].blue = 255;
  frame("palette rewritten");
  t->lpVtbl->Changed(t, FALSE, TRUE);
  frame("palette changed");
  /* Decal transparency on a mesh. Palette entry 0 is black. */
  for (i = 0; i < 32; ++i) tex[i] = 0;
  t->lpVtbl->Changed(t, TRUE, FALSE);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 1, 0, 1);
  frame("black half");
  t->lpVtbl->SetDecalTransparency(t, TRUE);
  frame("transparent");
  t->lpVtbl->SetDecalTransparency(t, FALSE);
  frame("opaque again");
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  for (i = 0; i < 64; ++i) tex[i] = 1 + ((i & 7) >= 4) + 2 * (i >= 32);
  t->lpVtbl->Changed(t, TRUE, TRUE);
  for (i = 0; i < 3; ++i) {
    IDirect3DRMDevice2_SetTextureQuality(rdev, i);
    wsprintfA(tag, "filter %d", i);
    frame(tag);
  }
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0);
  /* The frame's texture in place of the mesh's. */
  IDirect3DRMMesh_SetGroupTexture(m, 0, NULL);
  IDirect3DRMFrame2_SetTexture(body, (IDirect3DRMTexture *)t);
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFrame2_SetMaterialMode(body, i);
    wsprintfA(tag, "frame texture mode %d", i);
    frame(tag);
  }
  IDirect3DRMFrame2_SetTexture(body, NULL);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
  take(m);
  LOG("texture left=%lu", t->lpVtbl->Release(t));
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMLight_Release(l);
}
/* The immediate device's render states. A texture handle is only
   logged as there or not. */
static void states(const char *tag) {
  static const DWORD s[] = {1, 4, 7, 8, 9, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 41, 42};
  unsigned i;
  fprintf(out, "%s", tag);
  for (i = 0; i < sizeof s / sizeof *s; ++i) {
    DWORD v = 0;
    IDirect3DDevice2_GetRenderState(dev, s[i], &v);
    if (s[i] == 1) v = !!v;
    fprintf(out, " %lu:%lx", s[i], v);
  }
  fputc('\n', out);
  out_flush();
}
static void picks(void) {
  static const int at[][2] = {{320, 240}, {10, 10}, {380, 240}};
  IDirect3DRMMesh *m = square(3, 10, 0), *n = square(1, 8, 0);
  int i;
  DWORD j;
  put(m); put(n);
  frame("to pick");
  for (i = 0; i < 3; ++i) {
    IDirect3DRMPickedArray *a = NULL;
    HRESULT hr = IDirect3DRMViewport_Pick(view, at[i][0], at[i][1], &a);
    DWORD count = a ? IDirect3DRMPickedArray_GetSize(a) : 0;
    line("pick %d=%08lx n=%lu", i, hr, count);
    for (j = 0; j < count; ++j) {
      IDirect3DRMVisual *v = NULL;
      IDirect3DRMFrameArray *f = NULL;
      D3DRMPICKDESC d;
      DWORD k, depth;
      memset(&d, 0x55, sizeof d);
      hr = IDirect3DRMPickedArray_GetPick(a, j, &v, &f, &d);
      depth = f ? IDirect3DRMFrameArray_GetSize(f) : 0;
      line(" %lu=%08lx far=%d near=%d face=%ld group=%ld %g %g %g frames=%lu", j, hr, (void *)v == (void *)m,
           (void *)v == (void *)n, d.ulFaceIdx, d.lGroupIdx, d.vPosition.x, d.vPosition.y, d.vPosition.z, depth);
      for (k = 0; k < depth; ++k) {
        IDirect3DRMFrame *e = NULL;
        IDirect3DRMFrame2 *g = NULL;
        IDirect3DRMFrameArray_GetElement(f, k, &e);
        IDirect3DRMFrame_QueryInterface(e, &IID_IDirect3DRMFrame2, (void **)&g);
        line("  frame %lu scene=%d body=%d", k, g == scene, g == body);
        IDirect3DRMFrame2_Release(g);
        IDirect3DRMFrame_Release(e);
      }
      if (f) IDirect3DRMFrameArray_Release(f);
      if (v) IDirect3DRMVisual_Release(v);
    }
    if (a) IDirect3DRMPickedArray_Release(a);
  }
  take(m); take(n);
}
static void setup(void) {
  HRESULT hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &rdev);
  line("device=%08lx", hr);
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRMDevice2_SetDither(rdev, FALSE);
  IDirect3DRM2_CreateFrame(rm, NULL, &scene);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &cam);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &body);
  hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &view);
  line("viewport=%08lx", hr);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  guard_start("C:\\RENDER.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    states("states before");
    TRY("clears", clears());
    TRY("lighting", lighting());
    TRY("textures", textures());
    states("states after");
    TRY("picks", picks());
  }
  line("done");
  ExitProcess(0);
}
