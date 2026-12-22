/* Retained Mode materials, the lists of devices and viewports, a device
   that is given up and made again, and Pick, on Windows 98 SE. The calls
   are those of LEGO Island. On top of probe-d3drm-render's render.c. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain

static DWORD render_state(int s) {
  DWORD v = 0;
  IDirect3DDevice2_GetRenderState(dev, s, &v);
  return v;
}
static ULONG refs(void *o) {
  if (!o) return 0;
  IUnknown_AddRef((IUnknown *)o);
  return IUnknown_Release((IUnknown *)o);
}
static int same(void *a, void *b) {
  IUnknown *x = NULL, *y = NULL;
  int r;
  if (!a || !b) return a == b;
  IUnknown_QueryInterface((IUnknown *)a, &IID_IUnknown, (void **)&x);
  IUnknown_QueryInterface((IUnknown *)b, &IID_IUnknown, (void **)&y);
  r = x == y;
  if (x) IUnknown_Release(x);
  if (y) IUnknown_Release(y);
  return r;
}

/* Materials. */
static void about(const char *tag, IDirect3DRMMaterial *k) {
  float s[3] = {-1, -1, -1}, e[3] = {-1, -1, -1};
  HRESULT h1 = IDirect3DRMMaterial_GetSpecular(k, s, s + 1, s + 2);
  HRESULT h2 = IDirect3DRMMaterial_GetEmissive(k, e, e + 1, e + 2);
  line("%s power=%g specular=%08lx %g %g %g emissive=%08lx %g %g %g", tag, IDirect3DRMMaterial_GetPower(k),
       h1, s[0], s[1], s[2], h2, e[0], e[1], e[2]);
}
static int gone;
static void __cdecl goes(IDirect3DRMObject *o, void *arg) {
  line(" destroyed arg=%d", (int)(INT_PTR)arg);
  ++gone;
}
static void material_object(void) {
  IDirect3DRMMaterial *k = (void *)1, *g;
  IDirect3DRMMaterial2 *k2 = NULL;
  IDirect3DRMMesh *m = square(3, 10, 0), *n = NULL;
  char name[40];
  DWORD size;
  HRESULT hr;
  float a[3] = {-1, -1, -1};
  ULONG root = refs(rm);
  hr = IDirect3DRM2_CreateMaterial(rm, 10, &k);
  line("create=%08lx made=%d refs=%lu root=%ld", hr, k > (IDirect3DRMMaterial *)1, refs(k), refs(rm) - root);
  if (hr) return;
  about("new", k);
  size = sizeof name; memset(name, 'x', sizeof name);
  hr = IDirect3DRMMaterial_GetClassName(k, &size, name);
  line("class=%08lx %lu %.12s", hr, size, name);
  size = sizeof name; memset(name, 'x', sizeof name);
  hr = IDirect3DRMMaterial_GetName(k, &size, name);
  line("name=%08lx %lu %.4s", hr, size, name);
  LOG("app=%lx set=%08lx", IDirect3DRMMaterial_GetAppData(k), IDirect3DRMMaterial_SetAppData(k, 77));
  LOG("app=%lx", IDirect3DRMMaterial_GetAppData(k));
  hr = IDirect3DRMMaterial_QueryInterface(k, &IID_IDirect3DRMMaterial2, (void **)&k2);
  line("second=%08lx same=%d", hr, (void *)k2 == (void *)k);
  if (k2) {
    hr = IDirect3DRMMaterial2_GetAmbient(k2, a, a + 1, a + 2);
    line("ambient=%08lx %g %g %g", hr, a[0], a[1], a[2]);
    LOG("set ambient=%08lx", IDirect3DRMMaterial2_SetAmbient(k2, .25f, .5f, .75f));
    hr = IDirect3DRMMaterial2_GetAmbient(k2, a, a + 1, a + 2);
    line("ambient=%08lx %g %g %g", hr, a[0], a[1], a[2]);
    IDirect3DRMMaterial2_Release(k2);
  }
  LOG("power=%08lx", IDirect3DRMMaterial_SetPower(k, -3));
  LOG("specular=%08lx", IDirect3DRMMaterial_SetSpecular(k, .1f, 2, -1));
  LOG("emissive=%08lx", IDirect3DRMMaterial_SetEmissive(k, .2f, .3f, .4f));
  about("set", k);
  LOG("callback=%08lx", IDirect3DRMMaterial_AddDestroyCallback(k, goes, (void *)5));
  /* A mesh's group. */
  g = (void *)1;
  LOG("none=%08lx", IDirect3DRMMesh_GetGroupMaterial(m, 0, &g));
  line("null=%d", g == NULL);
  LOG("use=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 0, k));
  line("refs=%lu", refs(k));
  LOG("use again=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 0, k));
  line("refs=%lu", refs(k));
  g = NULL;
  LOG("get=%08lx", IDirect3DRMMesh_GetGroupMaterial(m, 0, &g));
  line("same=%d refs=%lu", g == k, refs(k));
  if (g) IDirect3DRMMaterial_Release(g);
  LOG("bad group=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 1, k));
  line("refs=%lu", refs(k));
  hr = IDirect3DRMMesh_Clone(m, NULL, &IID_IDirect3DRMMesh, (void **)&n);
  line("clone=%08lx refs=%lu", hr, refs(k));
  if (n) {
    g = NULL;
    LOG("get=%08lx", IDirect3DRMMesh_GetGroupMaterial(n, 0, &g));
    line("same=%d", g == k);
    if (g) IDirect3DRMMaterial_Release(g);
    IDirect3DRMMesh_Release(n);
    line("clone gone refs=%lu", refs(k));
  }
  LOG("all=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, -1, k));
  line("refs=%lu", refs(k));
  LOG("take=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL));
  line("refs=%lu", refs(k));
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  line("release=%lu gone=%d", IDirect3DRMMaterial_Release(k), gone);
  IDirect3DRMMesh_Release(m);
  line("mesh gone, gone=%d root=%ld", gone, refs(rm) - root);
  TRY("no output", LOG("no output=%08lx", IDirect3DRM2_CreateMaterial(rm, 1, NULL)));
}
static void shiny(IDirect3DRMMesh *m, float power, const char *tag) {
  IDirect3DRMMaterial *k = NULL;
  IDirect3DRM2_CreateMaterial(rm, power, &k);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRMMaterial_Release(k);
  frame(tag);
}
static void material_drawn(void) {
  static const D3DRMLIGHTTYPE types[] = {D3DRMLIGHT_AMBIENT, D3DRMLIGHT_DIRECTIONAL, D3DRMLIGHT_POINT,
                                         D3DRMLIGHT_PARALLELPOINT, D3DRMLIGHT_SPOT};
  static const float power[] = {0, 1, 5, 10, 50};
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMFrame2 *lf = NULL;
  IDirect3DRMMaterial *k = NULL;
  IDirect3DRMTexture2 *t = NULL;
  IDirect3DRMLight *l;
  D3DRMVERTEX v[4];
  char tag[60];
  int i, j;
  put(m);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, .5f, .25f, 0);
  frame("no light, no material");
  line("specular state=%lu", render_state(29));
  shiny(m, 10, "no light");
  line("specular state=%lu", render_state(29));
  IDirect3DRMMesh_GetGroupMaterial(m, 0, &k);
  IDirect3DRMMaterial_SetEmissive(k, 0, .5f, .5f);
  frame("no light, emissive");
  IDirect3DRMMaterial_Release(k);
  k = NULL;
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &lf);
  for (i = 0; i < 5; ++i) {
    l = light(types[i], .5f, 1, 1, lf);
    IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
    wsprintfA(tag, "light %d, no material", i); frame(tag);
    line("specular state=%lu", render_state(29));
    for (j = 0; j < 5; ++j) { wsprintfA(tag, "light %d, power %d", i, (int)power[j]); shiny(m, power[j], tag); }
    line("specular state=%lu", render_state(29));
    /* The light from the side, then from behind the square. */
    place(lf, 0, 0, -5, 1, 0);
    if (types[i] == D3DRMLIGHT_SPOT) { IDirect3DRMLight_SetPenumbra(l, 2.5f); IDirect3DRMLight_SetUmbra(l, 2); }
    wsprintfA(tag, "light %d before, power 0", i); shiny(m, 0, tag);
    wsprintfA(tag, "light %d before, power 1", i); shiny(m, 1, tag);
    wsprintfA(tag, "light %d before, power 10", i); shiny(m, 10, tag);
    place(lf, 4, 0, -5, .8f, -.6f);
    wsprintfA(tag, "light %d before and aside", i); shiny(m, 10, tag);
    place(lf, 4, 0, 0, .8f, -.6f);
    wsprintfA(tag, "light %d aside", i); shiny(m, 10, tag);
    place(lf, 0, 0, 20, -1, 0);
    wsprintfA(tag, "light %d behind", i); shiny(m, 10, tag);
    place(lf, 0, 0, 0, 1, 0);
    IDirect3DRMFrame2_DeleteLight(lf, l);
    IDirect3DRMLight_Release(l);
  }
  /* Two lights, colors of the material, and normals that lean. */
  l = light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, lf);
  IDirect3DRM2_CreateMaterial(rm, 10, &k);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  frame("white light");
  IDirect3DRMMaterial_SetSpecular(k, 0, 0, 1);
  frame("specular blue");
  IDirect3DRMMaterial_SetSpecular(k, 0, 0, 0);
  frame("specular none");
  IDirect3DRMMaterial_SetEmissive(k, 0, .5f, .5f);
  frame("emissive");
  IDirect3DRMMaterial_SetSpecular(k, .25f, .25f, .25f);
  frame("both");
  IDirect3DRMMaterial_SetEmissive(k, 0, 0, 0);
  IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
  for (i = 0; i < 4; ++i) { v[i].normal.x = i & 1 ? .6f : -.6f; v[i].normal.z = -.8f; }
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  frame("leaning normals");
  place(body, -4.3588989f, 0, 0, .9f, .43588989f);
  frame("mesh turned");
  place(cam, 2, 0, 0, 1, 0);
  frame("camera aside");
  place(cam, 0, 0, 0, 1, 0);
  place(body, 0, 0, 0, 1, 0);
  {
    IDirect3DRMLight *second = light(D3DRMLIGHT_DIRECTIONAL, 1, 0, 1, lf);
    IDirect3DRMMaterial_SetSpecular(k, .5f, .5f, .5f);
    frame("two lights");
    IDirect3DRMMaterial_SetSpecular(k, .25f, .25f, .25f);
    IDirect3DRMFrame2_DeleteLight(lf, second);
    IDirect3DRMLight_Release(second);
  }
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_FLAT);
  frame("flat");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
  frame("unlit");
  frame("unlit again");
  IDirect3DRMMaterial_SetEmissive(k, .5f, 0, 0);
  frame("unlit, emissive");
  IDirect3DRMMaterial_SetSpecular(k, 0, 0, 0);
  frame("unlit, emissive, no specular");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  frame("unlit, no material");
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRMMaterial_SetEmissive(k, 0, 0, 0);
  frame("unlit, material without colors");
  IDirect3DRMMaterial_SetSpecular(k, .25f, .25f, .25f);
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  frame("lit again");
  /* The frame's material mode, and a mesh that is half clear. */
  IDirect3DRMFrame2_SetColorRGB(body, 0, 1, 0);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMFRAME);
  frame("from the frame");
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ff0000);
  IDirect3DRMDevice2_SetRenderMode(rdev, D3DRMRENDERMODE_BLENDEDTRANSPARENCY);
  frame("half clear");
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  /* LEGO Island gives the material to groups with a texture. */
  memset(tex, 1, sizeof tex);
  pal[1].red = 128; pal[1].green = 64; pal[1].blue = 0;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8; image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  IDirect3DRM2_CreateTexture(rm, &image, &t);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
  IDirect3DRMMaterial_SetSpecular(k, 1, 1, 1);
  frame("textured");
  line("specular state=%lu", render_state(29));
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  frame("textured, no material");
  line("specular state=%lu", render_state(29));
  IDirect3DRMFrame2_DeleteLight(lf, l);
  IDirect3DRMLight_Release(l);
  IDirect3DRMMaterial_Release(k);
  IDirect3DRMTexture2_Release(t);
  IDirect3DRMFrame2_DeleteChild(scene, (IDirect3DRMFrame *)lf);
  IDirect3DRMFrame2_Release(lf);
  take(m);
}

