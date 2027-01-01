/* What lights vertices that a user visual's function has Direct3D light
   itself, in an execute buffer with a material of its own, on Windows
   98 SE: the light states 1 and 2 and the lights that Retained Mode leaves
   on the device and its viewport. Agile Warrior F-111X draws its ground so.
   On the HAL, the RGB and the ramp device. On top of user.c. */
#define PARTS
#include "user.c"

static const GUID ramp = {0xf2086b20, 0x259f, 0x11cf, {0xa3, 0x1a, 0, 0xaa, 0, 0xb9, 0x33, 0x56}};
static DWORD leave_ambient;
static int leave_it, keep_it;

/* A square that faces the viewer, lit with a material of its own. `render`
   logs the middle of the picture. */
static void lit(IDirect3DDevice *got, IDirect3DViewport *vp) {
  IDirect3D *d = NULL;
  IDirect3DMaterial *mat = NULL;
  D3DMATERIAL ma;
  D3DMATERIALHANDLE handle = 0;
  IDirect3DExecuteBuffer *b = NULL;
  D3DEXECUTEBUFFERDESC desc;
  D3DEXECUTEDATA data;
  D3DVERTEX *v;
  char *at, *start;
  HRESULT hr;
  int i;
  IDirect3DDevice_GetDirect3D(got, &d);
  hr = IDirect3D_CreateMaterial(d, &mat, NULL);
  if (hr) { line("    material=%08lx", hr); return; }
  memset(&ma, 0, sizeof ma);
  ma.dwSize = sizeof ma;
  ma.diffuse.r = 1; ma.diffuse.g = .5f; ma.diffuse.b = .25f; ma.diffuse.a = 1;
  ma.ambient.r = .25f; ma.ambient.g = 1; ma.ambient.b = .5f;
  ma.dwRampSize = 16;
  IDirect3DMaterial_SetMaterial(mat, &ma);
  IDirect3DMaterial_GetHandle(mat, got, &handle);
  memset(&desc, 0, sizeof desc);
  desc.dwSize = sizeof desc;
  desc.dwFlags = D3DDEB_BUFSIZE;
  desc.dwBufferSize = 1000;
  hr = IDirect3DDevice_CreateExecuteBuffer(got, &desc, &b, NULL);
  if (hr) { line("    buffer=%08lx", hr); return; }
  IDirect3DExecuteBuffer_Lock(b, &desc);
  memset(desc.lpData, 0, 1000);
  v = desc.lpData;
  for (i = 0; i < 4; ++i) {
    v[i].x = i == 1 || i == 2 ? 1.f : -1.f;
    v[i].y = i < 2 ? 1.f : -1.f;
    v[i].z = 5;
    v[i].nz = -1;
  }
  start = at = (char *)(v + 4);
  {
    D3DINSTRUCTION in = {D3DOP_STATELIGHT, sizeof(D3DSTATE), 1};
    D3DSTATE st;
    st.dlstLightStateType = D3DLIGHTSTATE_MATERIAL;
    st.dwArg[0] = handle;
    memcpy(at, &in, sizeof in); at += sizeof in;
    memcpy(at, &st, sizeof st); at += sizeof st;
  }
  {
    D3DINSTRUCTION in = {D3DOP_PROCESSVERTICES, sizeof(D3DPROCESSVERTICES), 1}, end = {D3DOP_EXIT, 0, 0};
    D3DINSTRUCTION tri = {D3DOP_TRIANGLE, sizeof(D3DTRIANGLE), 2}, pad = {D3DOP_TRIANGLE, 0, 0};
    D3DTRIANGLE two[2];
    D3DPROCESSVERTICES pv;
    memset(two, 0, sizeof two);
    two[0].v1 = two[1].v1 = 8; two[0].v2 = 9; two[0].v3 = two[1].v2 = 10; two[1].v3 = 11;
    memset(&pv, 0, sizeof pv);
    pv.dwFlags = D3DPROCESSVERTICES_TRANSFORMLIGHT;
    pv.wDest = 8;
    pv.dwCount = 4;
    memcpy(at, &in, sizeof in); at += sizeof in;
    memcpy(at, &pv, sizeof pv); at += sizeof pv;
    /* The triangles start on 8 bytes. */
    if ((at - start + sizeof tri) & 7) { memcpy(at, &pad, sizeof pad); at += sizeof pad; }
    memcpy(at, &tri, sizeof tri); at += sizeof tri;
    memcpy(at, two, sizeof two); at += sizeof two;
    memcpy(at, &end, sizeof end); at += sizeof end;
  }
  memset(&data, 0, sizeof data);
  data.dwSize = sizeof data;
  data.dwVertexCount = 16;
  data.dwInstructionOffset = 600;
  data.dwInstructionLength = at - start;
  memmove((char *)desc.lpData + 600, start, at - start);
  memset(start, 0, 600 - 4 * sizeof *v);
  IDirect3DExecuteBuffer_Unlock(b);
  IDirect3DExecuteBuffer_SetExecuteData(b, &data);
  hr = IDirect3DDevice_Execute(got, b, vp, D3DEXECUTE_CLIPPED);
  if (hr) line("    execute=%08lx", hr);
  IDirect3DExecuteBuffer_Release(b);
  /* A material that goes could take the state with it. */
  if (!keep_it) IDirect3DMaterial_Release(mat);
  IDirect3D_Release(d);
}
static void lamps(IDirect3DViewport *vp) {
  IDirect3DLight *l = NULL;
  int n = 0;
  HRESULT hr = IDirect3DViewport_NextLight(vp, NULL, &l, D3DNEXT_HEAD);
  while (!hr && l && n < 8) {
    IDirect3DLight *next = NULL;
    D3DLIGHT2 li;
    memset(&li, 0, sizeof li);
    li.dwSize = sizeof li;
    if (IDirect3DLight_GetLight(l, (D3DLIGHT *)&li)) { li.dwSize = sizeof(D3DLIGHT); IDirect3DLight_GetLight(l, (D3DLIGHT *)&li); }
    line("    lamp type=%d %.2f %.2f %.2f %.2f at %.2f %.2f %.2f to %.2f %.2f %.2f size=%lu flags=%lx", (int)li.dltType, li.dcvColor.r,
         li.dcvColor.g, li.dcvColor.b, li.dcvColor.a, li.dvPosition.x, li.dvPosition.y, li.dvPosition.z, li.dvDirection.x,
         li.dvDirection.y, li.dvDirection.z, li.dwSize, li.dwFlags);
    line("     range=%g falloff=%g by %g %g %g theta=%g phi=%g", li.dvRange, li.dvFalloff, li.dvAttenuation0, li.dvAttenuation1,
         li.dvAttenuation2, li.dvTheta, li.dvPhi);
    hr = IDirect3DViewport_NextLight(vp, l, &next, D3DNEXT_NEXT);
    IDirect3DLight_Release(l);
    l = next;
    ++n;
  }
  line("    lamps=%d", n);
}
static int CDECL draws(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  IDirect3DDevice *got = NULL;
  IDirect3DDevice2 *got2 = NULL;
  IDirect3DViewport *vp = NULL;
  DWORD s[4] = {0};
  int i;
  if (why == D3DRMUSERVISUAL_CANSEE) return 1;
  IDirect3DRMDevice_GetDirect3DDevice(d, &got);
  IDirect3DDevice_QueryInterface(got, &IID_IDirect3DDevice2, (void **)&got2);
  IDirect3DRMViewport_GetDirect3DViewport(p, &vp);
  for (i = 1; i < 4; ++i) IDirect3DDevice2_GetLightState(got2, i, &s[i]);
  line("   function %d: material %d ambient %lx model %lx", (int)arg, s[1] != 0, s[2], s[3]);
  lamps(vp);
  TRY("lit", lit(got, vp));
  if (leave_it) IDirect3DDevice2_SetLightState(got2, D3DLIGHTSTATE_AMBIENT, leave_ambient);
  IDirect3DViewport_Release(vp);
  IDirect3DDevice2_Release(got2);
  IDirect3DDevice_Release(got);
  return 0;
}
static IDirect3DRMUserVisual *drawer(int id) {
  IDirect3DRMUserVisual *v = NULL;
  IDirect3DRM_CreateUserVisual(first, draws, (void *)id, &v);
  return v;
}
static IDirectDrawSurface *target;
static int half_w = 320, half_h = 240;
static void middle_of(void) {
  DDSURFACEDESC s;
  HRESULT hr;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  while (IDirectDrawSurface_GetBltStatus(target, DDGBS_ISBLTDONE) == DDERR_WASSTILLDRAWING) {}
  Sleep(50);
  hr = IDirectDrawSurface_Lock(target, NULL, &s, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
  if (hr) { line("  lock=%08lx", hr); return; }
  line("  middle %04x", *(unsigned short *)((char *)s.lpSurface + half_h * s.lPitch + half_w * 2));
  IDirectDrawSurface_Unlock(target, NULL);
}
static void render(const char *tag) {
  HRESULT h1, h2;
  line("- %s", tag);
  h1 = IDirect3DRMViewport_Clear(view);
  if (h1) line("  clear=%08lx", h1);
  h2 = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (h1 || h2) line("  clear=%08lx render=%08lx", h1, h2);
  middle_of();
}
/* What a Render leaves for the program. */
static void after_it(void) {
  IDirect3DDevice2 *got2 = NULL;
  DWORD s[4] = {0};
  int i;
  IDirect3DRMDevice2_GetDirect3DDevice2(rdev, &got2);
  if (!got2) { line("  no device"); return; }
  for (i = 1; i < 4; ++i) IDirect3DDevice2_GetLightState(got2, i, &s[i]);
  line("  after it: material %d ambient %lx model %lx", s[1] != 0, s[2], s[3]);
  IDirect3DDevice2_Release(got2);
}
/* Several lights, of each kind, in frames of their own. */
static void others(IDirect3DRMFrame2 *middle, IDirect3DRMMesh *m) {
  static const D3DRMLIGHTTYPE kind[] = {D3DRMLIGHT_POINT, D3DRMLIGHT_SPOT, D3DRMLIGHT_DIRECTIONAL, D3DRMLIGHT_PARALLELPOINT};
  static const char *const name[] = {"point", "spot", "directional", "parallel point"};
  IDirect3DRMFrame2 *f = child(scene), *g = child(scene), *far_off = NULL;
  IDirect3DRMLight *l, *k, *n;
  int i;
  place(f, 1, 2, -3, .8f, .6f);
  l = light(D3DRMLIGHT_AMBIENT, .7f, .2f, 0, scene);
  k = light(D3DRMLIGHT_AMBIENT, .5f, .3f, .1f, f);
  render("two ambient lights");
  IDirect3DRMLight_SetColorRGB(k, .1f, .1f, .1f);
  render("the second one darker");
  IDirect3DRMFrame2_DeleteLight(f, k);
  render("one of them");
  n = light(D3DRMLIGHT_AMBIENT, -.5f, 2, .3f, scene);
  render("one below 0 and above 1");
  IDirect3DRMFrame2_DeleteLight(scene, n);
  for (i = 0; i < 4; ++i) {
    k = light(kind[i], .5f, .75f, 1, f);
    render(name[i]);
    IDirect3DRMLight_SetRange(k, 20);
    IDirect3DRMLight_SetLinearAttenuation(k, .25f);
    IDirect3DRMLight_SetUmbra(k, .3f);
    IDirect3DRMLight_SetPenumbra(k, .6f);
    IDirect3DRMLight_SetColorRGB(k, 2, 0, .5f);
    render("  with other values");
    IDirect3DRMFrame2_DeleteLight(f, k);
  }
  /* The order, and one whose frame moves between the visuals' Renders. */
  k = light(D3DRMLIGHT_DIRECTIONAL, 1, 0, 0, f);
  n = light(D3DRMLIGHT_DIRECTIONAL, 0, 1, 0, g);
  light(D3DRMLIGHT_DIRECTIONAL, 0, 0, 1, f);
  render("three lights in two frames");
  place(f, 0, 0, 0, 0, 1);
  render("a frame turned");
  ADD(middle, m);
  render("with a lit mesh");
  DEL(middle, m);
  IDirect3DRM2_CreateFrame(rm, NULL, &far_off);
  light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, far_off);
  render("one in another scene");
  IDirect3DRMFrame2_DeleteLight(g, n);
  render("without the second");
#ifndef BUILTIN
  IDirect3DRMLight_SetEnableFrame(k, (IDirect3DRMFrame *)g);
  render("the first for another frame only");
  ADD(g, drawer(3));
  render("with a function under that frame");
#endif
}
static void cases(void) {
  IDirect3DRMFrame2 *before, *middle, *after;
  IDirect3DRMMesh *n = square(1.4f, 10, 0), *m = square(1.4f, 10, 0), *away = square(1.4f, -10, 0);
  IDirect3DRMLight *l, *k;
  IDirect3DRMTexture *t = NULL;
  static unsigned char pixels[64];
  before = child(scene); middle = child(scene); after = child(scene);
  ADD(before, drawer(1));
  ADD(after, drawer(2));
  render("nothing else");
  l = light(D3DRMLIGHT_AMBIENT, .7f, .7f, .7f, scene);
  render("ambient .7");
  k = light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, scene);
  render("and directional");
  IDirect3DRMMesh_SetGroupQuality(n, 0, D3DRMSHADE_GOURAUD | D3DRMLIGHT_OFF | D3DRMFILL_SOLID);
  ADD(middle, n);
  render("a mesh with the light off");
  render("again");
  DEL(middle, n);
  render("it is gone");
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1; image.depth = 8;
  image.buffer1 = pixels;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  IDirect3DRM_CreateTexture(first, &image, &t);
  place(middle, 0, 0, 10, 1, 0);
  ADD(middle, t);
  render("a decal");
  DEL(middle, t);
  place(middle, 0, 0, 0, 1, 0);
  ADD(middle, away);
  render("a lit mesh out of the view");
  DEL(middle, away);
  ADD(middle, m);
  render("a lit mesh");
  render("again");
  DEL(middle, m);
  render("it is gone");
  ADD(middle, n);
  render("the one with the light off");
  leave_it = 1; leave_ambient = 0xff204060;
  render("the function sets the ambient light");
  leave_it = 0;
  render("and no more");
  DEL(middle, n);
  render("without the mesh");
  leave_it = 1; leave_ambient = 0xff204060;
  render("and sets it without a mesh");
  leave_it = 0;
  render("the next Render");
  ADD(middle, m);
  render("with the lit mesh");
  DEL(middle, m);
  leave_it = 1; leave_ambient = 0xff204060;
  render("set again");
  leave_it = 0;
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMFrame2_DeleteLight(scene, k);
  ADD(middle, m);
  render("the lit mesh without a light");
  DEL(middle, m);
  keep_it = 1;
  render("the material stays");
  after_it();
  ADD(middle, m);
  render("with the lit mesh");
  after_it();
  DEL(middle, m);
  render("without it");
  after_it();
  keep_it = 0;
  others(middle, m);
}
static void (*whole)(void) = cases;
static void software(const char *tag, const GUID *g) {
  IDirectDrawSurface *s = NULL;
  DDSURFACEDESC d;
  HRESULT hr;
  line("# %s", tag);
  memset(&d, 0, sizeof d);
  d.dwSize = sizeof d;
  d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
  d.dwWidth = 128; d.dwHeight = 96;
  d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
  hr = IDirectDraw_CreateSurface(dd, &d, &s, NULL);
  if (!hr) hr = IDirect3DRM2_CreateDeviceFromSurface(rm, (GUID *)g, dd, s, &rdev);
  line("device=%08lx", hr);
  if (hr) return;
  target = s;
  half_w = 64; half_h = 48;
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRM2_CreateFrame(rm, NULL, &scene);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &cam);
  hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 128, 96, &view);
  line("viewport=%08lx", hr);
  whole();
}
#ifndef LIT_PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  guard_start("C:\\LIT.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("RGB", software("RGB", &IID_IDirect3DRGBDevice));
    TRY("ramp", software("ramp", &ramp));
    line("# HAL");
    target = back;
    half_w = 320; half_h = 240;
    TRY("setup", setup());
    TRY("HAL", cases());
  }
  line("done");
  ExitProcess(0);
}
#endif
