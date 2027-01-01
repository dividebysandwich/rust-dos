/* GetTrianglesDrawn of Retained Mode's devices on Windows 98 SE, after the
   Renders of several scenes, and ReserveSpace of its mesh builders. On top
   of ../probe-d3drm-render/render.c. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain
#include "../probe-d3drm-places/common.h"

static DWORD last;
static void count(const char *tag) {
  DWORD n = 0xdead;
  TRY(tag, n = IDirect3DRMDevice2_GetTrianglesDrawn(rdev));
  line("%s: %lu (%+ld)", tag, n, (LONG)(n - last));
  last = n;
}
static void draw(const char *tag) {
  HRESULT h1 = IDirect3DRMViewport_Clear(view);
  HRESULT h2 = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (h1 || h2) line(" clear=%08lx render=%08lx", h1, h2);
  count(tag);
}
/* A builder with one face of n corners on a circle. */
static IDirect3DRMMeshBuilder2 *round(int n) {
  static const float c[8][2] = {{0, 1}, {.7f, .7f}, {1, 0}, {.7f, -.7f}, {0, -1}, {-.7f, -.7f}, {-1, 0}, {-.7f, .7f}};
  IDirect3DRMMeshBuilder2 *b = NULL;
  IDirect3DRMFace *f = NULL;
  int i;
  IDirect3DRM2_CreateMeshBuilder(rm, &b);
  IDirect3DRMMeshBuilder2_CreateFace(b, &f);
  for (i = 0; i < n; ++i) IDirect3DRMFace_AddVertex(f, c[i * 8 / n][0], c[i * 8 / n][1], 10);
  IDirect3DRMFace_Release(f);
  return b;
}
static int __cdecl user(struct _IDirect3DRMUserVisual *v, void *a, D3DRMUSERVISUALREASON r, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  (void)v; (void)a; (void)p;
  line("  function %d: %lu", r, IDirect3DRMDevice_GetTrianglesDrawn(d));
  return TRUE;
}
static void triangles(void) {
  static const D3DRMRENDERQUALITY q[] = {D3DRMRENDER_WIREFRAME, D3DRMRENDER_UNLITFLAT, D3DRMRENDER_FLAT, D3DRMFILL_POINTS | D3DRMRENDER_UNLITFLAT};
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMMesh *m = square(3, 10, 0), *n;
  IDirect3DRMMeshBuilder2 *b;
  IDirect3DRMUserVisual *u = NULL;
  IDirect3DRMViewport *second = NULL;
  IDirect3DRMDevice2 *other = NULL;
  IDirect3DRMFrame2 *deeper = NULL;
  int i;
  count("new");
  LOG("clear=%08lx", IDirect3DRMViewport_Clear(view));
  count("clear");
  draw("empty");
  put(m);
  draw("a square");
  draw("again");
  count("asked again");
  LOG("update=%08lx", IDirect3DRMDevice2_Update(rdev));
  count("update");
  draw("after it");
  put(m);
  draw("there twice");
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  n = square(3, 10, 1); put(n); draw("and one turned away"); take(n);
  n = square(3, -10, 0); put(n); draw("and one behind"); take(n);
  place(body, 6, 0, 0, 1, 0); draw("partly beside");
  place(body, 40, 0, 0, 1, 0); draw("beside");
  place(body, 0, 0, -9.5f, 1, 0); draw("before the front plane");
  place(body, 0, 0, 500, 1, 0); draw("behind the back plane");
  place(body, 0, 0, 0, 1, 0);
  n = square(1, 20, 0); put(n); draw("and one hidden"); take(n);
  for (i = 0; i < 4; ++i) {
    IDirect3DRMMesh_SetGroupQuality(m, 0, q[i]);
    draw(i == 0 ? "wire" : i == 1 ? "unlit" : i == 2 ? "flat" : "points");
  }
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  take(m);
  for (i = 3; i <= 8; i += i == 4 ? 4 : 1) {
    b = round(i);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
    line("a face of %d corners", i);
    draw(" one");
    IDirect3DRMMeshBuilder2_SetQuality(b, D3DRMRENDER_WIREFRAME);
    draw(" wire");
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
    IDirect3DRMMeshBuilder2_Release(b);
  }
  m = square(3, 10, 0);
  put(m);
  IDirect3DRM2_CreateUserVisual(rm, (D3DRMUSERVISUALCALLBACK)user, NULL, &u);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)u);
  draw("with a user visual");
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)u);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)body, &deeper);
  IDirect3DRMFrame2_AddVisual(deeper, (IDirect3DRMVisual *)m);
  draw("and in a frame under it");
  IDirect3DRMFrame2_DeleteVisual(deeper, (IDirect3DRMVisual *)m);
  {
    static unsigned char pixels[64];
    IDirect3DRMTexture *t = NULL;
    image.width = image.height = image.bytes_per_line = 8;
    image.aspectx = image.aspecty = 1;
    image.depth = 8;
    image.buffer1 = pixels;
    image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
    image.palette_size = 256; image.palette = pal;
    LOG("texture=%08lx", IDirect3DRM_CreateTexture(rm1, &image, &t));
    place(deeper, 0, 0, 10, 1, 0);
    IDirect3DRMFrame2_AddVisual(deeper, (IDirect3DRMVisual *)t);
    draw("and a texture");
    IDirect3DRMFrame2_DeleteVisual(deeper, (IDirect3DRMVisual *)t);
  }
  LOG("second viewport=%08lx", IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 100, 100, &second));
  LOG("render=%08lx", IDirect3DRMViewport_Render(second, (IDirect3DRMFrame *)scene));
  count("in the second viewport");
  LOG("tick=%08lx", IDirect3DRM2_Tick(rm, 1));
  count("tick");
  LOG("another device=%08lx", IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &other));
  LOG(" its count=%lu", IDirect3DRMDevice2_GetTrianglesDrawn(other));
  draw("and the first one's");
  LOG(" its count=%lu", IDirect3DRMDevice2_GetTrianglesDrawn(other));
  IDirect3DRMLight_Release(l);
}
static void has(IDirect3DRMMeshBuilder *b, const char *tag) {
  line(" %s: vertices=%d faces=%d refs=%lu", tag, IDirect3DRMMeshBuilder_GetVertexCount(b), IDirect3DRMMeshBuilder_GetFaceCount(b), refs(b));
}
static void reserve(void) {
  static const DWORD n[][3] = {{0, 0, 0}, {4, 4, 2}, {100, 0, 0}, {0, 0, 100}, {1, 1, 1}};
  int i;
  for (i = 0; i < 5; ++i) {
    IDirect3DRMMeshBuilder *b = NULL;
    IDirect3DRMFace *f = NULL;
    D3DVECTOR at = {5, 5, 5};
    DWORD v = 1, k = 1, d = 1;
    IDirect3DRM_CreateMeshBuilder(rm1, &b);
    LOG("ReserveSpace(%lu, %lu, %lu)=%08lx", n[i][0], n[i][1], n[i][2], IDirect3DRMMeshBuilder_ReserveSpace(b, n[i][0], n[i][1], n[i][2]));
    has(b, "then");
    LOG(" GetVertices=%08lx", IDirect3DRMMeshBuilder_GetVertices(b, &v, NULL, &k, NULL, &d, NULL));
    line("  vertices=%lu normals=%lu data=%lu", v, k, d);
    TRY(" SetVertex", LOG(" SetVertex(0)=%08lx", IDirect3DRMMeshBuilder_SetVertex(b, 0, 1, 2, 3)));
    LOG(" AddVertex=%d", IDirect3DRMMeshBuilder_AddVertex(b, 1, 2, 3));
    LOG(" AddNormal=%d", IDirect3DRMMeshBuilder_AddNormal(b, 0, 0, 1));
    LOG(" CreateFace=%08lx", IDirect3DRMMeshBuilder_CreateFace(b, &f));
    LOG(" AddVertex of it=%08lx index=%d", IDirect3DRMFace_AddVertex(f, 4, 5, 6), IDirect3DRMFace_GetVertexIndex(f, 0));
    has(b, "with a face");
    LOG(" again, less=%08lx", IDirect3DRMMeshBuilder_ReserveSpace(b, 1, 0, 0));
    LOG(" again, more=%08lx", IDirect3DRMMeshBuilder_ReserveSpace(b, 200, 200, 200));
    has(b, "after them");
    v = 1; k = 0; d = 0;
    LOG(" GetVertices=%08lx", IDirect3DRMMeshBuilder_GetVertices(b, &v, &at, &k, NULL, &d, NULL));
    line("  first at %g %g %g", at.x, at.y, at.z);
  }
}
#ifndef PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\TRIS.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# triangles"); TRY("triangles", triangles());
    line("# reserve"); TRY("reserve", reserve());
  }
  line("done");
  ExitProcess(0);
}
#endif
