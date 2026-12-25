/* More of what Retained Mode draws on Windows 98 SE, on top of render.c:
   turned lit meshes, spot and parallel point lights, whose lights count,
   perspective correction, texture qualities, decals and render modes. */
#define WinMain render_main
#include "render.c"
#undef WinMain

static IDirect3DRMFrame2 *under(IDirect3DRMFrame2 *f) {
  IDirect3DRMFrame2 *n = NULL;
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)f, (IDirect3DRMFrame2 **)&n);
  return n;
}
static void drop(IDirect3DRMLight **l, IDirect3DRMFrame2 *f) {
  IDirect3DRMFrame2_DeleteLight(f, *l);
  IDirect3DRMLight_Release(*l);
  *l = NULL;
}
static void draw_part(const char *tag, IDirect3DRMFrame2 *f) {
  HRESULT h1 = IDirect3DRMViewport_Clear(view);
  HRESULT h2 = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)f);
  if (h1 || h2) line("clear=%08lx render=%08lx", h1, h2);
  sample(tag);
}
static DWORD render_state(DWORD s) {
  DWORD v = 0;
  IDirect3DDevice2_GetRenderState(dev, s, &v);
  return v;
}
static const float cosine[] = {1, .8660254f, .5f, .8660254f}, sine[] = {0, .5f, .8660254f, -.5f};

