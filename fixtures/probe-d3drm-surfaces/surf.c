/* Retained Mode textures made from a DirectDraw surface on Windows 98 SE:
   what CreateTextureFromSurface holds and takes, and when the surface's
   pixels and palette show. On top of probe-d3drm-render's render.c. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain

static IDirect3DRMMesh *sq;
static PALETTEENTRY some[256];

static ULONG refs(void *o) {
  IUnknown_AddRef((IUnknown *)o);
  return IUnknown_Release((IUnknown *)o);
}
/* A surface of this size, bits a pixel and caps. */
static IDirectDrawSurface *surface(int w, int h, int bits, DWORD caps) {
  DDSURFACEDESC s;
  IDirectDrawSurface *o = NULL;
  HRESULT hr;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
  s.dwWidth = w; s.dwHeight = h;
  s.ddsCaps.dwCaps = caps;
  s.ddpfPixelFormat.dwSize = sizeof s.ddpfPixelFormat;
  s.ddpfPixelFormat.dwFlags = DDPF_RGB | (bits == 8 ? DDPF_PALETTEINDEXED8 : 0);
  s.ddpfPixelFormat.dwRGBBitCount = bits;
  if (bits == 16) {
    s.ddpfPixelFormat.dwRBitMask = 0xf800; s.ddpfPixelFormat.dwGBitMask = 0x7e0; s.ddpfPixelFormat.dwBBitMask = 0x1f;
  } else if (bits == 32) {
    s.ddpfPixelFormat.dwRBitMask = 0xff0000; s.ddpfPixelFormat.dwGBitMask = 0xff00; s.ddpfPixelFormat.dwBBitMask = 0xff;
  }
  hr = IDirectDraw_CreateSurface(dd, &s, &o, NULL);
  if (hr) line("surface %dx%dx%d caps %lx=%08lx", w, h, bits, caps, hr);
  return o;
}
/* Quarters: a b / c d, as palette indexes, or as the colors of those. */
static void fill(IDirectDrawSurface *o, int a, int b, int c, int d) {
  static const DWORD c32[] = {0, 0xff0000, 0xff00, 0xff, 0xffffff};
  static const WORD c16[] = {0, 0xf800, 0x7e0, 0x1f, 0xffff};
  DDSURFACEDESC s;
  HRESULT hr;
  int x, y, bits;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  hr = IDirectDrawSurface_Lock(o, NULL, &s, DDLOCK_WAIT, NULL);
  if (hr) { line("fill lock=%08lx", hr); return; }
  bits = s.ddpfPixelFormat.dwRGBBitCount;
  for (y = 0; y < (int)s.dwHeight; ++y)
    for (x = 0; x < (int)s.dwWidth; ++x) {
      int v = 2 * y < (int)s.dwHeight ? 2 * x < (int)s.dwWidth ? a : b : 2 * x < (int)s.dwWidth ? c : d;
      char *row = (char *)s.lpSurface + y * s.lPitch;
      if (bits == 8) row[x] = v;
      else if (bits == 16) ((WORD *)row)[x] = c16[v];
      else ((DWORD *)row)[x] = c32[v];
    }
  IDirectDrawSurface_Unlock(o, NULL);
}
static IDirectDrawPalette *colors(IDirectDrawSurface *o) {
  IDirectDrawPalette *p = NULL;
  HRESULT hr;
  memset(some, 0, sizeof some);
  some[1].peRed = 255; some[2].peGreen = 255; some[3].peBlue = 255;
  some[4].peRed = some[4].peGreen = some[4].peBlue = 255;
  hr = IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT | DDPCAPS_ALLOW256, some, &p, NULL);
  if (hr) line("palette=%08lx", hr);
  hr = IDirectDrawSurface_SetPalette(o, p);
  if (hr) line("set palette=%08lx", hr);
  return p;
}
static void use(void *t) { LOG("use=%08lx", IDirect3DRMMesh_SetGroupTexture(sq, 0, (IDirect3DRMTexture *)t)); }
static void image_of(void *o) {
  D3DRMIMAGE *i = IDirect3DRMTexture_GetImage((IDirect3DRMTexture *)o);
  if (!i) { line("no image"); return; }
  line("image %dx%d aspect %d %d depth=%d rgb=%d pitch=%d masks %x %x %x %x colors=%d buffers %d %d palette=%d",
       i->width, i->height, i->aspectx, i->aspecty, i->depth, i->rgb, i->bytes_per_line, i->red_mask, i->green_mask,
       i->blue_mask, i->alpha_mask, i->palette_size, !!i->buffer1, !!i->buffer2, !!i->palette);
}
static void game(void) {
  IDirectDrawSurface *o = surface(8, 8, 8, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY);
  IDirectDrawPalette *p = colors(o);
  IDirect3DRMTexture2 *t = NULL, *again = NULL;
  DWORD rooted;
  int i;
  fill(o, 1, 2, 3, 4);
  rooted = refs(rm);
  line("before surface=%lu palette=%lu", refs(o), refs(p));
  LOG("create=%08lx", IDirect3DRM2_CreateTextureFromSurface(rm, o, &t));
  if (!t) return;
  line("after surface=%lu palette=%lu texture=%lu root=%ld", refs(o), refs(p), refs(t), (long)(refs(rm) - rooted));
  image_of(t);
  LOG("colors=%lu shades=%lu scale=%ld app=%lx", t->lpVtbl->GetColors(t), t->lpVtbl->GetShades(t),
      t->lpVtbl->GetDecalScale(t), t->lpVtbl->GetAppData(t));
  LOG("again=%08lx", IDirect3DRM2_CreateTextureFromSurface(rm, o, &again));
  line("same=%d surface=%lu first=%lu", again == t, refs(o), refs(t));
  if (again) LOG("drop again=%lu", again->lpVtbl->Release(again));
  use(t);
  line("used texture=%lu surface=%lu", refs(t), refs(o));
  frame("indexed");
  line("drawn texture=%lu surface=%lu palette=%lu", refs(t), refs(o), refs(p));
  fill(o, 4, 3, 2, 1);
  frame("pixels rewritten");
  LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, FALSE));
  frame("pixels changed");
  some[1].peRed = 0; some[1].peGreen = some[1].peBlue = 255;
  LOG("entries=%08lx", IDirectDrawPalette_SetEntries(p, 0, 0, 256, some));
  frame("palette rewritten");
  LOG("changed=%08lx", t->lpVtbl->Changed(t, FALSE, TRUE));
  frame("palette changed");
  LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, TRUE));
  frame("both changed");
  frame("both changed, next frame");
  for (i = 1; i < 3; ++i) {
    char tag[40];
    IDirect3DRMDevice2_SetTextureQuality(rdev, i);
    wsprintfA(tag, "quality %d", i);
    frame(tag);
  }
  fill(o, 1, 1, 4, 4);
  LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, FALSE));
  frame("quality 2, pixels changed");
  IDirect3DRMDevice2_SetTextureQuality(rdev, 0);
  frame("quality 0 again");
  fill(o, 0, 0, 1, 4);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 1, 0, 1);
  LOG("transparent=%08lx", t->lpVtbl->SetDecalTransparency(t, TRUE));
  LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, FALSE));
  frame("black transparent");
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  /* The program gives its own references up while the texture is used. */
  line("own surface=%lu", IDirectDrawSurface_Release(o));
  line("own palette=%lu", IDirectDrawPalette_Release(p));
  frame("surface given up");
  LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, FALSE));
  frame("surface given up, changed");
  use(NULL);
  LOG("texture left=%lu", t->lpVtbl->Release(t));
}
static void ends(void) {
  /* Who keeps the surface once the texture goes. */
  IDirectDrawSurface *o = surface(8, 8, 8, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY);
  IDirectDrawPalette *p = colors(o);
  IDirect3DRMTexture2 *t = NULL;
  fill(o, 1, 2, 3, 4);
  LOG("create=%08lx", IDirect3DRM2_CreateTextureFromSurface(rm, o, &t));
  if (!t) return;
  use(t);
  frame("second");
  use(NULL);
  LOG("texture left=%lu", t->lpVtbl->Release(t));
  line("at the end surface=%lu palette=%lu", refs(o), refs(p));
  IDirectDrawSurface_Release(o);
  IDirectDrawPalette_Release(p);
}
static void kinds(void) {
  static const struct { int w, h, bits; DWORD caps; const char *what; } k[] = {
    {8, 8, 16, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY, "16 bits"},
    {8, 8, 32, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY, "32 bits"},
    {8, 8, 16, DDSCAPS_TEXTURE | DDSCAPS_VIDEOMEMORY, "16 bits on the card"},
    {8, 8, 8, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, "8 bits, plain"},
    {8, 8, 16, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, "16 bits, plain"},
    {6, 6, 8, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY, "6 by 6"},
    {64, 8, 8, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY, "64 by 8"},
    {512, 512, 8, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY, "512 by 512"},
  };
  unsigned i;
  for (i = 0; i < sizeof k / sizeof *k; ++i) {
    IDirectDrawSurface *o = surface(k[i].w, k[i].h, k[i].bits, k[i].caps);
    IDirectDrawPalette *p = NULL;
    IDirect3DRMTexture2 *t = NULL;
    HRESULT hr;
    if (!o) continue;
    if (k[i].bits == 8) p = colors(o);
    fill(o, 1, 2, 3, 4);
    hr = IDirect3DRM2_CreateTextureFromSurface(rm, o, &t);
    line("%s=%08lx surface=%lu", k[i].what, hr, refs(o));
    if (t) {
      image_of(t);
      use(t);
      frame(k[i].what);
      use(NULL);
      t->lpVtbl->Release(t);
    }
    line("then surface=%lu", refs(o));
    IDirectDrawSurface_Release(o);
    if (p) IDirectDrawPalette_Release(p);
  }
}
static void odd(void) {
  IDirectDrawSurface *o = surface(8, 8, 8, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY);
  IDirectDrawPalette *p;
  IDirect3DRMTexture2 *t = (void *)1;
  HRESULT hr = IDirect3DRM2_CreateTextureFromSurface(rm, NULL, &t);
  line("no surface=%08lx out=%d", hr, t == NULL);
  TRY("no output", line("no output=%08lx", IDirect3DRM2_CreateTextureFromSurface(rm, o, NULL)));
  line("surface=%lu", refs(o));
  fill(o, 1, 2, 3, 4);
  t = NULL;
  hr = IDirect3DRM2_CreateTextureFromSurface(rm, o, &t);
  line("no palette=%08lx", hr);
  if (!t) return;
  use(t);
  frame("no palette");
  p = colors(o);
  frame("palette set later");
  LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, TRUE));
  frame("palette set later, changed");
  /* Held by a lock while it is drawn. */
  {
    DDSURFACEDESC s;
    memset(&s, 0, sizeof s);
    s.dwSize = sizeof s;
    fill(o, 4, 4, 4, 4);
    LOG("changed=%08lx", t->lpVtbl->Changed(t, TRUE, FALSE));
    hr = IDirectDrawSurface_Lock(o, NULL, &s, DDLOCK_WAIT, NULL);
    line("lock=%08lx", hr);
    frame("changed under a lock");
    IDirectDrawSurface_Unlock(o, NULL);
    frame("after the lock");
  }
  /* InitFromSurface on one that is made already. */
  LOG("init=%08lx", t->lpVtbl->InitFromSurface(t, o));
  use(NULL);
  t->lpVtbl->Release(t);
  IDirectDrawSurface_Release(o);
  IDirectDrawPalette_Release(p);
}
static void third(void) {
  IDirectDrawSurface *o = surface(8, 8, 16, DDSCAPS_TEXTURE | DDSCAPS_SYSTEMMEMORY), *g = NULL;
  IDirect3DRM *one = NULL;
  IDirect3DRM3 *three = NULL;
  IDirect3DRMTexture *t1 = NULL;
  IDirect3DRMTexture3 *t3 = NULL, *q3 = NULL;
  HRESULT hr;
  fill(o, 1, 2, 3, 4);
  IDirect3DRM2_QueryInterface(rm, &IID_IDirect3DRM, (void **)&one);
  hr = IDirect3DRM_CreateTextureFromSurface(one, o, &t1);
  line("first root=%08lx", hr);
  if (t1) {
    IDirect3DRMTexture_QueryInterface(t1, &IID_IDirect3DRMTexture3, (void **)&q3);
    if (q3) {
      hr = q3->lpVtbl->GetSurface(q3, 0, &g);
      line("GetSurface=%08lx same=%d", hr, g == o);
      if (g) IDirectDrawSurface_Release(g);
      q3->lpVtbl->Release(q3);
    }
    IDirect3DRMTexture_Release(t1);
  }
  IDirect3DRM2_QueryInterface(rm, &IID_IDirect3DRM3, (void **)&three);
  if (three) {
    hr = three->lpVtbl->CreateTextureFromSurface(three, o, &t3);
    q3 = NULL;
    if (t3) t3->lpVtbl->QueryInterface(t3, &IID_IDirect3DRMTexture3, (void **)&q3);
    line("third root=%08lx third interface=%d", hr, q3 == t3);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  IDirect3DRM *first = NULL;
  HRESULT hr;
  guard_start("C:\\SURF.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
    sq = square(3, 10, 0);
    IDirect3DRMMesh_SetGroupColor(sq, 0, 0xffffffff);
    put(sq);
    TRY("game", game());
    TRY("ends", ends());
    TRY("kinds", kinds());
    TRY("odd", odd());
    TRY("third", third());
  }
  line("done");
  ExitProcess(0);
}
