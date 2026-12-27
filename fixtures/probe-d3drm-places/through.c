/* The order in which Retained Mode on Windows 98 SE draws groups that
   show what is behind them, by the device's render mode, on top of
   places.c. */
#define PLACES_PART
#include "places.c"

#define HALF_BLUE 0x800000ff
#define HALF_GREEN 0x8000ff00
#define RED 0xffff0000
static void left(void) {
  static const DWORD which[] = {7, 14, 19, 20, 23, 27, 41};
  char text[120] = " states";
  DWORD v;
  int i;
  for (i = 0; i < 7; ++i) {
    v = 0x7777;
    IDirect3DDevice2_GetRenderState(dev, which[i], &v);
    wsprintfA(text + lstrlenA(text), " %lu=%lx", which[i], v);
  }
  line("%s", text);
}
static IDirect3DRMMesh *of(float h, float z, DWORD color) {
  IDirect3DRMMesh *m = square(h, z, 0);
  IDirect3DRMMesh_SetGroupColor(m, 0, color);
  return m;
}
/* A mesh of two groups: the second square's as another group of the first. */
static void join(IDirect3DRMMesh *m, float h, float z, DWORD color) {
  static unsigned faces[] = {0, 1, 2, 0, 2, 3};
  IDirect3DRMMesh *n = square(h, z, 0);
  D3DRMVERTEX v[4];
  D3DRMGROUPINDEX id = -1;
  IDirect3DRMMesh_GetVertices(n, 0, 0, 4, v);
  IDirect3DRMMesh_AddGroup(m, 4, 2, 3, faces, &id);
  IDirect3DRMMesh_SetVertices(m, id, 0, 4, v);
  IDirect3DRMMesh_SetGroupColor(m, id, color);
  IDirect3DRMMesh_Release(n);
}
/* Squares in the order in which they are added, the first nearest. */
static void orders(int mode) {
  static const struct { const char *name; DWORD near_one, middle, far_one; } row[] = {
      {"through, solid", HALF_BLUE, 0, RED},
      {"through, through", HALF_BLUE, 0, HALF_GREEN},
      {"through, through, solid", HALF_BLUE, HALF_GREEN, RED},
      {"through, solid, through", HALF_BLUE, RED, HALF_GREEN},
      {"clear, solid", 0x000000ff, 0, RED}};
  char tag[80];
  int i, how, back_first;
  for (i = 0; i < 5; ++i)
    for (how = 0; how < 3; ++how)
      for (back_first = 0; back_first < 2; ++back_first) {
        /* One frame, a frame each, or one mesh. */
        static const char *const hows[] = {"a frame", "frames", "a mesh"};
        DWORD color[3];
        float at[3] = {10, 15, 20}, size[3] = {2, 3, 8};
        IDirect3DRMMesh *m[3] = {0};
        IDirect3DRMFrame2 *f[3] = {0};
        int k, n = 0;
        color[0] = row[i].near_one; color[1] = row[i].middle; color[2] = row[i].far_one;
        for (k = 0; k < 3; ++k) {
          int j = back_first ? 2 - k : k;
          if (!color[j]) continue;
          if (how == 2 && n) { join(m[0], size[j], at[j], color[j]); continue; }
          m[n] = of(size[j], at[j], color[j]);
          if (how == 1) {
            IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)body, &f[n]);
            place(f[n], 0, 0, 0, 1, 0);
            IDirect3DRMFrame2_AddVisual(f[n], (IDirect3DRMVisual *)m[n]);
          } else IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)m[n]);
          ++n;
        }
        wsprintfA(tag, "mode %d, %s, %s%s", mode, row[i].name, hows[how], back_first ? ", the far one first" : "");
        frame(tag);
        left();
        for (k = 0; k < n; ++k) {
          if (f[k]) {
            IDirect3DRMFrame2_DeleteVisual(f[k], (IDirect3DRMVisual *)m[k]);
            IDirect3DRMFrame_DeleteChild((IDirect3DRMFrame *)body, (IDirect3DRMFrame *)f[k]);
            IDirect3DRMFrame2_Release(f[k]);
          } else IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m[k]);
          IDirect3DRMMesh_Release(m[k]);
        }
      }
}
/* The sort and depth modes of the frame, with a solid square behind. */
static void frames_modes(int mode) {
  IDirect3DRMMesh *m = of(2, 10, HALF_BLUE), *k = of(3, 15, HALF_GREEN), *n = of(8, 20, RED);
  IDirect3DRMFrame3 *f = third(body);
  char tag[80];
  int z, sort;
  put(m); put(k); put(n);
  for (z = 0; z < 3; ++z)
    for (sort = 0; sort < 4; ++sort) {
      IDirect3DRMFrame3_SetZbufferMode(f, z);
      IDirect3DRMFrame3_SetSortMode(f, sort);
      wsprintfA(tag, "mode %d, z %d sort %d", mode, z, sort);
      frame(tag);
    }
  left();
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
  IDirect3DRMFrame3_SetSortMode(f, 0);
  IDirect3DRMFrame3_Release(f);
  take(m); take(k); take(n);
}
/* Black taken out of a texture, whose rest is a color with an alpha. */
static void keyed(int mode) {
  static BYTE pixels[64];
  static D3DRMPALETTEENTRY colors[256];
  static D3DRMIMAGE i;
  IDirect3DRMMesh *m = of(2, 10, 0x80ffffff), *n = of(8, 20, RED);
  IDirect3DRMTexture3 *t = NULL;
  char tag[80];
  int k;
  for (k = 0; k < 64; ++k) pixels[k] = (k & 7) >= 4;
  colors[1].red = colors[1].green = colors[1].blue = 255;
  i.width = i.height = i.bytes_per_line = 8;
  i.aspectx = i.aspecty = 1; i.depth = 8; i.buffer1 = pixels;
  i.red_mask = i.green_mask = i.blue_mask = i.alpha_mask = 0xfc;
  i.palette_size = 256; i.palette = colors;
  IDirect3DRM3_CreateTexture(rm3, &i, &t);
  IDirect3DRMTexture3_SetDecalTransparency(t, TRUE);
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
  put(m); put(n);
  wsprintfA(tag, "mode %d, keyed", mode);
  frame(tag);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  frame(" solid");
  left();
  take(m); take(n);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  static const DWORD mode[] = {0, 1, 2, 4, 5, 8, 16, 32};
  HRESULT hr;
  int i;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\THROUGH.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    setup();
    light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
    place(body, 0, 0, 0, 1, 0);
    for (i = 0; i < 8; ++i) {
      line("# mode %lu=%08lx", mode[i], IDirect3DRMDevice2_SetRenderMode(rdev, mode[i]));
      TRY("orders", orders(mode[i]));
      TRY("modes", frames_modes(mode[i]));
      TRY("keyed", keyed(mode[i]));
    }
  }
  line("done");
  ExitProcess(0);
}
