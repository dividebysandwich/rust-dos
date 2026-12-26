/* The order in which Retained Mode on Windows 98 SE draws on a device
   whose target has no depth buffer, on top of places.c. */
#define PLACES_PART
#include "places.c"

#define NEAR_RED 0xffff0000
#define GREEN 0xff00ff00
#define BLUE 0xff0000ff
/* The points of the frame in 565 words. */
static void look(const char *tag, const int (*at)[2], int n) {
  DDSURFACEDESC s;
  HRESULT hr = IDirect3DRMViewport_Clear(view);
  int i;
  if (!hr) hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (hr) line("render=%08lx", hr);
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  while (IDirectDrawSurface_GetBltStatus(back, DDGBS_ISBLTDONE) == DDERR_WASSTILLDRAWING) {}
  Sleep(100);
  hr = IDirectDrawSurface_Lock(back, NULL, &s, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
  if (hr) { line("%s lock=%08lx", tag, hr); return; }
  fprintf(out, "%s", tag);
  for (i = 0; i < n; ++i)
    fprintf(out, " %04x", *(unsigned short *)((char *)s.lpSurface + at[i][1] * s.lPitch + at[i][0] * 2));
  fputc('\n', out);
  IDirectDrawSurface_Unlock(back, NULL);
  out_flush();
}
/* The corners of a wall whose top is at one depth and its foot at another.
   A size of .5 fills the view's width. */
static void wall(D3DRMVERTEX *v, float size, float top_z, float foot_z, DWORD color) {
  int i;
  for (i = 0; i < 4; ++i) {
    float z = i < 2 ? top_z : foot_z;
    memset(&v[i], 0, sizeof v[i]);
    v[i].position.x = (i == 1 || i == 2 ? size : -size) * z;
    v[i].position.y = (i < 2 ? size : -size) * z;
    v[i].position.z = z;
    v[i].normal.z = -1;
    v[i].color = color;
  }
}
static unsigned both[] = {0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10, 8, 10, 11};
static unsigned square_face[] = {0, 1, 2, 3};
static void group_of(IDirect3DRMMesh *m, D3DRMVERTEX *v, int walls, int quad) {
  D3DRMGROUPINDEX id = -1;
  HRESULT hr = quad ? IDirect3DRMMesh_AddGroup(m, 4, 1, 4, square_face, &id) : IDirect3DRMMesh_AddGroup(m, 4 * walls, 2 * walls, 3, both, &id);
  if (!hr) hr = IDirect3DRMMesh_SetVertices(m, id, 0, 4 * walls, v);
  if (!hr) hr = IDirect3DRMMesh_SetGroupQuality(m, id, D3DRMRENDER_UNLITFLAT);
  if (hr) line("group=%08lx", hr);
}
static IDirect3DRMMesh *mesh_of(D3DRMVERTEX *v, int walls, int quad) {
  IDirect3DRMMesh *m = NULL;
  IDirect3DRM2_CreateMesh(rm, &m);
  if (walls) group_of(m, v, walls, quad);
  return m;
}
/* Three walls, each in front of the next: which one shows where all
   three are, where the last two are, and where only the last is. */
static void walls_of(int sort, int z) {
  static const int at[][2] = {{320, 240}, {450, 240}, {600, 240}};
  static const char *const hows[] = {"a frame", "frames", "groups", "faces", "frames apart"};
  static const int orders[][3] = {{0, 1, 2}, {2, 1, 0}, {1, 0, 2}};
  D3DRMVERTEX v[12];
  char tag[90];
  int how, o, k;
  for (how = 0; how < 5; ++how)
    for (o = 0; o < 3; ++o) {
      IDirect3DRMMesh *m[3] = {0};
      IDirect3DRMFrame2 *f[3] = {0};
      for (k = 0; k < 3; ++k) {
        int j = orders[o][k];
        wall(v + 4 * k, j == 2 ? .6f : .15f + .1f * j, 10.f + 5 * j, 10.f + 5 * j, j == 0 ? NEAR_RED : j == 1 ? GREEN : BLUE);
      }
      /* Each wall in the origin of a frame at its depth. */
      if (how == 4) for (k = 0; k < 12; ++k) v[k].position.z = 0;
      if (how < 2 || how == 4)
        for (k = 0; k < 3; ++k) m[k] = mesh_of(v + 4 * k, 1, 0);
      else if (how == 2) {
        m[0] = mesh_of(v, 0, 0);
        for (k = 0; k < 3; ++k) group_of(m[0], v + 4 * k, 1, 0);
      } else m[0] = mesh_of(v, 3, 0);
      for (k = 0; k < 3 && m[k]; ++k)
        if (how == 1 || how == 4) {
          IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)body, &f[k]);
          if (how == 4) place(f[k], 0, 0, 10.f + 5 * orders[o][k], 1, 0);
          IDirect3DRMFrame2_AddVisual(f[k], (IDirect3DRMVisual *)m[k]);
        } else IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)m[k]);
      wsprintfA(tag, "sort %d z %d, %s, %d%d%d", sort, z, hows[how], orders[o][0], orders[o][1], orders[o][2]);
      look(tag, at, 3);
      for (k = 0; k < 3 && m[k]; ++k) {
        if (f[k]) {
          IDirect3DRMFrame2_DeleteVisual(f[k], (IDirect3DRMVisual *)m[k]);
          IDirect3DRMFrame_DeleteChild((IDirect3DRMFrame *)body, (IDirect3DRMFrame *)f[k]);
          IDirect3DRMFrame2_Release(f[k]);
        } else IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m[k]);
        IDirect3DRMMesh_Release(m[k]);
      }
    }
}
/* A wall from 10 to 30 deep against an upright one at each depth, in its
   upper right and lower left triangles. */