/* The lists of devices and viewports. */
static void devices(const char *tag, IDirect3DRM2 *root) {
  IDirect3DRMDeviceArray *a = (void *)1;
  IDirect3DRMDevice *d = NULL;
  ULONG before = refs(rdev), n;
  HRESULT hr = IDirect3DRM2_GetDevices(root, &a);
  line("%s=%08lx null=%d", tag, hr, a == NULL);
  if (hr || !a) return;
  n = IDirect3DRMDeviceArray_GetSize(a);
  line(" size=%lu refs=%lu device=%ld", n, refs(a), refs(rdev) - before);
  if (n) {
    hr = IDirect3DRMDeviceArray_GetElement(a, 0, &d);
    line(" first=%08lx device=%d pointer=%d refs=%ld", hr, same(d, rdev), (void *)d == (void *)rdev,
         refs(rdev) - before);
    if (d) IDirect3DRMDevice_Release(d);
  }
  d = (void *)1;
  hr = IDirect3DRMDeviceArray_GetElement(a, n, &d);
  line(" past=%08lx null=%d", hr, d == NULL);
  if (n) TRY(" no output", LOG(" no output=%08lx", IDirect3DRMDeviceArray_GetElement(a, 0, NULL)));
  n = IDirect3DRMDeviceArray_Release(a);
  line(" release=%lu device=%ld", n, refs(rdev) - before);
}
static void ports(const char *tag) {
  IDirect3DRMViewportArray *a = (void *)1;
  ULONG before = refs(view), dbefore = refs(rdev), n, i;
  HRESULT hr = IDirect3DRMDevice2_GetViewports(rdev, &a);
  line("%s=%08lx null=%d", tag, hr, a == NULL);
  if (hr || !a) return;
  n = a->lpVtbl->GetSize(a);
  line(" size=%lu refs=%lu viewport=%ld device=%ld", n, refs(a), refs(view) - before, refs(rdev) - dbefore);
  for (i = 0; i <= n; ++i) {
    IDirect3DRMViewport *v = (void *)1;
    hr = a->lpVtbl->GetElement(a, i, &v);
    line(" %lu=%08lx null=%d viewport=%d pointer=%d refs=%ld", i, hr, v == NULL,
         v > (IDirect3DRMViewport *)1 ? same(v, view) : 0, v == view, refs(view) - before);
    if (v > (IDirect3DRMViewport *)1) IDirect3DRMViewport_Release(v);
  }
  n = a->lpVtbl->Release(a);
  line(" release=%lu viewport=%ld", n, refs(view) - before);
}
static void lists(void) {
  HRESULT (WINAPI *make)(IDirect3DRM **) = (void *)GetProcAddress(GetModuleHandleA("d3drm"), "Direct3DRMCreate");
  IDirect3DRM *other = NULL;
  IDirect3DRM2 *other2 = NULL;
  IDirect3DRMViewport *w = NULL;
  devices("devices", rm);
  make(&other);
  if (other) IDirect3DRM_QueryInterface(other, &IID_IDirect3DRM2, (void **)&other2);
  if (other2) devices("devices of another root", other2);
  TRY("devices, no output", LOG("devices, no output=%08lx", IDirect3DRM2_GetDevices(rm, NULL)));
  ports("viewports");
  TRY("viewports, no output", LOG("viewports, no output=%08lx", IDirect3DRMDevice2_GetViewports(rdev, NULL)));
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 64, 64, &w);
  ports("two viewports");
  if (w) IDirect3DRMViewport_Release(w);
  ports("one viewport again");
}

