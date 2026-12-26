/* Which line of a picture Retained Mode draws at the top: of one that
   LoadTexture reads, and of one that the program gives CreateTexture. */
#define PARTS
#include "user.c"

/* A bitmap whose quarters are red, green, blue and white: the first two
   stand in the file's first lines, which are the picture's lower ones. The
   other pixels of its first line count up from 0. */
static void quarters(const char *name, int size, int bits) {
  static const BYTE rgb[4][3] = {{255, 0, 0}, {0, 255, 0}, {0, 0, 255}, {255, 255, 255}};
  FILE *f = fopen(name, "wb");
  int colors = bits > 8 ? 0 : 1 << bits, row = (size * bits + 31) / 32 * 4, x, y, n;
  fputs("BM", f);
  put32(f, 54 + 4 * colors + row * size); put32(f, 0); put32(f, 54 + 4 * colors);
  put32(f, 40); put32(f, size); put32(f, size); put16(f, 1); put16(f, bits);
  put32(f, 0); put32(f, row * size); put32(f, 0); put32(f, 0); put32(f, 0); put32(f, 0);
  for (x = 0; x < colors; ++x) {
    const BYTE *c = rgb[x & 3];
    fputc(c[2], f); fputc(c[1], f); fputc(c[0], f); fputc(0, f);
  }
  for (y = 0; y < size; ++y) {
    n = 0;
    for (x = 0; x < size; ++x) {
      int q = (x >= size / 2) + 2 * (y >= size / 2);
      if (bits == 8) { fputc(q, f); ++n; }
      else if (bits == 4) { if (x & 1) { fputc(q * 17, f); ++n; } }
      else { fputc(rgb[q][2], f); fputc(rgb[q][1], f); fputc(rgb[q][0], f); n += 3; if (bits == 32) { fputc(0, f); ++n; } }
    }
    for (; n < row; ++n) fputc(0, f);
  }
  fclose(f);
}
static IDirect3DRMTexture *read_quarters(int size, int bits) {
  char tag[40];
  quarters("C:\\PRB\\ROWS.PIC", size, bits);
  sprintf(tag, "quarters of %d, %d bit", size, bits);
  return load(tag, "C:\\PRB\\ROWS.PIC");
}
/* Which line of a picture is drawn at the top: on a mesh whose corner at the
   top left has the coordinates 0, 0. The texture comes from a file and then
   from an image that the program makes of the same bytes. */
static void upright(int size, int bits) {
  IDirect3DRMMesh *m;
  IDirect3DRMTexture *copy = NULL, *t = read_quarters(size, bits);
  D3DRMIMAGE own;
  if (!t) return;
  m = square(3, 10, 0);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 1, 1, 1);
  LOG("  set=%08lx", IDirect3DRMMesh_SetGroupTexture(m, 0, t));
  put(m);
  frame("  mesh");
  own = *IDirect3DRMTexture_GetImage(t);
  LOG("  CreateTexture=%08lx", IDirect3DRM_CreateTexture(first, &own, &copy));
  if (copy) {
    IDirect3DRMMesh_SetGroupTexture(m, 0, copy);
    frame("  its image");
    IDirect3DRMMesh_SetGroupTexture(m, 0, NULL);
    IDirect3DRMTexture_Release(copy);
  }
  take(m);
  IDirect3DRMTexture_Release(t);
}
/* The same on a face, which gets its texture and its coordinates before the
   builder has it, or after that. */
static void on_face(int size, int bits, int late) {
  static const float at[4][2] = {{-3, 3}, {3, 3}, {3, -3}, {-3, -3}};
  IDirect3DRMTexture *t = read_quarters(size, bits);
  IDirect3DRMMeshBuilder *b = NULL;
  IDirect3DRMMesh *m = NULL;
  IDirect3DRMFace *face = NULL;
  int i;
  if (!t) return;
  LOG("  CreateMeshBuilder=%08lx", IDirect3DRM_CreateMeshBuilder(first, &b));
  LOG("  CreateFace=%08lx", IDirect3DRM_CreateFace(first, &face));
  for (i = 0; i < 4; ++i) IDirect3DRMFace_AddVertex(face, at[i][0], at[i][1], 10);
  if (late) LOG("  AddFace=%08lx", IDirect3DRMMeshBuilder_AddFace(b, face));
  LOG("  SetTexture=%08lx", IDirect3DRMFace_SetTexture(face, t));
  for (i = 0; i < 4; ++i)
    LOG("  SetTextureCoordinates=%08lx", IDirect3DRMFace_SetTextureCoordinates(face, i, i == 1 || i == 2, i >= 2));
  if (!late) LOG("  AddFace=%08lx", IDirect3DRMMeshBuilder_AddFace(b, face));
  IDirect3DRMFrame2_AddVisual(scene, (void *)b);
  frame(late ? "  face, late" : "  face");
  IDirect3DRMFrame2_DeleteVisual(scene, (void *)b);
  LOG("  CreateMesh=%08lx", IDirect3DRMMeshBuilder_CreateMesh(b, &m));
  put(m);
  frame("  its mesh");
  take(m);
  IDirect3DRMFace_Release(face);
  IDirect3DRMMeshBuilder_Release(b);
  IDirect3DRMTexture_Release(t);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  static const struct { int size, bits; } kinds[] = {
      {2, 24}, {4, 24}, {16, 24}, {256, 24}, {16, 32}, {16, 4}, {4, 8}, {16, 8}, {256, 8}};
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  int i;
  guard_start("C:\\UPRIGHT.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    CreateDirectoryA("C:\\PRB", NULL);
    TRY("setup", setup());
    light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
    for (i = 0; i < (int)(sizeof kinds / sizeof *kinds); ++i) TRY("upright", upright(kinds[i].size, kinds[i].bits));
    TRY("on_face", on_face(16, 24, 0));
    TRY("on_face", on_face(256, 8, 0));
    TRY("on_face", on_face(256, 8, 1));
  }
  line("done");
  ExitProcess(0);
}
