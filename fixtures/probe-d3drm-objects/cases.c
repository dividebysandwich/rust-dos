/* Cases of Retained Mode materials, lists and Pick on Windows 98 SE that
   objects.c and shine.c leave open. On top of objects.c. */
#define OBJECTS_PART
#include "objects.c"

static IDirect3DRMFrame2 *lf;
static IDirect3DRMMesh *m;
static IDirect3DRMMaterial *k;

static void unlit(const char *when) {
  static const D3DRMRENDERQUALITY q[] = {D3DRMRENDER_UNLITFLAT, D3DRMSHADE_GOURAUD | D3DRMLIGHT_OFF | D3DRMFILL_SOLID};
  char tag[80];
  int i;
  for (i = 0; i < 2; ++i) {
    IDirect3DRMMesh_SetGroupQuality(m, 0, q[i]);
    sprintf(tag, "unlit %lx %s, specular state %lu:", (DWORD)q[i], when, render_state(29));
    frame(tag);
  }
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
}
/* Each type of light head-on, in quarters, on white and on half. */
static void quarters(void) {
  static const D3DRMLIGHTTYPE types[] = {D3DRMLIGHT_AMBIENT, D3DRMLIGHT_DIRECTIONAL, D3DRMLIGHT_POINT,
                                         D3DRMLIGHT_PARALLELPOINT, D3DRMLIGHT_SPOT};
  char tag[80];
  int i, j, h;
  place(lf, 0, 0, -5, 1, 0);
  for (i = 0; i < 5; ++i)
    for (j = 1; j < 5; ++j) {
      IDirect3DRMLight *l = light(types[i], j / 4.f, j / 4.f, j / 4.f, lf);
      if (types[i] == D3DRMLIGHT_SPOT) { IDirect3DRMLight_SetPenumbra(l, 2.5f); IDirect3DRMLight_SetUmbra(l, 2); }
      for (h = 0; h < 2; ++h) {
        IDirect3DRMMesh_SetGroupColorRGB(m, 0, h ? .5f : 1, h ? .5f : 1, h ? .5f : 1);
        sprintf(tag, "type %d, %d quarters, group %s:", (int)types[i], j, h ? "half" : "white");
        frame(tag);
      }
      IDirect3DRMFrame2_DeleteLight(lf, l);
      IDirect3DRMLight_Release(l);
    }
}
/* A light behind the square, which the half vector still faces. */
static void behind(void) {
  static const D3DRMLIGHTTYPE types[] = {D3DRMLIGHT_DIRECTIONAL, D3DRMLIGHT_POINT, D3DRMLIGHT_PARALLELPOINT};
  char tag[80];
  int i, j;
  IDirect3DRMMesh *far_one = m;
  m = square(1, 0, 0);
  take(far_one);
  put(m);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 0);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  IDirect3DRMMaterial_SetPower(k, 1);
  place(body, 0, 0, 10, 1, 0);
  for (i = 0; i < 3; ++i) {
    IDirect3DRMLight *l = light(types[i], 1, 1, 1, lf);
    for (j = -1; j < 2; ++j) {
      /* A quarter of the way behind it, level with it, and before it. */
      float s = .25f * j;
      place(lf, -.96824584f, 0, 10 - s, s ? s : 0, -.96824584f);
      if (!j) place(lf, -1, 0, 10, 0, -1);
      sprintf(tag, "type %d, %s the square:", (int)types[i], j < 0 ? "behind" : j ? "before" : "level with");
      frame(tag);
    }
    IDirect3DRMFrame2_DeleteLight(lf, l);
    IDirect3DRMLight_Release(l);
  }
  place(body, 0, 0, 0, 1, 0);
  place(lf, 0, 0, 0, 1, 0);
  take(m);
  m = square(3, 10, 0);
  put(m);
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
}
static void ambients(void) {
  IDirect3DRMMaterial2 *k2 = NULL;
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, lf);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, .25f, .25f, .25f);
  frame("ambient color black:");
  IDirect3DRMMaterial_QueryInterface(k, &IID_IDirect3DRMMaterial2, (void **)&k2);
  if (k2) {
    IDirect3DRMMaterial2_SetAmbient(k2, 1, 0, 0);
    frame("ambient color red:");
    IDirect3DRMMaterial2_SetAmbient(k2, 0, 0, 0);
    IDirect3DRMMaterial2_Release(k2);
  }
  IDirect3DRMFrame2_DeleteLight(lf, l);
  IDirect3DRMLight_Release(l);
}
/* Texels whose colors a 565 texture would round. */
static void texels(void) {
  static const unsigned char c[][3] = {{128, 64, 100}, {100, 100, 100}, {132, 65, 99}, {4, 2, 4}, {252, 254, 250}};
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, lf);
  char tag[80];
  int i;
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, 1, 1);
  memset(tex, 1, sizeof tex);
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8; image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  for (i = 0; i < 5; ++i) {
    IDirect3DRMTexture2 *t = NULL;
    pal[1].red = c[i][0]; pal[1].green = c[i][1]; pal[1].blue = c[i][2];
    IDirect3DRM2_CreateTexture(rm, &image, &t);
    IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
    sprintf(tag, "texel %d %d %d:", c[i][0], c[i][1], c[i][2]);
    frame(tag);
    IDirect3DRMMesh_SetGroupTexture(m, 0, NULL);
    IDirect3DRMTexture2_Release(t);
  }
  IDirect3DRMFrame2_DeleteLight(lf, l);
  IDirect3DRMLight_Release(l);
}
static void objects(void) {
  IDirect3DRM3 *rm3 = NULL;
  IDirect3DRMMaterial2 *a = NULL, *b = NULL;
  IDirect3DRMMaterial *n = NULL;
  HRESULT hr;
  hr = IDirect3DRM2_QueryInterface(rm, &IID_IDirect3DRM3, (void **)&rm3);
  line("third root=%08lx", hr);
  if (rm3) {
    hr = IDirect3DRM3_CreateMaterial(rm3, 10, &a);
    line("its material=%08lx", hr);
    if (a) {
      IDirect3DRMMaterial2_QueryInterface(a, &IID_IDirect3DRMMaterial2, (void **)&b);
      line("second interface=%d", a == b);
      if (b) IDirect3DRMMaterial2_Release(b);
      IDirect3DRMMaterial2_Release(a);
    }
    IDirect3DRM3_Release(rm3);
  }
  hr = IDirect3DRM2_CreateMaterial(rm, -1, &n);
  line("power -1=%08lx made=%d", hr, n != NULL);
  if (n) { line("power=%g", IDirect3DRMMaterial_GetPower(n)); IDirect3DRMMaterial_Release(n); }
  LOG("a mesh as material=%08lx", IDirect3DRMMesh_SetGroupMaterial(m, 0, (IDirect3DRMMaterial *)m));
  TRY("material, no output", LOG("material, no output=%08lx", IDirect3DRMMesh_GetGroupMaterial(m, 0, NULL)));
}
static void transforms(const char *tag) {
  D3DVECTOR p = {0, 0, 10};
  D3DRMVECTOR4D r;
  IDirect3DRMViewport_Transform(view, &r, &p);
  line("%s transform %g %g %g %g", tag, r.x, r.y, r.z, r.w);
}
/* What Pick does to a camera that moved, without a Render. */
static void moved(void) {
  known[0] = m;
  place(cam, 0, 0, 0, 1, 0);
  frame("camera at 0:");
  transforms("drawn");
  place(cam, 5, 0, 0, 1, 0);
  pick("camera at 5", view, 320, 240);
  pick("camera at 5", view, 160, 240);
  transforms("camera at 5");
  place(cam, 0, 5, 0, 1, 0);
  transforms("camera up 5");
  pick("camera up 5", view, 320, 240);
  pick("camera up 5", view, 320, 400);
  transforms("camera up 5, picked");
  place(cam, 0, 0, 0, 1, 0);
  frame("camera back:");
  transforms("camera back");
  /* The mesh's frame, and one beside it. */
  place(body, 0, 0, 20, 1, 0);
  pick("body at 20", view, 320, 240);
  place(body, 0, 0, 0, 1, 0);
}
static void pick_cases(void) {
  static const D3DRMRENDERQUALITY q[] = {D3DRMRENDER_UNLITFLAT, D3DRMRENDER_FLAT,
                                         D3DRMSHADE_GOURAUD | D3DRMLIGHT_ON | D3DRMFILL_POINTS};
  static unsigned two[] = {4, 5, 6, 0, 1, 2};
  IDirect3DRMFrame2 *shown = NULL;
  IDirect3DRMViewport *small = NULL;
  D3DRMVERTEX v[7];
  D3DRMGROUPINDEX id;
  char tag[80];
  int i;
  known[0] = m;
  IDirect3DRMFrame2_SetAppData(body, 0x1234);
  known[1] = square(20, 150, 0);
  put(known[1]);
  pick("past the back", view, 320, 240);
  take(known[1]); known[1] = NULL;
  for (i = 0; i < 3; ++i) {
    IDirect3DRMMesh_SetGroupQuality(m, 0, q[i]);
    sprintf(tag, "quality %lx", (DWORD)q[i]);
    pick(tag, view, 320, 240);
  }
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  IDirect3DRMDevice2_SetRenderMode(rdev, D3DRMRENDERMODE_BLENDEDTRANSPARENCY);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0x00ffffff);
  pick("clear, blended", view, 320, 240);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  /* The mesh is 128 to 512 across, the viewport 200 to 440. */
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 200, 120, 240, 240, &small);
  if (small) {
    pick("small viewport", small, 320, 240);
    pick("small viewport, outside", small, 195, 240);
    pick("small viewport, edge", small, 200, 240);
    pick("small viewport, far edge", small, 440, 240);
    IDirect3DRMViewport_Release(small);
  }
  /* Tilted, by an angle whose cosine is 0.8. */
  place(body, -6, 0, 2, .8f, .6f);
  pick("tilted", view, 320, 240);
  pick("tilted", view, 340, 250);
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMViewport_SetProjection(view, D3DRMPROJECT_ORTHOGRAPHIC);
  pick("orthographic", view, 320, 240);
  pick("orthographic", view, 400, 300);
  IDirect3DRMViewport_SetProjection(view, D3DRMPROJECT_PERSPECTIVE);
  /* At one depth: two meshes of one frame, then two groups of a mesh. */
  known[2] = square(1, 10, 0); known[3] = square(1, 10, 0);
  put(known[2]); put(known[3]);
  pick("three meshes at one depth", view, 320, 230);
  take(known[2]); take(known[3]); known[2] = known[3] = NULL;
  /* A group whose first face is behind its second. */
  for (i = 0; i < 7; ++i) {
    memset(v + i, 0, sizeof *v);
    v[i].position.x = (i & 3) == 1 || (i & 3) == 2 ? 1.f : -1.f;
    v[i].position.y = (i & 3) < 2 ? 1.f : -1.f;
    v[i].position.z = i < 4 ? 8.f : 9.f;
    v[i].normal.z = -1;
  }
  IDirect3DRMMesh_AddGroup(m, 7, 2, 3, two, &id);
  IDirect3DRMMesh_SetVertices(m, id, 0, 7, v);
  pick("two faces of a group", view, 325, 235);
  IDirect3DRMMesh_AddGroup(m, 7, 2, 3, two, &id);
  IDirect3DRMMesh_SetVertices(m, id, 0, 7, v);
  pick("two equal groups", view, 325, 235);
  /* A frame that is a visual. */
  IDirect3DRM2_CreateFrame(rm, NULL, &shown);
  IDirect3DRMFrame2_SetAppData(shown, 0xc);
  known[4] = square(1, 6, 0);
  IDirect3DRMFrame2_AddVisual(shown, (IDirect3DRMVisual *)known[4]);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)shown);
  pick("a frame among the visuals", view, 325, 235);
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)shown);
  IDirect3DRMFrame2_Release(shown);
  IDirect3DRMMesh_Release(known[4]); known[4] = NULL;
}
static void ends(void) {
  IDirect3DRMViewport *a = NULL, *b = NULL;
  IDirect3DRMViewportArray *list = NULL;
  IDirect3DRMDeviceArray *devs = NULL;
  IDirect3DRMDevice2 *second = NULL;
  HRESULT hr;
  ULONG n;
  /* A list that holds the last reference of two viewports. */
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 64, 64, &a);
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 32, 32, &b);
  IDirect3DRMViewport_AddDestroyCallback(a, goes, (void *)1);
  IDirect3DRMViewport_AddDestroyCallback(b, goes, (void *)2);
  IDirect3DRMDevice2_GetViewports(rdev, &list);
  n = IDirect3DRMViewport_Release(a);
  line("first viewport left=%lu", n);
  n = IDirect3DRMViewport_Release(b);
  line("second viewport left=%lu", n);
  n = list->lpVtbl->Release(list);
  line("list left=%lu", n);
  ports("viewports left");
  /* Two wrappers of one immediate device. */
  hr = IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &second);
  line("second device=%08lx", hr);
  if (second) {
    DWORD i;
    IDirect3DRM2_GetDevices(rm, &devs);
    n = devs ? IDirect3DRMDeviceArray_GetSize(devs) : 0;
    for (i = 0; i < n; ++i) {
      IDirect3DRMDevice *d = NULL;
      IDirect3DRMDeviceArray_GetElement(devs, i, &d);
      line(" %lu first=%d second=%d", i, same(d, rdev), same(d, second));
      if (d) IDirect3DRMDevice_Release(d);
    }
    n = IDirect3DRMDevice2_Release(second);
    line("second device left=%lu", n);
    n = devs ? IDirect3DRMDeviceArray_Release(devs) : 0;
    line("list left=%lu", n);
    devices("devices left", rm);
  }
  LOG("buffers 4=%08lx", IDirect3DRMDevice2_SetBufferCount(rdev, 4));
  line("buffers=%lu", IDirect3DRMDevice2_GetBufferCount(rdev));
  LOG("buffers 100=%08lx", IDirect3DRMDevice2_SetBufferCount(rdev, 100));
  line("buffers=%lu", IDirect3DRMDevice2_GetBufferCount(rdev));
  /* Render state 29 and the buffer count of a device that is wrapped again. */
  IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
  frame("no material left:");
  line("specular state=%lu", render_state(29));
  IDirect3DDevice2_SetRenderState(dev, 29, 0);
  frame("program's state 0:");
  line("specular state=%lu", render_state(29));
  IDirect3DRMViewport_Release(view);
  IDirect3DRMDevice2_Release(rdev);
  rdev = NULL; view = NULL;
  line("released, specular state=%lu", render_state(29));
  if (IDirect3DRM2_CreateDeviceFromD3D(rm, d3d, dev, &rdev)) return;
  line("again, buffers=%lu specular state=%lu", IDirect3DRMDevice2_GetBufferCount(rdev), render_state(29));
  IDirect3DRMDevice2_SetQuality(rdev, D3DRMRENDER_GOURAUD);
  IDirect3DRM2_CreateViewport(rm, (IDirect3DRMDevice *)rdev, (IDirect3DRMFrame *)cam, 0, 0, 640, 480, &view);
  frame("again:");
  line("specular state=%lu", render_state(29));
}
static void all(void) {
  m = square(3, 10, 0);
  put(m);
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &lf);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, .5f, .25f, 0);
  unlit("before a material");
  IDirect3DRM2_CreateMaterial(rm, 10, &k);
  TRY("quarters", quarters());
  IDirect3DRMMesh_SetGroupMaterial(m, 0, k);
  frame("a material:");
  unlit("with a material");
  IDirect3DRMMaterial_SetEmissive(k, .5f, .5f, 0);
  unlit("with an emissive one");
  IDirect3DRMMaterial_SetEmissive(k, 0, 0, 0);
  TRY("behind", behind());
  TRY("ambients", ambients());
  TRY("texels", texels());
  TRY("objects", objects());
  TRY("moved", moved());
  TRY("picks", pick_cases());
  TRY("ends", ends());
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  guard_start("C:\\CASES.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    TRY("all", all());
  }
  line("done");
  ExitProcess(0);
}