/* What LEGO Island does around a film: 1007C220 and 1007C040. */
static void buffers(const char *tag) {
  static const DWORD to[] = {2, 1, 0, 3};
  int i;
  line("%s buffers=%lu", tag, IDirect3DRMDevice2_GetBufferCount(rdev));
  for (i = 0; i < 4; ++i) {
    HRESULT hr = IDirect3DRMDevice2_SetBufferCount(rdev, to[i]);
    line(" set %lu=%08lx buffers=%lu", to[i], hr, IDirect3DRMDevice2_GetBufferCount(rdev));
  }
  IDirect3DRMDevice2_SetBufferCount(rdev, 1);
}
static void again(void) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMViewportArray *a = NULL;
  IDirect3DRMViewport *v = NULL;
  HRESULT hr;
  ULONG root = refs(rm);
  int round;
  buffers("first");
  put(m);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, .5f, .25f);
  frame("before");
  for (round = 0; round < 2; ++round) {
    line("refs device=%lu viewport=%lu camera=%lu immediate=%lu d3d=%lu root=%ld", refs(rdev), refs(view), refs(cam),
         refs(dev), refs(d3d), refs(rm) - root);
    IDirect3DRMViewport_AddDestroyCallback(view, goes, (void *)(INT_PTR)(8 + round));
    a = NULL; v = NULL;
    hr = IDirect3DRMDevice2_GetViewports(rdev, &a);
    if (!a) { line("viewports=%08lx", hr); return; }
    a->lpVtbl->GetElement(a, 0, &v);
    line("element=%lu", refs(v));
    line("release array=%lu", a->lpVtbl->Release(a));
    line("release viewport=%lu", IDirect3DRMViewport_Release(v));
    if (round) LOG("delete callback=%08lx", IDirect3DRMViewport_DeleteDestroyCallback(v, goes, (void *)9));
    line("release viewport=%lu", IDirect3DRMViewport_Release(v));
    line("camera=%lu device=%lu", refs(cam), refs(rdev));
    line("release device=%lu", IDirect3DRMDevice2_Release(rdev));
    line("immediate=%lu d3d=%lu root=%ld camera=%lu", refs(dev), refs(d3d), refs(rm) - root, refs(cam));
    rdev = NULL; view = NULL;
    {
      IDirect3DRMDeviceArray *none = NULL;
      hr = IDirect3DRM2_GetDevices(rm, &none);
      line("devices=%08lx size=%ld", hr, none ? (long)IDirect3DRMDeviceArray_GetSize(none) : -1L);
      if (none) IDirect3DRMDeviceArray_Release(none);
    }
    hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &rdev);
    line("device=%08lx", hr);
    if (hr) return;
    line("size=%lu %lu quality=%lx shades=%lu dither=%ld texture=%lu mode=%lx buffers=%lu",
         IDirect3DRMDevice2_GetWidth(rdev), IDirect3DRMDevice2_GetHeight(rdev), IDirect3DRMDevice2_GetQuality(rdev),
         IDirect3DRMDevice2_GetShades(rdev), (long)IDirect3DRMDevice2_GetDither(rdev),
         IDirect3DRMDevice2_GetTextureQuality(rdev), IDirect3DRMDevice2_GetRenderMode(rdev),
         IDirect3DRMDevice2_GetBufferCount(rdev));
    IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
    IDirect3DRMDevice2_SetDither(rdev, FALSE);
    hr = IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &view);
    line("viewport=%08lx", hr);
    frame("after");
    ports("viewports after");
  }
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMLight_Release(l);
  take(m);
}

