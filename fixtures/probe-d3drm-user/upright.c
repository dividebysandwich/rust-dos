/* Which line of a picture Retained Mode draws at the top: of one that
   LoadTexture reads, and of one that the program gives CreateTexture. */
#define PARTS
#include "user.c"

/* A bitmap whose quarters are red, green, blue and white: the first two
   stand in the file's first lines, which are the picture's lower ones. The
   other pixels of its first line count up from 0. */
static int no_size, dots, more, many;
static const char *file = "C:\\PRB\\ROWS.PIC";
static void quarters(const char *name, int size, int bits) {
  static const BYTE rgb[4][3] = {{255, 0, 0}, {0, 255, 0}, {0, 0, 255}, {255, 255, 255}};
  FILE *f = fopen(name, "wb");
  int colors = bits > 8 ? 0 : 1 << bits, row = (size * bits + 31) / 32 * 4, x, y, n;
  fputs("BM", f);
  put32(f, 54 + 4 * colors + row * size); put32(f, 0); put32(f, 54 + 4 * colors);
  put32(f, 40); put32(f, size); put32(f, size); put16(f, 1); put16(f, bits);
  put32(f, 0); put32(f, no_size ? 0 : row * size); put32(f, dots); put32(f, dots); put32(f, 0); put32(f, 0);
  /* With `many`, a quarter's pixels have up to 32 shades of its color. */
  for (x = 0; x < colors; ++x) {
    const BYTE *c = rgb[x & 3];
    int less = many ? x >> 2 & 31 : 0;
    for (n = 2; n >= 0; --n) fputc(c[n] ? c[n] - less : 0, f);
    fputc(0, f);
  }
  for (y = 0; y < size; ++y) {
    n = 0;
    for (x = 0; x < size; ++x) {
      int q = (x >= size / 2) + 2 * (y >= size / 2);
      int less = many ? (x * 7 + y * 3) & 31 : 0, i;
      if (bits == 8) { fputc(q + 4 * less, f); ++n; }
      else if (bits == 4) { if (x & 1) { fputc(q * 17, f); ++n; } }
      else { for (i = 2; i >= 0; --i) fputc(rgb[q][i] ? rgb[q][i] - less : 0, f); n += 3; if (bits == 32) { fputc(0, f); ++n; } }
    }
    for (; n < row; ++n) fputc(0, f);
  }
  for (n = 0; n < more; ++n) fputc(0, f);
  fclose(f);
}
/* With IDirect3DRM, IDirect3DRM2 or IDirect3DRM3. */
static int version = 1;
static IDirect3DRMTexture *load_as(const char *tag, const char *name) {
  IDirect3DRMTexture *t = NULL;
  IDirect3DRM3 *third = NULL;
  HRESULT hr;
  if (version == 1) return load(tag, name);
  if (version == 2) hr = IDirect3DRM2_LoadTexture(rm, name, (IDirect3DRMTexture2 **)&t);
  else {
    IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM3, (void **)&third);
    hr = IDirect3DRM3_LoadTexture(third, name, (IDirect3DRMTexture3 **)&t);
    IDirect3DRM3_Release(third);
  }
  LOG("%s: %08lx", tag, hr);
  if (!hr) show_image(t);
  return hr ? NULL : t;
}
static IDirect3DRMTexture *read_quarters(int size, int bits) {
  char tag[40];
  quarters(file, size, bits);
  sprintf(tag, "quarters of %d, %d bit", size, bits);
  return load_as(tag, file);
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
static int perspective;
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
  if (perspective) LOG("  SetPerspective=%08lx", IDirect3DRMMeshBuilder_SetPerspective(b, TRUE));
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
/* Settings that a program can make before it loads its textures, one by one
   and each on top of the ones before it. */
static void settings(void) {
  int i;
  for (i = 0; i < 7; ++i) {
    switch (i) {
    case 0: LOG("texture quality linear=%08lx", IDirect3DRMDevice2_SetTextureQuality(rdev, D3DRMTEXTURE_LINEAR)); break;
    case 1: LOG("texture colors 256=%08lx", IDirect3DRM_SetDefaultTextureColors(first, 256)); break;
    case 2: LOG("texture shades 32=%08lx", IDirect3DRM_SetDefaultTextureShades(first, 32)); break;
    case 3: LOG("shades 32=%08lx", IDirect3DRMDevice2_SetShades(rdev, 32)); break;
    case 4: LOG("quality 89=%08lx", IDirect3DRMDevice2_SetQuality(rdev, 0x89)); break;
    case 5: LOG("dither=%08lx", IDirect3DRMDevice2_SetDither(rdev, TRUE)); break;
    case 6: LOG("buffers 2=%08lx", IDirect3DRMDevice2_SetBufferCount(rdev, 2)); break;
    }
    upright(256, 8);
    upright(256, 24);
    on_face(256, 8, 0);
  }
  line("perspective");
  perspective = 1;
  on_face(256, 8, 0);
  on_face(256, 24, 0);
}
/* Pictures whose bytes tell the lines apart: 3 by 4 with 24 bits, which has
   bytes that fill up a line, 3 by 4 with 8 and with 4 bits, and two PPM
   files. */
static void numbered(void) {
  static const struct { const char *tag; int w, h, bits, down; } all[] = {
      {"3x4, 24 bit", 3, 4, 24}, {"6x3, 24 bit", 6, 3, 24}, {"6x2, 24 bit", 6, 2, 24}, {"5x3, 24 bit", 5, 3, 24},
      {"7x3, 24 bit", 7, 3, 24}, {"3x6, 32 bit", 3, 6, 32}, {"5x3, 4 bit", 5, 3, 4},
      {"3x4, 8 bit, from the top", 3, 4, 8, 1}, {"3x4, 24 bit, from the top", 3, 4, 24, 1}, {"8x4, 1 bit", 8, 4, 1},
      {"4x4, 16 bit", 4, 4, 16}, {"3x4, 8 bit", 3, 4, 8}, {"6x4, 4 bit", 6, 4, 4},
      {"3x4, 32 bit", 3, 4, 32}, {"4x4, ppm", 4, 4, 0}, {"32x32, ppm", 32, 32, 0}};
  int i, k;
  for (i = 0; i < (int)(sizeof all / sizeof *all); ++i) {
    IDirect3DRMTexture *t;
    D3DRMIMAGE *m;
    const char *name = "C:\\PRB\\LINES.PIC";
    if (!all[i].bits) {
      FILE *f = fopen(name, "wb");
      fprintf(f, "P6\n%d %d\n255\n", all[i].w, all[i].h);
      for (k = 0; k < all[i].w * all[i].h; ++k) { fputc(k & 255, f); fputc(k >> 8, f); fputc(7, f); }
      fclose(f);
    } else bitmap(name, all[i].w, all[i].h, all[i].bits, 0, all[i].down, 0);
    t = load_as(all[i].tag, name);
    if (!t) continue;
    m = IDirect3DRMTexture_GetImage(t);
    fprintf(out, "  bytes");
    for (k = 0; k < 48; ++k) fprintf(out, " %02x", ((unsigned char *)m->buffer1)[k]);
    fprintf(out, "\n  colors");
    for (k = 0; k < 16 && k < m->palette_size; ++k) fprintf(out, " %02x%02x%02x", m->palette[k].red, m->palette[k].green, m->palette[k].blue);
    fputc('\n', out);
    out_flush();
    IDirect3DRMTexture_Release(t);
  }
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
    line("named .bmp");
    file = "C:\\PRB\\ROWS.BMP";
    for (i = 6; i < 8; ++i) TRY("upright", upright(kinds[i].size, kinds[i].bits));
    TRY("upright", upright(16, 24));
    file = "C:\\PRB\\ROWS.PIC";
    line("without the size of the image");
    no_size = 1;
    for (i = 0; i < (int)(sizeof kinds / sizeof *kinds); ++i) TRY("upright", upright(kinds[i].size, kinds[i].bits));
    line("and with the dots a meter");
    dots = 2834;
    TRY("upright", upright(16, 8));
    line("and with two bytes more");
    more = 2;
    TRY("upright", upright(16, 8));
    TRY("upright", upright(16, 24));
    line("many colors");
    no_size = more = dots = 0; many = 1;
    TRY("upright", upright(64, 8));
    TRY("upright", upright(256, 8));
    TRY("upright", upright(64, 24));
    TRY("upright", upright(256, 24));
    many = 0;
    line("with the size and the dots");
    no_size = more = 0;
    TRY("upright", upright(16, 8));
    for (version = 2; version <= 3; ++version) {
      line("IDirect3DRM%d", version);
      for (i = 0; i < (int)(sizeof kinds / sizeof *kinds); ++i) TRY("upright", upright(kinds[i].size, kinds[i].bits));
      many = 1;
      TRY("upright", upright(256, 24));
      many = 0;
      TRY("on_face", on_face(256, 8, 0));
      TRY("numbered", numbered());
    }
    version = 1;
    TRY("numbered", numbered());
    TRY("settings", settings());
  }
  line("done");
  ExitProcess(0);
}