static void turned(void) {
  IDirect3DRMMesh *m = square(3, 0, 0);
  IDirect3DRMFrame2 *lf = under(scene);
  IDirect3DRMLight *l = light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, lf);
  char tag[40];
  int i, k;
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  for (k = 0; k < 3; ++k) {
    static const D3DRMLIGHTTYPE t[] = {D3DRMLIGHT_DIRECTIONAL, D3DRMLIGHT_POINT, D3DRMLIGHT_PARALLELPOINT};
    drop(&l, lf);
    l = light(t[k], 1, 1, 1, lf);
    for (i = 0; i < 4; ++i) {
      place(body, 0, 0, 10, cosine[i], sine[i]);
      wsprintfA(tag, "light %d mesh turn %d", t[k], i);
      frame(tag);
    }
  }
  /* The parallel point light from the side, on a frame and on a mesh that
     lies away from its frame. */
  place(body, 0, 0, 10, 1, 0);
  place(lf, 10, 0, 0, 1, 0);
  frame("parallel point aside");
  place(lf, 0, 0, 20, 1, 0);
  frame("parallel point behind");
  take(m);
  m = square(3, 10, 0);
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  place(body, 0, 0, 0, 1, 0);
  place(lf, 0, 0, -5, 1, 0);
  frame("parallel point, mesh away from its frame");
  place(lf, 5, 0, 0, 1, 0);
  frame("parallel point beside the frame");
  drop(&l, lf);
  /* Scales. The square's normals point at the camera, then half aside. */
  l = light(D3DRMLIGHT_DIRECTIONAL, 1, 1, 1, lf);
  place(lf, 0, 0, 0, 1, 0);
  for (k = 0; k < 2; ++k) {
    static const float f[][3] = {{2, 2, 2}, {2, 1, 1}, {1, 1, 2}, {1, 1, .5f}};
    if (k) {
      D3DRMVERTEX v[4];
      IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
      for (i = 0; i < 4; ++i) { v[i].normal.x = .70710678f; v[i].normal.z = -.70710678f; }
      IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    }
    for (i = 0; i < 4; ++i) {
      D3DRMMATRIX4D s = {{0}};
      s[0][0] = f[i][0]; s[1][1] = f[i][1]; s[2][2] = f[i][2]; s[3][3] = 1;
      IDirect3DRMFrame2_AddTransform(body, D3DRMCOMBINE_REPLACE, s);
      wsprintfA(tag, "normals %d scale %d", k, i);
      frame(tag);
    }
  }
  place(body, 0, 0, 0, 1, 0);
  drop(&l, lf);
  take(m);
}
static void spots(void) {
  /* Half sizes of a square at 10 whose corners are 8 to 28 degrees off. */
  static const float h[] = {.9938f, 1.1213f, 1.2468f, 1.3745f, 1.5030f, 1.6325f, 1.7630f, 1.8947f, 2.1620f, 2.5737f, 3.2973f, 3.7598f};
  static const float angle[][2] = {{0, 0}, {.8f, 1.2f}, {.2f, 1.0f}, {1.0f, .4f}};
  IDirect3DRMLight *l = light(D3DRMLIGHT_SPOT, 1, 1, 1, scene);
  char tag[60];
  int i, k;
  line("umbra=%g penumbra=%g", IDirect3DRMLight_GetUmbra(l), IDirect3DRMLight_GetPenumbra(l));
  line("range=%g attenuation=%g %g %g", IDirect3DRMLight_GetRange(l), IDirect3DRMLight_GetConstantAttenuation(l),
       IDirect3DRMLight_GetLinearAttenuation(l), IDirect3DRMLight_GetQuadraticAttenuation(l));
  for (k = 0; k < 4; ++k) {
    if (k) {
      LOG("umbra=%08lx penumbra=%08lx", IDirect3DRMLight_SetUmbra(l, angle[k][0]), IDirect3DRMLight_SetPenumbra(l, angle[k][1]));
      line("now umbra=%g penumbra=%g", IDirect3DRMLight_GetUmbra(l), IDirect3DRMLight_GetPenumbra(l));
    }
    for (i = 0; i < 12; ++i) {
      IDirect3DRMMesh *m = square(h[i], 10, 0);
      put(m);
      IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
      wsprintfA(tag, "spot %d corner %d", k, i);
      frame(tag);
      take(m);
    }
  }
  drop(&l, scene);
}
static void whose(void) {
  IDirect3DRMMesh *m = square(3, 10, 0), *n;
  IDirect3DRMFrame2 *side = under(scene), *low = under(body), *shown = NULL, *other = NULL;
  IDirect3DRMLight *l, *k;
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, side);
  draw_part("light on a sibling, scene", scene);
  draw_part("light on a sibling, body", body);
  drop(&l, side);
  l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, low);
  draw_part("light on a child, body", body);
  drop(&l, low);
  l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, body);
  n = square(3, 10, 0);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xffffffff);
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  IDirect3DRMFrame2_AddVisual(side, (IDirect3DRMVisual *)m);
  draw_part("light on the body, sibling", side);
  IDirect3DRMFrame2_DeleteVisual(side, (IDirect3DRMVisual *)m);
  put(m);
  drop(&l, body);
  /* A frame that is only a visual. */
  IDirect3DRM2_CreateFrame(rm, NULL, &shown);
  l = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, shown);
  IDirect3DRMFrame2_AddVisual(scene, (IDirect3DRMVisual *)shown);
  draw_part("light on a frame among the visuals", scene);
  IDirect3DRMFrame2_DeleteVisual(scene, (IDirect3DRMVisual *)shown);
  drop(&l, shown);
  /* More light than there is, on half and on full white. */
  l = light(D3DRMLIGHT_AMBIENT, .75f, .75f, .75f, scene);
  k = light(D3DRMLIGHT_AMBIENT, .75f, .5f, .25f, scene);
  draw_part("lights over one", scene);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
  draw_part("lights over one, gray", scene);
  drop(&k, scene);
  LOG("set=%08lx color=%08lx", IDirect3DRMLight_SetColor(l, 0xff4080c0), IDirect3DRMLight_GetColor(l));
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  draw_part("light set to 4080c0", scene);
  IDirect3DRMLight_SetColorRGB(l, 1, 1, 1);
  /* The material mode 1 at the frame that Render gets. */
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMFrame2_SetColor(scene, 0xff00ff00);
  IDirect3DRMFrame2_SetMaterialMode(scene, D3DRMMATERIAL_FROMFRAME);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMPARENT);
  draw_part("from the parent above the part", body);
  IDirect3DRMFrame2_SetMaterialMode(scene, D3DRMMATERIAL_FROMPARENT);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
  /* Clear with the camera in another scene than the one drawn. */
  IDirect3DRM2_CreateFrame(rm, NULL, &other);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(other, 0, 1, 0);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  LOG("render other=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)other));
  LOG("clear=%08lx", IDirect3DRMViewport_Clear(view));
  sample("clear after another scene");
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  drop(&l, scene);
  take(m);
  IDirect3DRMMesh_Release(n);
}
static void shades(void) {
  static const DWORD q[] = {D3DRMRENDER_FLAT, D3DRMRENDER_GOURAUD};
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMFrame2 *lf = under(scene);
  IDirect3DRMLight *l = light(D3DRMLIGHT_POINT, 1, 1, 1, lf);
  char tag[40];
  int i, k;
  static const float at[][2] = {{-3, 3}, {3, 3}, {3, -3}, {-3, -3}};
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  for (i = 0; i < 2; ++i)
    for (k = 0; k < 4; ++k) {
      place(lf, at[k][0], at[k][1], 8, 1, 0);
      IDirect3DRMMesh_SetGroupQuality(m, 0, q[i]);
      wsprintfA(tag, "quality %lx light at corner %d", q[i], k);
      frame(tag);
    }
  drop(&l, lf);
  l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ff0000);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  for (i = 0; i < 7; ++i) {
    static const DWORD mode[] = {0, 1, 4, 8, 16, 32, 33};
    HRESULT hr = IDirect3DRMDevice2_SetRenderMode(rdev, mode[i]);
    line("render mode %lu=%08lx get=%lu", mode[i], hr, IDirect3DRMDevice2_GetRenderMode(rdev));
    wsprintfA(tag, "half red in mode %lu", mode[i]);
    frame(tag);
  }
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  drop(&l, scene);
  take(m);
}
static void pictures(void) {
  IDirect3DRMMesh *m = square(6, 0, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMTexture2 *t = NULL;
  IDirect3DRMTexture3 *t3 = NULL, *g3 = NULL;
  IDirect3DRMFrame3 *f3 = NULL;
  char tag[40];
  int i;
  for (i = 0; i < 64; ++i) tex[i] = 1 + ((i & 7) >= 4) + 2 * (i >= 32);
  pal[1].red = 255; pal[2].green = 255; pal[3].blue = 255;
  pal[4].red = pal[4].green = pal[4].blue = 255;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  LOG("texture=%08lx", IDirect3DRM2_CreateTexture(rm, &image, (void *)&t));
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
  place(body, 0, 0, 12, .5f, .8660254f);
  for (i = 0; i < 8; i += 4) {
    IDirect3DRMMesh_SetGroupMapping(m, 0, i);
    wsprintfA(tag, "tilted, mapping %d", i);
    frame(tag);
    line("perspective=%lu", render_state(4));
  }
  IDirect3DRMMesh_SetGroupMapping(m, 0, 0);
  frame("tilted, mapping 0 again");
  line("perspective=%lu", render_state(4));
  place(body, 0, 0, 12, 1, 0);
  for (i = 0; i < 6; ++i) {
    IDirect3DRMDevice2_SetTextureQuality(rdev, i);
    wsprintfA(tag, "texture quality %d", i);
    frame(tag);
    line("mag=%lu min=%lu", render_state(17), render_state(18));
  }
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0);
  /* The group has a texture and the frame has none. */
  IDirect3DRMFrame2_SetColor(body, 0xffff00ff);
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMFRAME);
  frame("from a frame without a texture");
  IDirect3DRMFrame2_SetMaterialMode(body, D3DRMMATERIAL_FROMMESH);
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  /* A decal: the texture itself is the visual. */
  LOG("decal=%08lx", IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t));
  frame("decal");
  LOG("size=%08lx", t->lpVtbl->SetDecalSize(t, 6, 6));
  frame("decal of 6 by 6");
  LOG("origin=%08lx", t->lpVtbl->SetDecalOrigin(t, 4, 4));
  frame("decal with its origin in the middle");
  LOG("scale=%08lx", t->lpVtbl->SetDecalScale(t, FALSE));
  frame("decal without scaling");
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t);
  /* Which interface Frame3's GetTexture gives. */
  IDirect3DRMFrame2_SetTexture(body, (IDirect3DRMTexture *)t);
  IDirect3DRMFrame2_QueryInterface(body, &IID_IDirect3DRMFrame3, (void **)&f3);
  t->lpVtbl->QueryInterface(t, &IID_IDirect3DRMTexture3, (void **)&t3);
  if (f3 && t3) {
    HRESULT hr = f3->lpVtbl->GetTexture(f3, &g3);
    line("Frame3 GetTexture=%08lx third=%d", hr, g3 == t3);
  }
  IDirect3DRMFrame2_SetTexture(body, NULL);
  place(body, 0, 0, 0, 1, 0);
  drop(&l, scene);
}
static void colors(BYTE r, BYTE g, BYTE b) { pal[1].red = r; pal[1].green = g; pal[1].blue = b; }
/* When a new palette, new pixels and a color key show. The square has one
   color, which each step changes. */
