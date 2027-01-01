/* What a Render of Retained Mode leaves on the immediate mode device for
   the program's own drawing, on Windows 98 SE: the light states, the lights
   in the viewport and what the material there holds, with and without a
   user visual in the scene. On the HAL and the ramp device. On top of
   lit.c. */
#define LIT_PART
#include "lit.c"

static IDirect3DDevice2 *immediate;
static void stands(const char *tag) {
  DWORD s[4] = {0};
  int i;
  for (i = 1; i < 4; ++i) IDirect3DDevice2_GetLightState(immediate, i, &s[i]);
  line(" %s: material %d ambient %lx model %lx", tag, s[1] != 0, s[2], s[3]);
}
/* The lights of the viewport, their colors as they are. */
static void colors(IDirect3DViewport *vp) {
  IDirect3DLight *l = NULL, *next;
  HRESULT hr = IDirect3DViewport_NextLight(vp, NULL, &l, D3DNEXT_HEAD);
  int n = 0;
  while (!hr && l && n < 12) {
    D3DLIGHT li;
    memset(&li, 0, sizeof li);
    li.dwSize = sizeof li;
    hr = IDirect3DLight_GetLight(l, &li);
    line("   %08lx type=%d %08lx %08lx %08lx %08lx to %.4f %.4f %.4f", hr, (int)li.dltType, *(DWORD *)&li.dcvColor.r,
         *(DWORD *)&li.dcvColor.g, *(DWORD *)&li.dcvColor.b, *(DWORD *)&li.dcvColor.a, li.dvDirection.x, li.dvDirection.y,
         li.dvDirection.z);
    next = NULL;
    hr = IDirect3DViewport_NextLight(vp, l, &next, D3DNEXT_NEXT);
    IDirect3DLight_Release(l);
    l = next;
    ++n;
  }
  line("   lights=%d", n);
}
static void go(const char *tag, IDirect3DViewport *vp) {
  HRESULT h1, h2;
  line("- %s", tag);
  h1 = IDirect3DRMViewport_Clear(view);
  stands("after Clear");
  h2 = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (h1 || h2) line("  clear=%08lx render=%08lx", h1, h2);
  stands("after Render");
  colors(vp);
  middle_of();
}
/* Draws two triangles of its own with the material that is there. */
static int CDECL borrows(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  IDirect3DViewport *vp = NULL;
  IDirect3DViewport2 *vp2 = NULL;
  static D3DVERTEX q[6];
  static const float at[6][2] = {{-1, 1}, {1, 1}, {1, -1}, {-1, 1}, {1, -1}, {-1, -1}};
  int i;
  (void)v; (void)d;
  if (why == D3DRMUSERVISUAL_CANSEE) return 1;
  stands("in the function");
  if (arg) { IDirect3DDevice2_SetLightState(immediate, D3DLIGHTSTATE_AMBIENT, (DWORD)arg); return 0; }
  for (i = 0; i < 6; ++i) { q[i].x = at[i][0]; q[i].y = at[i][1]; q[i].z = 5; q[i].nz = -1; }
  IDirect3DRMViewport_GetDirect3DViewport(p, &vp);
  IDirect3DViewport_QueryInterface(vp, &IID_IDirect3DViewport2, (void **)&vp2);
  IDirect3DDevice2_SetCurrentViewport(immediate, vp2);
  TRY("draw", LOG("  draw=%08lx", IDirect3DDevice2_DrawPrimitive(immediate, D3DPT_TRIANGLELIST, D3DVT_VERTEX, q, 6, 0)));
  IDirect3DViewport2_Release(vp2);
  IDirect3DViewport_Release(vp);
  return 0;
}
static int see;
static int CDECL watches(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  (void)v; (void)arg; (void)why; (void)d; (void)p;
  return why == D3DRMUSERVISUAL_CANSEE ? see : 0;
}
static void sequence(void) {
  IDirect3DRMFrame2 *f, *g;
  IDirect3DViewport *vp = NULL;
  IDirect3DRMLight *l, *k, *p;
  IDirect3DRMMesh *m = square(1.4f, 10, 0), *n = square(1.4f, 10, 0);
  IDirect3DRMUserVisual *u = NULL, *sets = NULL, *w = NULL;
  IDirect3D *d3 = NULL;
  IDirect3DDevice *old = NULL;
  IDirect3DLight *own = NULL;
  D3DLIGHT li;
  see = 0;
  IDirect3DRMDevice2_GetDirect3DDevice2(rdev, &immediate);
  IDirect3DRMViewport_GetDirect3DViewport(view, &vp);
  f = child(scene); g = child(scene);
  stands("new");
  colors(vp);
  l = light(D3DRMLIGHT_AMBIENT, .7f, .2f, .1f, scene);
  k = light(D3DRMLIGHT_DIRECTIONAL, .5f, .75f, 1, g);
  go("two lights and nothing else", vp);
  ADD(f, m);
  go("and a lit mesh", vp);
  go("again", vp);
  DEL(f, m);
  go("without it", vp);
  /* The lights change here only when something is drawn. */
  IDirect3DRMFrame2_DeleteLight(g, k);
  go("without a light either", vp);
  m = square(1.4f, -10, 0);
  ADD(f, m);
  go("a mesh behind the camera", vp);
  DEL(f, m);
  m = square(1.4f, 10, 0);
  IDirect3DRM_CreateUserVisual(first, watches, NULL, &w);
  ADD(f, w);
  go("a function that can't be seen", vp);
  IDirect3DRMFrame2_AddLight(g, k);
  see = 1;
  go("one that can", vp);
  /* A frame of twice the size, and one that is longer along z. */
  IDirect3DRMFrame2_AddScale(g, D3DRMCOMBINE_REPLACE, 2, 2, 2);
  go("its frame twice as large", vp);
  IDirect3DRMFrame2_AddScale(g, D3DRMCOMBINE_REPLACE, 1, 1, 3);
  IDirect3DRMFrame2_AddRotation(g, D3DRMCOMBINE_AFTER, 0, 1, 0, .5f);
  go("longer and turned", vp);
  IDirect3DRMFrame2_AddScale(g, D3DRMCOMBINE_REPLACE, 1, 1, 1);
  IDirect3DRMFrame2_DeleteLight(g, k);
  IDirect3DRM_CreateLight(first, D3DRMLIGHT_DIRECTIONAL, 0xff4080c0, &p);
  IDirect3DRMFrame2_AddLight(g, p);
  go("a color of bytes", vp);
  IDirect3DRMLight_SetColor(p, 0x00c08040);
  go("another", vp);
  IDirect3DRMLight_SetType(p, D3DRMLIGHT_AMBIENT);
  go("as an ambient one", vp);
  IDirect3DRMLight_SetType(p, D3DRMLIGHT_DIRECTIONAL);
#ifndef NO_TYPES
  IDirect3DRMLight_SetType(p, 5); go("type 5", vp);
  IDirect3DRMLight_SetType(p, 77); go("type 77", vp);
  IDirect3DRMLight_SetType(p, D3DRMLIGHT_DIRECTIONAL);
#endif
  /* The program's own light. */
  IDirect3DDevice2_QueryInterface(immediate, &IID_IDirect3DDevice, (void **)&old);
  IDirect3DDevice_GetDirect3D(old, &d3);
  LOG("light=%08lx", IDirect3D_CreateLight(d3, &own, NULL));
  memset(&li, 0, sizeof li);
  li.dwSize = sizeof li; li.dltType = D3DLIGHT_DIRECTIONAL; li.dcvColor.r = 1; li.dvDirection.z = 1;
  LOG("set=%08lx", IDirect3DLight_SetLight(own, &li));
  LOG("add=%08lx", IDirect3DViewport_AddLight(vp, own));
  colors(vp);
  go("with a light of the program", vp);
  {
    IDirect3DRMLight *spot = light(D3DRMLIGHT_SPOT, 0, 1, 0, g);
    IDirect3DRMFrame2_AddScale(g, D3DRMCOMBINE_REPLACE, 2, 2, 2);
    IDirect3DRMFrame2_AddVisual(f, (IDirect3DRMVisual *)n);
    go("a spot light of the scene after it, in a frame twice as large", vp);
    IDirect3DRMFrame2_DeleteVisual(f, (IDirect3DRMVisual *)n);
    IDirect3DRMFrame2_DeleteLight(g, spot);
    IDirect3DRMFrame2_AddScale(g, D3DRMCOMBINE_REPLACE, 1, 1, 1);
  }
  IDirect3DRMFrame2_DeleteLight(g, p);
  go("and without the scene's", vp);
  LOG("delete=%08lx", IDirect3DViewport_DeleteLight(vp, own));
  IDirect3DRMFrame2_AddLight(g, p);
  DEL(f, w);
  /* What the material holds: drawn with it, by its color parts. */
  IDirect3DRM_CreateUserVisual(first, borrows, NULL, &u);
  IDirect3DRM_CreateUserVisual(first, borrows, (void *)0xff204060, &sets);
  ADD(f, n);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xffff8000);
  ADD(f, u);
  go("a function that uses the mesh's material", vp);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff0080ff);
  go("the mesh in another color", vp);
  IDirect3DRMMesh_SetGroupQuality(n, 0, D3DRMSHADE_GOURAUD | D3DRMLIGHT_OFF | D3DRMFILL_SOLID);
  go("without its light", vp);
  IDirect3DRMMesh_SetGroupQuality(n, 0, D3DRMRENDER_GOURAUD);
  DEL(f, n);
  DEL(f, u);
  /* A function that sets the ambient light before a lit mesh. */
  ADD(f, sets);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  ADD(f, m);
  go("a function sets the ambient light before a lit mesh", vp);
  DEL(f, sets);
  go("without the function", vp);
  (void)l;
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  guard_start("C:\\AFTER.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    whole = sequence;
    line("# HAL");
    target = back;
    half_w = 320; half_h = 240;
    TRY("setup", setup());
    TRY("HAL", sequence());
    line("# ramp");
    TRY("ramp", software("ramp", &ramp));
  }
  line("done");
  ExitProcess(0);
}
