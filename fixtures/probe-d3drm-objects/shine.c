/* How strongly a Retained Mode material shines under a point and a spot
   light on Windows 98 SE. The group is black, so the pixels hold the
   specular part alone, and ten equal lights add up to ten times what one
   gives. On top of probe-d3drm-render's render.c. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain

static IDirect3DRMFrame2 *lf;
static IDirect3DRMLight *lamps[10];
static IDirect3DRMMesh *m;
static IDirect3DRMMaterial *k;
/* What one case sets: the light's place, the frame's and the camera's
   depth, the square's depth in its frame, the scale, the power, and the
   normal's lean. */
typedef struct { float lx, lz, body, mesh, cam, scale, power, lean; } Case;
static const Case base = {0, -5, 0, 10, 0, 1, 10, 0};

static void lamps_on(D3DRMLIGHTTYPE t, int n) {
  int i;
  for (i = 0; i < 10; ++i)
    if (lamps[i]) {
      IDirect3DRMFrame2_DeleteLight(lf, lamps[i]);
      IDirect3DRMLight_Release(lamps[i]);
      lamps[i] = NULL;
    }
  for (i = 0; i < n; ++i) {
    lamps[i] = light(t, 1, 1, 1, lf);
    if (t == D3DRMLIGHT_SPOT) {
      IDirect3DRMLight_SetPenumbra(lamps[i], 2.5f);
      IDirect3DRMLight_SetUmbra(lamps[i], 2);
    }
  }
}
static void show(const char *what, Case c) {
  D3DRMMATRIX4D s = {{0}};
  D3DRMVERTEX v[4];
  char tag[160];
  int i;
  place(lf, c.lx, 0, c.lz, 1, 0);
  place(cam, 0, 0, c.cam, 1, 0);
  s[0][0] = s[1][1] = s[2][2] = c.scale; s[3][3] = 1; s[3][2] = c.body;
  IDirect3DRMFrame2_AddTransform(body, D3DRMCOMBINE_REPLACE, s);
  IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
  for (i = 0; i < 4; ++i) {
    v[i].position.z = c.mesh;
    v[i].normal.x = c.lean;
    v[i].normal.z = -(float)sqrt(1 - c.lean * c.lean);
  }
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  IDirect3DRMMaterial_SetPower(k, c.power);
  sprintf(tag, "%s light %g %g body %g mesh %g camera %g scale %g power %g lean %g:", what, c.lx, c.lz, c.body,
          c.mesh, c.cam, c.scale, c.power, c.lean);
  frame(tag);
}
static void cases(const char *what) {
  static const float depth[] = {5, 0, -1, -2.5f, -10, -20, -40};
  static const float side[] = {1, 2.5f, 5, 10};
  Case c = base;
  int i;
  show(what, c);
  for (i = 0; i < 7; ++i) { c = base; c.lz = depth[i]; show(what, c); }
  for (i = 0; i < 4; ++i) { c = base; c.lx = side[i]; show(what, c); }
  c = base; c.lx = 5; c.power = 1; show(what, c);
  c = base; c.lx = 5; c.power = 3; show(what, c);
  /* The same square, with the frame's place elsewhere. */
  c = base; c.body = 5; c.mesh = 5; show(what, c);
  c = base; c.body = 10; c.mesh = 0; show(what, c);
  c = base; c.body = -2.5f; c.mesh = 12.5f; show(what, c);
  /* The square elsewhere, with the frame's place kept. */
  c = base; c.mesh = 5; show(what, c);
  c = base; c.mesh = 20; show(what, c);
  /* The camera alone, and scales with the square kept. */
  c = base; c.cam = -10; show(what, c);
  c = base; c.cam = 5; show(what, c);
  c = base; c.scale = 2; c.mesh = 5; show(what, c);
  c = base; c.scale = .5f; c.mesh = 20; show(what, c);
  /* Normals that lean from the light, or to it. */
  c = base; c.lean = .6f; show(what, c);
  c = base; c.lean = .6f; c.power = 1; show(what, c);
  c = base; c.lean = .6f; c.lx = 5; show(what, c);
}
static void shines(void) {
  int i;
  m = square(1, 10, 0);
  put(m);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 0);
  IDirect3DRM2_CreateMaterial(rm, 10, &k);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &lf);
  lamps_on(D3DRMLIGHT_DIRECTIONAL, 1); show("directional", base);
  lamps_on(D3DRMLIGHT_POINT, 1); show("one point", base);
  lamps_on(D3DRMLIGHT_POINT, 5); show("five points", base);
  lamps_on(D3DRMLIGHT_POINT, 10); cases("points");
  /* A group with a color, to compare the diffuse part with. */
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, .1f, .1f, .1f);
  show("diffuse alone", base);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 0);
  lamps_on(D3DRMLIGHT_SPOT, 10); cases("spots");
  /* Attenuation: constant 1, linear 0 and quadratic 0 are the defaults. */
  lamps_on(D3DRMLIGHT_POINT, 10);
  for (i = 0; i < 10; ++i) IDirect3DRMLight_SetConstantAttenuation(lamps[i], 2);
  show("constant 2", base);
  for (i = 0; i < 10; ++i) {
    IDirect3DRMLight_SetConstantAttenuation(lamps[i], 1);
    IDirect3DRMLight_SetLinearAttenuation(lamps[i], .1f);
  }
  show("linear 0.1", base);
  for (i = 0; i < 10; ++i) {
    IDirect3DRMLight_SetLinearAttenuation(lamps[i], 0);
    IDirect3DRMLight_SetQuadraticAttenuation(lamps[i], .01f);
  }
  show("quadratic 0.01", base);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, .1f, .1f, .1f);
  show("diffuse, quadratic 0.01", base);
}
#ifndef SHINE_PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  guard_start("C:\\SHINE.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    TRY("shines", shines());
  }
  line("done");
  ExitProcess(0);
}
#endif