static void changes(void) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMTexture2 *t[3] = {NULL};
  char name[32];
  int i;
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  memset(tex, 1, sizeof tex);
  for (i = 0; i < 3; ++i) IDirect3DRM2_CreateTexture(rm, &image, (void *)&t[i]);
  /* A texture that is drawn with quality 2 from the start. */
  IDirect3DRMDevice2_SetTextureQuality(rdev, 2);
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t[0]);
  colors(255, 0, 0); frame("quality 2, red");
  colors(0, 255, 0); frame("quality 2, green palette");
  t[0]->lpVtbl->Changed(t[0], FALSE, TRUE); frame("quality 2, palette changed");
  colors(0, 0, 255);
  t[0]->lpVtbl->Changed(t[0], TRUE, TRUE); frame("quality 2, blue, both changed");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0);
  colors(255, 255, 0); frame("then quality 0, yellow palette");
  t[0]->lpVtbl->Changed(t[0], TRUE, TRUE); frame("quality 0, both changed");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 2); frame("then quality 2 again");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0); frame("then quality 0 again");
  /* One drawn with quality 0 first, and nothing is told to it. */
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t[1]);
  colors(255, 0, 0); frame("second, quality 0, red");
  colors(0, 255, 0);
  IDirect3DRMDevice2_SetTextureQuality(rdev, 2); frame("second, quality 2, green palette");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0); frame("second, quality 0 again");
  memset(tex, 4, sizeof tex);
  IDirect3DRMDevice2_SetTextureQuality(rdev, 1); frame("second, quality 1, white pixels");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 2); frame("second, quality 2, white pixels");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0);
  /* A color key set after the first draw, then Changed. */
  memset(tex, 0, sizeof tex);
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t[2]);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 1, 0, 1);
  frame("third, black");
  t[2]->lpVtbl->SetDecalTransparency(t[2], TRUE); frame("third, transparent");
  t[2]->lpVtbl->Changed(t[2], TRUE, FALSE); frame("third, transparent, pixels changed");
  t[2]->lpVtbl->Changed(t[2], TRUE, TRUE); frame("third, transparent, both changed");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 2); frame("third, transparent, quality 2");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  /* A name that isn't there. */
  {
    DWORD n = 32;
    HRESULT hr;
    memset(name, 'x', sizeof name);
    hr = IDirect3DRMMesh_GetName(m, &n, name);
    line("name=%08lx n=%lu first=%02x", hr, n, (BYTE)name[0]);
    n = 32;
    hr = IDirect3DRMMesh_GetName(m, &n, NULL);
    line("name without a buffer=%08lx n=%lu", hr, n);
    TRY("name without a size", line("name without a size=%08lx", IDirect3DRMMesh_GetName(m, NULL, name)));
  }
  take(m);
  drop(&l, scene);
}
static void positions(void) {
  IDirect3DRMFrame2 *f;
  D3DVECTOR v = {9, 9, 9};
  HRESULT hr;
  place(body, 1, 2, 3, .5f, .8660254f);
  f = under(body);
  place(f, 4, 5, 6, 1, 0);
  hr = IDirect3DRMFrame2_GetPosition(f, NULL, &v);
  line("position=%08lx %g %g %g", hr, v.x, v.y, v.z);
  hr = IDirect3DRMFrame2_GetPosition(f, (IDirect3DRMFrame *)scene, &v);
  line("in the scene=%08lx %g %g %g", hr, v.x, v.y, v.z);
  hr = IDirect3DRMFrame2_GetPosition(f, (IDirect3DRMFrame *)body, &v);
  line("in its parent=%08lx %g %g %g", hr, v.x, v.y, v.z);
  hr = IDirect3DRMFrame2_GetPosition(body, (IDirect3DRMFrame *)f, &v);
  line("in its child=%08lx %g %g %g", hr, v.x, v.y, v.z);
  hr = IDirect3DRMFrame2_GetPosition(f, (IDirect3DRMFrame *)f, &v);
  line("in itself=%08lx %g %g %g", hr, v.x, v.y, v.z);
  place(body, 0, 0, 0, 1, 0);
}
static void parts(void) {
  IDirect3DRMViewport2 *v2 = NULL;
  IDirect3DRMMesh *m = square(3, 10, 0), *n = square(3, 12, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMViewport_QueryInterface(view, &IID_IDirect3DRMViewport2, (void **)&v2);
  if (!v2) { line("no Viewport2"); return; }
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  put(m);
  frame("near square");
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
  put(n);
  LOG("clear target=%08lx", v2->lpVtbl->Clear(v2, D3DRMCLEAR_TARGET));
  IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  sample("far square, target cleared");
  frame("far square");
  LOG("clear depth=%08lx", v2->lpVtbl->Clear(v2, D3DRMCLEAR_ZBUFFER));
  sample("depth cleared");
  LOG("clear none=%08lx", v2->lpVtbl->Clear(v2, 0));
  sample("nothing cleared");
  drop(&l, scene);
  take(n);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  guard_start("C:\\SHADE.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    TRY("turned", turned());
    TRY("whose", whose());
    TRY("shades", shades());
    TRY("pictures", pictures());
    TRY("changes", changes());
    TRY("positions", positions());
    TRY("parts", parts());
    TRY("spots", spots());
  }
  line("done");
  ExitProcess(0);
}
