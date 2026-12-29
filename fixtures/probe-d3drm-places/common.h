/* What the programs of this folder and of probe-d3drm-builder share. */
#define U(p) ((IUnknown *)(p))
static DWORD bits(float f) { DWORD d; memcpy(&d, &f, 4); return d; }
static ULONG refs(void *p) {
  if (!p) return 0;
  IUnknown_AddRef(U(p));
  return IUnknown_Release(U(p));
}
static void floats(const char *tag, float *f, int n, int per) {
  int i;
  fprintf(out, "%s", tag);
  for (i = 0; i < n * per; ++i) fprintf(out, "%s%08lx", i % per ? " " : " | ", bits(f[i]));
  fputc('\n', out);
  out_flush();
}
static IDirect3DRM *rm1;
static IDirect3DRM3 *rm3;
static HRESULT roots(void) {
  HRESULT (WINAPI *make)(IDirect3DRM **) = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  HRESULT hr = make ? make(&rm1) : E_FAIL;
  if (!hr) hr = IDirect3DRM_QueryInterface(rm1, &IID_IDirect3DRM2, (void **)&rm);
  if (!hr) hr = IDirect3DRM_QueryInterface(rm1, &IID_IDirect3DRM3, (void **)&rm3);
  return hr;
}