static void leaning(int sort) {
  static const int at[][2] = {{390, 190}, {250, 290}};
  D3DRMVERTEX v[8];
  char tag[90];
  int kind, first, z;
  for (kind = 0; kind < 3; ++kind)
    for (first = 0; first < 2; ++first)
      for (z = 8; z <= 32; z += 2) {
        /* Meshes of triangles, meshes of a face with four corners, or
           both in one group. */
        static const char *const kinds[] = {"triangles", "a square", "one group"};
        IDirect3DRMMesh *m, *n = NULL;
        wall(v + 4 * first, .3f, 10, 30, NEAR_RED);
        wall(v + 4 * !first, .5f, z, z, GREEN);
        m = mesh_of(v, kind == 2 ? 2 : 1, kind == 1);
        if (kind != 2) n = mesh_of(v + 4, 1, kind == 1);
        IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)m);
        if (n) IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)n);
        wsprintfA(tag, "sort %d, %s, leaning %s, other at %d", sort, kinds[kind], first ? "last" : "first", z);
        look(tag, at, 2);
        IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
        IDirect3DRMMesh_Release(m);
        if (n) { IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)n); IDirect3DRMMesh_Release(n); }
      }
}
/* A mesh with a near and a far wall, and one with a wall between. */
static void between(int sort) {
  static const int at[][2] = {{320, 240}, {450, 240}, {600, 240}};
  D3DRMVERTEX v[8], w[4];
  char tag[90];
  int o;
  for (o = 0; o < 4; ++o) {
    IDirect3DRMMesh *m, *n;
    wall(v + 4 * (o & 1), .15f, 10, 10, NEAR_RED);
    wall(v + 4 * !(o & 1), .6f, 20, 20, BLUE);
    wall(w, .25f, 15, 15, GREEN);
    m = mesh_of(v, 2, 0); n = mesh_of(w, 1, 0);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)(o & 2 ? n : m));
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)(o & 2 ? m : n));
    wsprintfA(tag, "sort %d, between, %d", sort, o);
    look(tag, at, 3);
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)n);
    IDirect3DRMMesh_Release(m); IDirect3DRMMesh_Release(n);
  }
}
static void set_modes(int sort, int z) {
  IDirect3DRMFrame3 *f = third(body), *s = third(scene);
  IDirect3DRMFrame3_SetSortMode(f, sort); IDirect3DRMFrame3_SetSortMode(s, sort);
  IDirect3DRMFrame3_SetZbufferMode(f, z); IDirect3DRMFrame3_SetZbufferMode(s, z);
  IDirect3DRMFrame3_Release(f); IDirect3DRMFrame3_Release(s);
}
static HRESULT target(const GUID *kind, DWORD memory) {
  static DDSURFACEDESC s;
  HRESULT hr;
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
  s.dwWidth = 640; s.dwHeight = 480;
  s.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | memory;
  hr = IDirectDraw_CreateSurface(dd, &s, &back, NULL);
  if (!hr) hr = IDirect3D2_CreateDevice(d3d, kind, back, &dev);
  return hr;
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  int i, sort, z;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\NODEPTH.TXT");
  if (roots()) return 1;
  line("screen=%08lx", screen());
  for (i = 0; i < 3; ++i) {
    /* The last has a depth buffer. */
    static const char *const names[] = {"software", "hardware", "software with depth"};
    hr = target(i == 1 ? &IID_IDirect3DHALDevice : &IID_IDirect3DRGBDevice, i == 1 ? DDSCAPS_VIDEOMEMORY : DDSCAPS_SYSTEMMEMORY);
    if (i == 2) {
      static DDSURFACEDESC s;
      IDirectDrawSurface *depth;
      s.dwSize = sizeof s;
      s.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_ZBUFFERBITDEPTH;
      s.dwWidth = 640; s.dwHeight = 480; s.dwZBufferBitDepth = 16;
      s.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | DDSCAPS_SYSTEMMEMORY;
      hr = IDirectDraw_CreateSurface(dd, &s, &depth, NULL);
      if (!hr) hr = IDirectDrawSurface_AddAttachedSurface(back, depth);
      if (!hr) hr = IDirect3D2_CreateDevice(d3d, &IID_IDirect3DRGBDevice, back, &dev);
    }
    line("# %s=%08lx", names[i], hr);
    if (hr) continue;
    setup();
    place(body, 0, 0, 0, 1, 0);
    states("states before");
    for (sort = 0; sort < 4; ++sort)
      for (z = 0; z < (sort ? 1 : 3); ++z) {
        set_modes(sort, z);
        TRY("walls", walls_of(sort, z));
        if (!z) TRY("between", between(sort));
      }
    for (sort = 0; sort < 4 && i < 2; ++sort) {
      set_modes(sort, 0);
      TRY("leaning", leaning(sort));
    }
    states("states after");
  }
  line("done");
  ExitProcess(0);
}