/* Pick. */
static IDirect3DRMMesh *known[6];
static void pick(const char *tag, IDirect3DRMViewport *w, long x, long y) {
  IDirect3DRMPickedArray *a = (void *)1;
  HRESULT hr = IDirect3DRMViewport_Pick(w, x, y, &a);
  DWORD n = a > (IDirect3DRMPickedArray *)1 ? IDirect3DRMPickedArray_GetSize(a) : 0, j, k;
  line("%s %ld %ld=%08lx null=%d n=%lu", tag, x, y, hr, a == NULL, n);
  for (j = 0; j < n && j < 8; ++j) {
    IDirect3DRMVisual *v = NULL;
    IDirect3DRMFrameArray *f = NULL;
    D3DRMPICKDESC d;
    int which = -1;
    memset(&d, 0x55, sizeof d);
    hr = IDirect3DRMPickedArray_GetPick(a, j, &v, &f, &d);
    for (k = 0; k < 6; ++k) if (known[k] && (void *)known[k] == (void *)v) which = k;
    line(" %lu=%08lx mesh=%d refs=%lu face=%ld group=%ld %g %g %g frames=%lu", j, hr, which, refs(v), d.ulFaceIdx,
         d.lGroupIdx, d.vPosition.x, d.vPosition.y, d.vPosition.z, f ? IDirect3DRMFrameArray_GetSize(f) : 0);
    for (k = 0; f && k < IDirect3DRMFrameArray_GetSize(f); ++k) {
      IDirect3DRMFrame *e = NULL;
      IDirect3DRMFrameArray_GetElement(f, k, &e);
      line("  %lu scene=%d body=%d app=%lx", k, same(e, scene), same(e, body), e ? IDirect3DRMFrame_GetAppData(e) : 0);
      if (e) IDirect3DRMFrame_Release(e);
    }
    if (f) IDirect3DRMFrameArray_Release(f);
    if (v) IDirect3DRMVisual_Release(v);
  }
  if (a > (IDirect3DRMPickedArray *)1) {
    line(" array=%lu", refs(a));
    line(" release=%lu", IDirect3DRMPickedArray_Release(a));
  }
}
static void more_picks(void) {
  static unsigned tri[] = {0, 1, 2};
  static const long at[][2] = {{320, 240}, {300, 260}, {340, 220}, {0, 0}, {639, 479}, {640, 480}, {-1, 240},
                               {251, 171}, {249, 169}, {390, 240}};
  IDirect3DRMFrame2 *arm = NULL, *hand = NULL;
  IDirect3DRMViewport *small = NULL;
  IDirect3DRMPickedArray *a = NULL;
  IDirect3DRMTexture2 *t = NULL;
  D3DRMVERTEX v[3];
  D3DRMGROUPINDEX id;
  int i;
  pick("empty", view, 320, 240);
  known[0] = square(3, 10, 0);
  put(known[0]);
  IDirect3DRMFrame2_SetAppData(body, 0x1234);
  /* Before the scene is drawn with it, and after. */
  pick("not drawn", view, 320, 240);
  frame("to pick");
  for (i = 0; i < 10; ++i) pick("square", view, at[i][0], at[i][1]);
  place(body, 0, 0, 5, 1, 0);
  pick("moved, not drawn", view, 320, 240);
  place(body, 0, 0, 0, .8f, .6f);
  pick("turned", view, 320, 240);
  pick("turned", view, 280, 240);
  place(body, 0, 0, 0, 1, 0);
  /* Another group, a face away, frames below and a mesh before the front. */
  for (i = 0; i < 3; ++i) {
    memset(v + i, 0, sizeof *v);
    v[i].position.x = i == 1 ? 1.f : -1.f; v[i].position.y = i == 2 ? -1.f : 1.f; v[i].position.z = 9;
    v[i].normal.z = -1;
  }
  IDirect3DRMMesh_AddGroup(known[0], 3, 1, 3, tri, &id);
  IDirect3DRMMesh_SetVertices(known[0], id, 0, 3, v);
  pick("two groups", view, 310, 230);
  known[1] = square(1, 7, 1);
  put(known[1]);
  pick("a square that faces away", view, 320, 240);
  take(known[1]); known[1] = NULL;
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)body, &arm);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)arm, &hand);
  IDirect3DRMFrame2_SetAppData(arm, 0xa); IDirect3DRMFrame2_SetAppData(hand, 0xb);
  known[2] = square(1, 8, 0);
  IDirect3DRMFrame2_AddVisual(hand, (IDirect3DRMVisual *)known[2]);
  pick("frames below", view, 320, 240);
  known[3] = square(1, .5f, 0);
  put(known[3]);
  pick("before the front", view, 320, 240);
  take(known[3]); known[3] = NULL;
  /* A far square, added first, then the same mesh in two frames. */
  known[4] = square(1, 30, 0);
  put(known[4]);
  pick("three deep", view, 320, 240);
  IDirect3DRMFrame2_AddVisual(arm, (IDirect3DRMVisual *)known[4]);
  pick("one mesh twice", view, 320, 240);
  /* Qualities and colors that show nothing. */
  IDirect3DRMMesh_SetGroupQuality(known[2], 0, D3DRMRENDER_WIREFRAME);
  pick("wireframe", view, 320, 240);
  IDirect3DRMMesh_SetGroupColor(known[2], 0, 0x00ffffff);
  pick("clear", view, 320, 240);
  /* The mesh's texture as a decal. */
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8; image.buffer1 = tex; image.palette_size = 256; image.palette = pal;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  IDirect3DRM2_CreateTexture(rm, &image, &t);
  place(hand, 0, 0, 6, 1, 0);
  IDirect3DRMFrame2_AddVisual(hand, (IDirect3DRMVisual *)t);
  pick("with a decal", view, 322, 242);
  IDirect3DRMFrame2_DeleteVisual(hand, (IDirect3DRMVisual *)t);
  /* A viewport on part of the target. */
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 100, 50, 320, 240, &small);
  if (small) {
    pick("part of the target", small, 160, 120);
    pick("part of the target", small, 260, 170);
    pick("part of the target", small, 20, 20);
    IDirect3DRMViewport_Release(small);
  }
  TRY("no output", LOG("no output=%08lx", IDirect3DRMViewport_Pick(view, 320, 240, NULL)));
  IDirect3DRMViewport_Pick(view, 320, 240, &a);
  if (a) {
    IDirect3DRMVisual *w = NULL;
    IDirect3DRMFrameArray *f = NULL;
    D3DRMPICKDESC d;
    HRESULT hr;
    DWORD n = IDirect3DRMPickedArray_GetSize(a);
    TRY("no visual", LOG("no visual=%08lx", IDirect3DRMPickedArray_GetPick(a, 0, NULL, &f, &d)));
    TRY("no frames", LOG("no frames=%08lx", IDirect3DRMPickedArray_GetPick(a, 0, &w, NULL, &d)));
    TRY("no place", LOG("no place=%08lx", IDirect3DRMPickedArray_GetPick(a, 0, &w, &f, NULL)));
    w = (void *)1; f = (void *)1;
    hr = IDirect3DRMPickedArray_GetPick(a, n, &w, &f, &d);
    line("past=%08lx visual=%d frames=%d", hr, (int)(INT_PTR)w, (int)(INT_PTR)f);
    IDirect3DRMPickedArray_Release(a);
  }
}

#ifndef OBJECTS_PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  guard_start("C:\\OBJECTS.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    IDirect3DRMDeviceArray *none = (void *)1;
    hr = IDirect3DRM2_GetDevices(rm, &none);
    line("devices before one=%08lx null=%d size=%ld", hr, none == NULL,
         none > (IDirect3DRMDeviceArray *)1 ? (long)IDirect3DRMDeviceArray_GetSize(none) : -1L);
    TRY("setup", setup());
    line("== material");
    TRY("material", material_object());
    TRY("material drawn", material_drawn());
    line("== lists");
    TRY("lists", lists());
    line("== again");
    TRY("again", again());
    line("== picks");
    TRY("picks", more_picks());
  }
  line("done");
  ExitProcess(0);
}
#endif
