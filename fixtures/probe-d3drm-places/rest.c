/* What corners.c leaves open: the motion of frames without a parent, when
   a rotation's axis gets length 1, what the sort mode goes by and whose it
   is, decals of their own size in the fog, and a table's fog on Windows
   98 SE. */
#define CORNERS_PART
#include "corners.c"

static IDirect3DRMFrame3 *root_frame(void) {
  IDirect3DRMFrame3 *f = NULL;
  IDirect3DRM3_CreateFrame(rm3, NULL, &f);
  return f;
}
static void motion_of(const char *tag, IDirect3DRMFrame3 *f, IDirect3DRMFrame3 *by_it, int flag) {
  D3DVECTOR x, y;
  float angle = 0;
  HRESULT hr;
  memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
  hr = IDirect3DRMFrame3_GetVelocity(f, by_it, &x, flag);
  IDirect3DRMFrame3_GetRotation(f, by_it, &y, &angle);
  three(tag, hr, &x, &y);
  LOG(" angle=%08lx", bits(angle));
}
static void alone(void) {
  int i;
  char tag[60];
  for (i = 0; i < 6; ++i) {
    IDirect3DRMFrame3 *f = root_frame(), *g = root_frame(), *k = under(f);
    D3DVECTOR x;
    HRESULT h1 = 0, h2 = 0;
    if (i & 1) h1 = IDirect3DRMFrame3_SetRotation(f, NULL, 2, 0, 0, .5f);
    if (i < 4) h2 = IDirect3DRMFrame3_SetVelocity(f, i & 2 ? g : NULL, 1, 2, 3, FALSE);
    if (i == 4) { replace(g, stretched); h2 = IDirect3DRMFrame3_SetVelocity(f, g, 1, 2, 3, TRUE); }
    if (i == 5) h2 = IDirect3DRMFrame3_SetVelocity(f, NULL, 1, 2, 3, TRUE);
    line("alone %d=%08lx %08lx", i, h1, h2);
    motion_of(" by the scene", f, NULL, FALSE);
    motion_of(" by another", f, g, TRUE);
    IDirect3DRMFrame3_SetPosition(k, f, 4, 5, 6);
    motion_of(" the one under it", k, NULL, FALSE);
    motion_of(" the one under it, with rotation", k, NULL, TRUE);
    line(" move=%08lx", IDirect3DRMFrame3_Move(f, 1)); where(" f", f); where(" k", k);
    line(" move=%08lx", IDirect3DRMFrame3_Move(f, .5f)); where(" f", f); where(" k", k);
    IDirect3DRMFrame3_GetPosition(f, NULL, &x);
    three(" position", 0, &x, &x);
    /* Under a parent afterwards, and back out of it. */
    replace(g, turned);
    line(" add=%08lx", IDirect3DRMFrame3_AddChild(g, f));
    motion_of(" by the scene", f, NULL, FALSE);
    line(" move=%08lx", IDirect3DRMFrame3_Move(f, 1)); where(" f", f);
    IDirect3DRMFrame3_AddRef(f);
    line(" delete=%08lx", IDirect3DRMFrame3_DeleteChild(g, f));
    motion_of(" by the scene", f, NULL, FALSE);
    line(" move=%08lx", IDirect3DRMFrame3_Move(f, 1)); where(" f", f);
  }
  for (i = 0; i < 9; ++i) {
    D3DRMMATRIX4D m;
    HRESULT hr = 0;
    bent_tree();
    if (i == 8) IDirect3DRMFrame3_GetTransform(b, NULL, m);
    IDirect3DRMFrame3_SetRotation(b, a, 2, 1, 0, .25f);
    if (i == 1) IDirect3DRMFrame3_GetTransform(b, NULL, m);
    if (i == 2) IDirect3DRMFrame3_AddTranslation(b, D3DRMCOMBINE_AFTER, 0, 0, 1);
    if (i == 3) { IDirect3DRMFrame3_AddTranslation(b, D3DRMCOMBINE_AFTER, 0, 0, 1); IDirect3DRMFrame3_GetTransform(b, NULL, m); }
    if (i == 4) hr = IDirect3DRMFrame3_Move(b, 1);
    if (i == 5) IDirect3DRMFrame3_AddTranslation(a, D3DRMCOMBINE_AFTER, 0, 0, 1);
    if (i == 6) hr = IDirect3DRMFrame3_SetVelocity(b, a, 1, 0, 0, FALSE);
    if (i == 7) { IDirect3DRMFrame3_SetRotation(a, top, 0, 3, 4, .5f); IDirect3DRMFrame3_SetVelocity(b, a, 0, 0, 0, FALSE); }
    line("axis %d=%08lx", i, hr);
    motion_of(" by a", b, a, TRUE);
    motion_of(" again", b, a, FALSE);
    motion_of(" by the scene", b, NULL, TRUE);
    motion_of(" by the scene again", b, NULL, FALSE);
  }
  for (i = 0; i < 3; ++i) {
    bent_tree();
    wsprintfA(tag, "look at itself by %d", i);
    line("%s=%08lx", tag, IDirect3DRMFrame3_LookAt(b, b, by(i), 0)); where(" b", b);
  }
}
/* A red square before a green one: what is on top without a depth buffer. */
static void sorts(void) {
  IDirect3DRMFrame3 *f = third(body), *s = third(scene), *one, *two, *deep;
  IDirect3DRMMesh *m, *n;
  int kind, first, i, who;
  char tag[90];
  place(body, 0, 0, 0, 1, 0);
  place(cam, 0, 0, 0, 1, 0);
  for (kind = 0; kind < 5; ++kind)
    for (first = 0; first < 2; ++first) {
      IDirect3DRMFrame3 *near_one, *far_one;
      /* The origin of the frames at 10 and 20, with the squares there (0),
         the other way round (1), the origins alike (2), a frame between
         (3), the squares of f itself against a frame's (4). */
      float zn = kind == 1 ? 20 : kind == 2 ? 15 : 10, zf = kind == 1 ? 10 : kind == 2 ? 15 : 20;
      m = square(2, 10 - (kind == 4 ? 0 : zn), 0);
      n = square(8, 20 - zf, 0);
      IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
      IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
      one = under(f); two = under(f);
      near_one = first ? two : one; far_one = first ? one : two;
      IDirect3DRMFrame3_SetPosition(near_one, f, 0, 0, zn);
      IDirect3DRMFrame3_SetPosition(far_one, f, 0, 0, zf);
      deep = kind == 3 ? under(near_one) : near_one;
      if (kind == 4) IDirect3DRMFrame3_AddVisual(f, U(m));
      else IDirect3DRMFrame3_AddVisual(deep, U(m));
      IDirect3DRMFrame3_AddVisual(far_one, U(n));
      IDirect3DRMFrame3_SetZbufferMode(f, 2);
      for (who = 0; who < 3; ++who)
        for (i = 0; i < 4; ++i) {
          IDirect3DRMFrame3_SetSortMode(s, who == 1 ? i : 0);
          IDirect3DRMFrame3_SetSortMode(f, who == 0 ? i : 0);
          IDirect3DRMFrame3_SetSortMode(one, who == 2 ? i : 0);
          IDirect3DRMFrame3_SetSortMode(two, who == 2 ? i : 0);
          wsprintfA(tag, "kind %d, near %s, sort %d of %s", kind, first ? "second" : "first", i, who == 0 ? "the frame" : who == 1 ? "the scene" : "the frames under it");
          frame(tag);
        }
      IDirect3DRMFrame3_SetSortMode(s, 0);
      if (kind == 4) IDirect3DRMFrame3_DeleteVisual(f, U(m));
      IDirect3DRMFrame3_DeleteChild(f, one);
      IDirect3DRMFrame3_DeleteChild(f, two);
      IDirect3DRMMesh_Release(m); IDirect3DRMMesh_Release(n);
    }
  IDirect3DRMFrame3_SetSortMode(f, 0);
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
}
static void tables(void) {
  static const float ends[][3] = {{0, 1, 1}, {.9f, 1, 3}, {5, 15, .1f}};
  IDirect3DRMFrame3 *s = fog_on();
  IDirect3DRMMesh *n = slope();
  IDirect3DRMTexture2 *t = NULL;
  int i, k;
  char tag[60];
  light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMViewport_SetBack(view, 80);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  for (i = 0; i < 64; ++i) tex[i] = 1;
  pal[1].red = 255;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  line("texture=%08lx", IDirect3DRM2_CreateTexture(rm, &image, (void *)&t));
  t->lpVtbl->SetDecalSize(t, 200, 200);
  t->lpVtbl->SetDecalOrigin(t, 4, 4);
  t->lpVtbl->SetDecalScale(t, FALSE);
  IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t);
  for (k = 0; k < 2; ++k) {
    static const float z[] = {2, 4, 6, 10, 14, 16, 30};
    IDirect3DRMFrame3_SetSceneFogEnable(s, k);
    for (i = 0; i < 7; ++i) {
      far_at(z[i]);
      wsprintfA(tag, "decal of 200 pixels, fog %d, depth %d", k, (int)z[i]);
      frame(tag);
    }
  }
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t);
  place(body, 0, 0, 0, 1, 0);
  put(n);
  for (i = 1; i < 4; ++i)
    for (k = 0; k < 3; ++k) {
      IDirect3DDevice2_SetRenderState(dev, 35, i);
      IDirect3DDevice2_SetRenderState(dev, 36, bits(ends[k][0]));
      IDirect3DDevice2_SetRenderState(dev, 37, bits(ends[k][1]));
      IDirect3DDevice2_SetRenderState(dev, 38, bits(ends[k][2]));
      wsprintfA(tag, "table %d, numbers %d", i, k);
      column(tag);
    }
  IDirect3DDevice2_SetRenderState(dev, 35, 0);
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
  take(n);
}
#ifndef REST_PART
int WINAPI WinMain(HINSTANCE x, HINSTANCE y, LPSTR z, int w) {
  HRESULT hr;
  (void)x; (void)y; (void)z; (void)w;
  guard_start("C:\\REST.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# alone"); TRY("alone", alone());
    line("# tables"); TRY("tables", tables());
    line("# sorts"); TRY("sorts", sorts());
  }
  line("done");
  ExitProcess(0);
}
#endif
