/* GetTrianglesDrawn of Retained Mode's devices once more, on Windows 98 SE:
   what is out of the view, a second immediate mode device, what a user
   visual's function draws itself, and the software devices. On top of
   triangles.c. */
#define PART
#include "triangles.c"

static const GUID ramp = {0xf2086b20, 0x259f, 0x11cf, {0xa3, 0x1a, 0, 0xaa, 0, 0xb9, 0x33, 0x56}};
/* Two triangles in an execute buffer, one of them turned away. */
static void executed(IDirect3DDevice *one, IDirect3DViewport *vp) {
  IDirect3DExecuteBuffer *b = NULL;
  D3DEXECUTEBUFFERDESC desc;
  D3DEXECUTEDATA data;
  D3DTLVERTEX *q;
  char *at, *start;
  D3DINSTRUCTION pv = {D3DOP_PROCESSVERTICES, sizeof(D3DPROCESSVERTICES), 1}, pad = {D3DOP_TRIANGLE, 0, 0},
                 tri = {D3DOP_TRIANGLE, sizeof(D3DTRIANGLE), 2}, end = {D3DOP_EXIT, 0, 0};
  D3DPROCESSVERTICES copy;
  D3DTRIANGLE two[2];
  int i;
  memset(&desc, 0, sizeof desc);
  desc.dwSize = sizeof desc; desc.dwFlags = D3DDEB_BUFSIZE; desc.dwBufferSize = 600;
  if (IDirect3DDevice_CreateExecuteBuffer(one, &desc, &b, NULL)) { line("no buffer"); return; }
  IDirect3DExecuteBuffer_Lock(b, &desc);
  memset(desc.lpData, 0, 600);
  q = desc.lpData;
  for (i = 0; i < 3; ++i) { q[i].sx = i == 1 ? 90.f : 10.f; q[i].sy = i == 2 ? 60.f : 10.f; q[i].sz = .5f; q[i].rhw = 1; q[i].color = 0xffffffff; }
  memset(&copy, 0, sizeof copy);
  copy.dwFlags = D3DPROCESSVERTICES_COPY; copy.dwCount = 3;
  memset(two, 0, sizeof two);
  two[0].v2 = 1; two[0].v3 = 2; two[1].v2 = 2; two[1].v3 = 1;
  start = at = (char *)desc.lpData + 256;
  memcpy(at, &pv, sizeof pv); at += sizeof pv;
  memcpy(at, &copy, sizeof copy); at += sizeof copy;
  if ((at - start + sizeof tri) & 7) { memcpy(at, &pad, sizeof pad); at += sizeof pad; }
  memcpy(at, &tri, sizeof tri); at += sizeof tri;
  memcpy(at, two, sizeof two); at += sizeof two;
  memcpy(at, &end, sizeof end); at += sizeof end;
  IDirect3DExecuteBuffer_Unlock(b);
  memset(&data, 0, sizeof data);
  data.dwSize = sizeof data; data.dwVertexCount = 3;
  data.dwInstructionOffset = 256; data.dwInstructionLength = at - start;
  IDirect3DExecuteBuffer_SetExecuteData(b, &data);
  LOG("  execute=%08lx", IDirect3DDevice_Execute(one, b, vp, D3DEXECUTE_CLIPPED));
  IDirect3DExecuteBuffer_Release(b);
}
/* A strip that the program draws outside of a Render, and the buffer. */
static void outside(void) {
  IDirect3DDevice *one = NULL;
  IDirect3DDevice2 *two = NULL;
  IDirect3DViewport *vp = NULL;
  IDirect3DViewport2 *vp2 = NULL;
  D3DSTATS st;
  static D3DTLVERTEX q[5];
  static D3DLVERTEX w[6];
  static WORD order[] = {0, 1, 2, 2, 1, 3, 3, 4, 0};
  int i;
  for (i = 0; i < 5; ++i) { q[i].sx = 10.f + 20 * i; q[i].sy = i & 1 ? 60.f : 10.f; q[i].sz = .5f; q[i].rhw = 1; q[i].color = 0xffffffff; }
  IDirect3DRMDevice2_GetDirect3DDevice(rdev, &one);
  IDirect3DRMDevice2_GetDirect3DDevice2(rdev, &two);
  IDirect3DRMViewport_GetDirect3DViewport(view, &vp);
  IDirect3DViewport_QueryInterface(vp, &IID_IDirect3DViewport2, (void **)&vp2);
  IDirect3DDevice2_SetCurrentViewport(two, vp2);
  IDirect3DDevice2_BeginScene(two);
  LOG("  strip of 5=%08lx", IDirect3DDevice2_DrawPrimitive(two, D3DPT_TRIANGLESTRIP, D3DVT_TLVERTEX, q, 5, 0));
  count("  then");
  for (i = 0; i < 5; ++i) q[i].sx += 2000;
  LOG("  beside=%08lx", IDirect3DDevice2_DrawPrimitive(two, D3DPT_TRIANGLESTRIP, D3DVT_TLVERTEX, q, 5, 0));
  count("  then");
  LOG("  line=%08lx", IDirect3DDevice2_DrawPrimitive(two, D3DPT_LINELIST, D3DVT_TLVERTEX, q, 4, 0));
  count("  then");
  executed(one, vp);
  count("  then");
  for (i = 0; i < 5; ++i) q[i].sx -= 2000;
  LOG("  fan of 5=%08lx", IDirect3DDevice2_DrawPrimitive(two, D3DPT_TRIANGLEFAN, D3DVT_TLVERTEX, q, 5, 0));
  count("  then");
  LOG("  9 indices=%08lx", IDirect3DDevice2_DrawIndexedPrimitive(two, D3DPT_TRIANGLELIST, D3DVT_TLVERTEX, q, 5, order, 9, 0));
  count("  then");
  for (i = 0; i < 6; ++i) { w[i].x = (float)(i % 3 == 1); w[i].y = (float)(i % 3 == 2); w[i].z = 10; w[i].color = 0xffffffff; }
  LOG("  untransformed=%08lx", IDirect3DDevice2_DrawPrimitive(two, D3DPT_TRIANGLELIST, D3DVT_LVERTEX, w, 6, 0));
  count("  then");
  for (i = 0; i < 6; ++i) w[i].x += 5000;
  LOG("  beside=%08lx", IDirect3DDevice2_DrawPrimitive(two, D3DPT_TRIANGLELIST, D3DVT_LVERTEX, w, 6, 0));
  count("  then");
  IDirect3DDevice2_EndScene(two);
  memset(&st, 0, sizeof st);
  st.dwSize = sizeof st;
  LOG("  stats=%08lx %lu %lu %lu %lu %lu", IDirect3DDevice2_GetStats(two, &st), st.dwTrianglesDrawn, st.dwLinesDrawn, st.dwPointsDrawn, st.dwSpansDrawn, st.dwVerticesProcessed);
  IDirect3DViewport2_Release(vp2); IDirect3DViewport_Release(vp);
  IDirect3DDevice2_Release(two); IDirect3DDevice_Release(one);
}
static int __cdecl draws(struct _IDirect3DRMUserVisual *v, void *a, D3DRMUSERVISUALREASON r, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  static D3DTLVERTEX q[6];
  IDirect3DDevice *one = NULL;
  IDirect3DDevice2 *two = NULL;
  IDirect3DViewport *vp = NULL;
  IDirect3DViewport2 *vp2 = NULL;
  int i;
  (void)v; (void)a;
  if (r == D3DRMUSERVISUAL_CANSEE) return TRUE;
  for (i = 0; i < 6; ++i) { q[i].sx = i % 3 == 1 ? 90.f : 10.f; q[i].sy = i % 3 == 2 ? 60.f : 10.f; q[i].sz = .5f; q[i].rhw = 1; q[i].color = 0xffffffff; }
  IDirect3DRMDevice_GetDirect3DDevice(d, &one);
  IDirect3DDevice_QueryInterface(one, &IID_IDirect3DDevice2, (void **)&two);
  IDirect3DRMViewport_GetDirect3DViewport(p, &vp);
  IDirect3DViewport_QueryInterface(vp, &IID_IDirect3DViewport2, (void **)&vp2);
  IDirect3DDevice2_SetCurrentViewport(two, vp2);
  LOG("  draw=%08lx count=%lu", IDirect3DDevice2_DrawPrimitive(two, D3DPT_TRIANGLELIST, D3DVT_TLVERTEX, q, 6, 0), IDirect3DRMDevice_GetTrianglesDrawn(d));
  IDirect3DViewport2_Release(vp2); IDirect3DViewport_Release(vp);
  IDirect3DDevice2_Release(two); IDirect3DDevice_Release(one);
  return 0;
}
static void drop(void *x) { IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)x); }
static void cases(void) {
  static unsigned char pixels[64];
  static unsigned tri[] = {0, 1, 2};
  IDirect3DRMTexture *t = NULL;
  IDirect3DRMMesh *m = square(1, 10, 0);
  IDirect3DRMUserVisual *u = NULL;
  D3DRMGROUPINDEX id;
  D3DRMVERTEX v[3];
  int i;
  light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  last = 0;
  count("new");
  draw("empty");
  put(m); draw("a square");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_WIREFRAME); draw("wire");
  place(body, 40, 0, 0, 1, 0); draw("wire beside");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD); draw("beside");
  place(body, 0, 0, 0, 1, 0);
  /* A second group, far to the right in a mesh that is in the view. */
  memset(v, 0, sizeof v);
  for (i = 0; i < 3; ++i) { v[i].position.x = 60 + (i == 1); v[i].position.y = i == 2; v[i].position.z = 10; v[i].normal.z = -1; v[i].color = 0xffffffff; }
  IDirect3DRMMesh_AddGroup(m, 3, 1, 3, tri, &id);
  IDirect3DRMMesh_SetVertices(m, id, 0, 3, v);
  draw("a second group beside");
  place(body, 40, 0, 0, 1, 0); draw("both beside"); place(body, 0, 0, 0, 1, 0);
  take(m);
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1; image.depth = 8;
  image.buffer1 = pixels;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  IDirect3DRM_CreateTexture(rm1, &image, &t);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t);
  place(body, 0, 0, 10, 1, 0); draw("a decal");
  place(body, 40, 0, 10, 1, 0); draw("beside");
  place(body, 0, 0, -10, 1, 0); draw("behind the camera");
  place(body, 0, 0, .5f, 1, 0); draw("before the front plane");
  place(body, 0, 0, 150, 1, 0); draw("behind the back plane");
  place(body, 0, 0, 10, 1, 0);
  drop(t);
  IDirect3DRM_CreateUserVisual(rm1, draws, NULL, &u);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)u);
  draw("a function that draws two");
  drop(u);
  draw("nothing");
  line("outside of a Render");
  TRY("outside", outside());
}
static void device(const char *tag, const GUID *g) {
  DDSURFACEDESC s;
  IDirectDrawSurface *p = NULL;
  HRESULT hr;
  IDirect3DRMDevice2 *before = rdev;
  line("# %s", tag);
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
  s.dwWidth = 640; s.dwHeight = 480;
  s.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
  hr = IDirectDraw_CreateSurface(dd, &s, &p, NULL);
  if (!hr) hr = IDirect3DRM2_CreateDeviceFromSurface(rm, (GUID *)g, dd, p, &rdev);
  line("device=%08lx count=%lu, the HAL's %lu", hr, IDirect3DRMDevice2_GetTrianglesDrawn(rdev), IDirect3DRMDevice2_GetTrianglesDrawn(before));
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRM2_CreateFrame(rm, NULL, &scene);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &cam);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &body);
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &view);
  cases();
  line("the HAL's %lu", IDirect3DRMDevice2_GetTrianglesDrawn(before));
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\MORE.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    line("# HAL");
    TRY("setup", setup());
    TRY("HAL", cases());
    TRY("RGB", device("RGB", &IID_IDirect3DRGBDevice));
    TRY("ramp", device("ramp", &ramp));
  }
  line("done");
  ExitProcess(0);
}
