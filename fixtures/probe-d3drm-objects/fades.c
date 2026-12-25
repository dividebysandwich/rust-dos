/* What a light's attenuation and an unknown type do to a Retained Mode
   material's highlight on Windows 98 SE, beside what they do to the
   diffuse light. On top of shine.c. */
#define SHINE_PART
#include "shine.c"

static void fade(float constant, float linear, float quadratic) {
  int i;
  for (i = 0; i < 10; ++i) {
    IDirect3DRMLight_SetConstantAttenuation(lamps[i], constant);
    IDirect3DRMLight_SetLinearAttenuation(lamps[i], linear);
    IDirect3DRMLight_SetQuadraticAttenuation(lamps[i], quadratic);
  }
}
/* The highlight alone, then the diffuse light alone. */
static void both_parts(const char *what, Case c) {
  char tag[80];
  show(what, c);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, .1f, .1f, .1f);
  sprintf(tag, "%s, diffuse", what);
  show(tag, c);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 0);
}
static void fades(void) {
  static const DWORD types[] = {2, 3, 1, 4, 0, 5, 6, 100, 0xffffffff};
  static const float by[][3] = {{1, 0, 0}, {2, 0, 0}, {1, .1f, 0}, {1, 0, .01f}, {.5f, 0, 0}, {0, 0, 0}, {-2, 0, 0}, {0, .1f, 0}};
  char what[60];
  int t, i;
  m = square(1, 10, 0);
  put(m);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 0);
  IDirect3DRM2_CreateMaterial(rm, 10, &k);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &lf);
  for (t = 0; t < 9; ++t) {
    lamps_on(D3DRMLIGHT_SPOT, 10);
    for (i = 0; i < 10; ++i) {
      HRESULT hr = IDirect3DRMLight_SetType(lamps[i], types[t]);
      if (!i) line("type %ld=%08lx", types[t], hr);
    }
    for (i = 0; i < 8; ++i) {
      Case c = base;
      fade(by[i][0], by[i][1], by[i][2]);
      sprintf(what, "type %ld fade %g %g %g", types[t], by[i][0], by[i][1], by[i][2]);
      both_parts(what, c);
      if (i == 2) { c.scale = 2; c.mesh = 5; both_parts(what, c); }
      if (i == 2) { c = base; c.lx = 2.5f; both_parts(what, c); }
    }
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\FADES.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    TRY("fades", fades());
  }
  line("done");
  ExitProcess(0);
}
