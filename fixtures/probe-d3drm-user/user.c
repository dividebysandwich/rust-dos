/* User visuals, LoadTexture, GetDirect3DViewport and Tick on Windows
   98 SE, on top of render.c: when and in what order Retained Mode calls
   a user visual's function, what it finds on the Direct3D device there,
   what it leaves for the meshes after it, which bitmaps LoadTexture reads
   and what Tick does. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain

static IDirect3DRM *first;
static int answer_see = 1, answer_draw, verbose, quad_state, leave_state;

static DWORD refs(void *p) {
  IUnknown *u = p;
  IUnknown_AddRef(u);
  return IUnknown_Release(u);
}
static void matrix(const char *tag, D3DTRANSFORMSTATETYPE t) {
  D3DMATRIX m;
  float *v = (float *)&m;
  HRESULT hr;
  int i;
  memset(&m, 0, sizeof m);
  hr = IDirect3DDevice2_GetTransform(dev, t, &m);
  fprintf(out, "    %s %08lx", tag, hr);
  for (i = 0; i < 16; ++i) fprintf(out, " %.4f", v[i]);
  fputc('\n', out);
  out_flush();
}
static void all_states(void) {
  static const int s[] = {1, 2, 4, 7, 8, 9, 14, 15, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 34, 35, 41, 42};
  int i;
  fprintf(out, "    states");
  for (i = 0; i < (int)(sizeof s / sizeof *s); ++i) {
    DWORD v = 0xdeadbeef;
    IDirect3DDevice2_GetRenderState(dev, s[i], &v);
    fprintf(out, " %d=%lx", s[i], v);
  }
  fprintf(out, "\n    lights");
  for (i = 1; i <= 7; ++i) {
    DWORD v = 0xdeadbeef;
    IDirect3DDevice2_GetLightState(dev, i, &v);
    fprintf(out, " %d=%lx", i, v);
  }
  fputc('\n', out);
  out_flush();
}
/* A flat quad in the middle of the screen at depth z, in an execute
   buffer: DrawPrimitive faults here, as the device has no current
   viewport. */
static HRESULT quad(IDirect3DRMDevice *d, IDirect3DRMViewport *p, D3DCOLOR c, float z) {
  IDirect3DDevice *got = NULL;
  IDirect3DViewport *vp = NULL;
  IDirect3DExecuteBuffer *b = NULL;
  D3DEXECUTEBUFFERDESC desc;
  D3DEXECUTEDATA data;
  D3DTLVERTEX *v;
  char *at;
  HRESULT hr;
  int i;
  IDirect3DRMDevice_GetDirect3DDevice(d, &got);
  IDirect3DRMViewport_GetDirect3DViewport(p, &vp);
  memset(&desc, 0, sizeof desc);
  desc.dwSize = sizeof desc;
  desc.dwFlags = D3DDEB_BUFSIZE;
  desc.dwBufferSize = 1000;
  hr = IDirect3DDevice_CreateExecuteBuffer(got, &desc, &b, NULL);
  if (hr) return hr;
  IDirect3DExecuteBuffer_Lock(b, &desc);
  v = desc.lpData;
  memset(v, 0, 1000);
  for (i = 0; i < 4; ++i) {
    v[i].sx = i == 1 || i == 2 ? 360.f : 280.f;
    v[i].sy = i < 2 ? 200.f : 280.f;
    v[i].sz = z; v[i].rhw = 1;
    v[i].color = c;
  }
  at = (char *)(v + 4);
  if (quad_state) {
    D3DINSTRUCTION in = {D3DOP_STATERENDER, sizeof(D3DSTATE), 1};
    D3DSTATE st;
    st.drstRenderStateType = D3DRENDERSTATE_TEXTUREHANDLE;
    st.dwArg[0] = 0;
    memcpy(at, &in, sizeof in); at += sizeof in;
    memcpy(at, &st, sizeof st); at += sizeof st;
  }
  {
    D3DINSTRUCTION in = {D3DOP_PROCESSVERTICES, sizeof(D3DPROCESSVERTICES), 1};
    D3DPROCESSVERTICES pv;
    memset(&pv, 0, sizeof pv);
    pv.dwFlags = D3DPROCESSVERTICES_COPY;
    pv.dwCount = 4;
    memcpy(at, &in, sizeof in); at += sizeof in;
    memcpy(at, &pv, sizeof pv); at += sizeof pv;
  }
  if (((unsigned long)at + sizeof(D3DINSTRUCTION)) & 7) {
    D3DINSTRUCTION in = {D3DOP_TRIANGLE, 0, 0};
    memcpy(at, &in, sizeof in); at += sizeof in;
  }
  {
    D3DINSTRUCTION in = {D3DOP_TRIANGLE, sizeof(D3DTRIANGLE), 2}, end = {D3DOP_EXIT, 0, 0};
    D3DTRIANGLE t[2];
    memset(t, 0, sizeof t);
    t[0].v2 = 1; t[0].v3 = 2; t[1].v2 = 2; t[1].v3 = 3;
    memcpy(at, &in, sizeof in); at += sizeof in;
    memcpy(at, t, sizeof t); at += sizeof t;
    memcpy(at, &end, sizeof end); at += sizeof end;
  }
  memset(&data, 0, sizeof data);
  data.dwSize = sizeof data;
  data.dwVertexCount = 4;
  data.dwInstructionOffset = 4 * sizeof *v;
  data.dwInstructionLength = at - (char *)(v + 4);
  IDirect3DExecuteBuffer_Unlock(b);
  IDirect3DExecuteBuffer_SetExecuteData(b, &data);
  hr = IDirect3DDevice_Execute(got, b, vp, D3DEXECUTE_UNCLIPPED);
  IDirect3DExecuteBuffer_Release(b);
  IDirect3DViewport_Release(vp);
  IDirect3DDevice_Release(got);
  return hr;
}
static int CDECL called(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  int id = (int)arg & 0xffff;
  line("  called %d why=%d dev=%d view=%d refs=%lu", id, (int)why, d == (IDirect3DRMDevice *)rdev, p == view,
       refs(v));
  {
    IDirect3DRMDevice2 *two = NULL;
    IDirect3DRMDevice_QueryInterface(d, &IID_IDirect3DRMDevice2, (void **)&two);
    if (two != rdev) line("    another device");
    if (two) IDirect3DRMDevice2_Release(two);
  }
  if (why == D3DRMUSERVISUAL_CANSEE) return answer_see;
  if (verbose) {
    IDirect3DDevice *got = NULL;
    IDirect3DViewport *vp = NULL, *now = NULL;
    IDirect3DDevice2 *got2 = NULL;
    IDirect3DViewport2 *now2 = NULL;
    D3DVECTOR at = {0};
    D3DRMVECTOR4D to = {0};
    LOG("    dev refs=%lu view refs=%lu", refs(d), refs(p));
    LOG("    GetDirect3DDevice=%08lx", IDirect3DRMDevice_GetDirect3DDevice(d, &got));
    if (got) {
      IDirect3DDevice_QueryInterface(got, &IID_IDirect3DDevice2, (void **)&got2);
      line("    same=%d refs=%lu", got2 == dev, refs(got));
      if (got2) IDirect3DDevice2_Release(got2);
      IDirect3DDevice_Release(got);
    }
    LOG("    GetDirect3DViewport=%08lx", IDirect3DRMViewport_GetDirect3DViewport(p, &vp));
    if (vp) {
      D3DVIEWPORT w;
      memset(&w, 0, sizeof w);
      w.dwSize = sizeof w;
      line("    refs=%lu", refs(vp));
      LOG("    GetViewport=%08lx", IDirect3DViewport_GetViewport(vp, &w));
      line("    %lu,%lu %lux%lu scale %.3f %.3f max %.3f %.3f z %.3f %.3f", w.dwX, w.dwY, w.dwWidth, w.dwHeight,
           w.dvScaleX, w.dvScaleY, w.dvMaxX, w.dvMaxY, w.dvMinZ, w.dvMaxZ);
      LOG("    GetCurrentViewport=%08lx", IDirect3DDevice2_GetCurrentViewport(dev, &now2));
      if (now2) {
        IDirect3DViewport2_QueryInterface(now2, &IID_IDirect3DViewport, (void **)&now);
        line("    current=%d", now == vp);
        if (now) IDirect3DViewport_Release(now);
        IDirect3DViewport2_Release(now2);
      }
      IDirect3DViewport_Release(vp);
    }
    LOG("    BeginScene=%08lx", IDirect3DDevice2_BeginScene(dev));
    matrix("world", D3DTRANSFORMSTATE_WORLD);
    matrix("view", D3DTRANSFORMSTATE_VIEW);
    matrix("projection", D3DTRANSFORMSTATE_PROJECTION);
    all_states();
    IDirect3DRMViewport_Transform(p, &to, &at);
    line("    origin %.3f %.3f %.3f %.3f", to.x, to.y, to.z, to.w);
  }
  if (id & 0x100) line("    draws=%08lx", quad(d, p, id & 0x200 ? 0xff00ff00 : 0xffff0000, id & 0x400 ? .999f : 0.f));
  if (leave_state) {
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_ZENABLE, 0);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_CULLMODE, D3DCULL_CW);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_ALPHABLENDENABLE, 1);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_SRCBLEND, 2);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_DESTBLEND, 2);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_SHADEMODE, 1);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_TEXTUREMAPBLEND, 1);
    IDirect3DDevice2_SetRenderState(dev, D3DRENDERSTATE_TEXTUREHANDLE, 0);
  }
  return answer_draw;
}
static IDirect3DRMUserVisual *user(int id) {
  IDirect3DRMUserVisual *v = NULL;
  HRESULT hr = IDirect3DRM_CreateUserVisual(first, called, (void *)id, &v);
  if (hr) line("user %x=%08lx", id, hr);
  return v;
}
static IDirect3DRMFrame2 *child(IDirect3DRMFrame2 *f) {
  IDirect3DRMFrame2 *n = NULL;
  IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)f, (IDirect3DRMFrame2 **)&n);
  return n;
}
#define ADD(f, v) IDirect3DRMFrame2_AddVisual(f, (IDirect3DRMVisual *)(v))
#define DEL(f, v) IDirect3DRMFrame2_DeleteVisual(f, (IDirect3DRMVisual *)(v))

static void objects(void) {
  IDirect3DRMUserVisual *v = NULL;
  IDirect3DRMVisual *u = NULL;
  IDirect3DRMObject *o = NULL;
  char name[40];
  DWORD n = sizeof name;
  LOG("no function=%08lx", IDirect3DRM_CreateUserVisual(first, NULL, NULL, &v));
  line("  %d", v != NULL);
  if (v) LOG("  release=%lu", IDirect3DRMUserVisual_Release(v));
  LOG("no place=%08lx", IDirect3DRM_CreateUserVisual(first, called, NULL, NULL));
  v = user(1);
  if (!v) return;
  line("refs=%lu", refs(v));
  LOG("class=%08lx", IDirect3DRMUserVisual_GetClassName(v, &n, name));
  line("  %lu %s", n, name);
  LOG("as visual=%08lx", IDirect3DRMUserVisual_QueryInterface(v, &IID_IDirect3DRMVisual, (void **)&u));
  LOG("as object=%08lx", IDirect3DRMUserVisual_QueryInterface(v, &IID_IDirect3DRMObject, (void **)&o));
  line("  same=%d %d refs=%lu", (void *)u == v, (void *)o == v, refs(v));
  if (u) IDirect3DRMVisual_Release(u);
  if (o) IDirect3DRMObject_Release(o);
  LOG("appdata=%08lx", IDirect3DRMUserVisual_SetAppData(v, 77));
  LOG("  %lu", IDirect3DRMUserVisual_GetAppData(v));
  LOG("Init=%08lx", IDirect3DRMUserVisual_Init(v, called, (void *)5));
  LOG("add=%08lx", ADD(body, v));
  line("  refs=%lu", refs(v));
  frame("init's argument");
  LOG("add again=%08lx", ADD(body, v));
  line("  refs=%lu", refs(v));
  frame("twice in a frame");
  LOG("delete=%08lx", DEL(body, v));
  line("  refs=%lu", refs(v));
  frame("deleted once");
  LOG("delete=%08lx", DEL(body, v));
  LOG("release=%lu", IDirect3DRMUserVisual_Release(v));
}
static void calls(void) {
  IDirect3DRMUserVisual *a = user(1), *b = user(2), *c = user(3);
  IDirect3DRMFrame2 *f = child(scene), *g = child(scene), *h;
  int i;
  ADD(f, a); ADD(g, b);
  verbose = 1;
  place(f, 1, 2, 10, 1, 0);
  frame("one in a frame at 1 2 10");
  verbose = 0;
  frame("two frames");
  ADD(f, c);
  frame("two in the first frame");
  h = child(f);
  DEL(g, b); ADD(h, b);
  frame("one in a child of the first frame");
  place(f, 0, 0, -50, 1, 0);
  frame("behind the camera");
  place(f, 500, 0, 10, 1, 0);
  frame("beside the view");
  place(f, 0, 0, 10, 1, 0);
  ADD(f, a);
  LOG("render the frame=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)f));
  LOG("render the child=%08lx", IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)h));
  DEL(f, a);
  answer_see = 0;
  frame("can't be seen");
  for (i = 2; i > -2; i -= 3) {
    answer_see = i;
    line("sees with %d", i);
    frame("");
  }
  answer_see = 1;
  for (i = 0; i < 3; ++i) {
    static const int r[] = {1, DDERR_GENERIC, D3DRMERR_BADVALUE};
    answer_draw = r[i];
    LOG("draw gives %08x: render=%08lx", answer_draw, IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene));
  }
  answer_draw = 0;
  DEL(f, a); DEL(f, c); DEL(h, b);
  IDirect3DRMUserVisual_Release(a); IDirect3DRMUserVisual_Release(b); IDirect3DRMUserVisual_Release(c);
}
static void order(void) {
  IDirect3DRMMesh *m = square(3, 10, 0), *n = square(1, 8, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMUserVisual *near_ = user(0x101), *far_ = user(0x702);
  IDirect3DRMFrame2 *f = child(scene), *g = child(scene);
  IDirect3DRMTexture2 *t = NULL;
  int i;
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 1);
  IDirect3DRMMesh_SetGroupColorRGB(n, 0, 1, 1, 0);
  ADD(f, m); ADD(f, near_);
  frame("mesh, then a near quad");
  DEL(f, near_); DEL(f, m); ADD(f, near_); ADD(f, m);
  frame("a near quad, then the mesh");
  DEL(f, near_); ADD(f, far_);
  frame("mesh, then a far quad");
  DEL(f, far_); DEL(f, m); ADD(f, far_); ADD(f, m);
  frame("a far quad, then the mesh");
  DEL(f, far_); ADD(g, near_);
  frame("near quad in the second frame");
  DEL(f, m); DEL(g, near_); ADD(f, near_); ADD(g, m);
  frame("near quad in the first frame, mesh in the second");
  DEL(g, m); DEL(f, near_);
  ADD(f, n); ADD(f, far_); ADD(f, m);
  /* After a textured mesh. */
  for (i = 0; i < 64; ++i) tex[i] = 1 + ((i & 7) >= 4) + 2 * (i >= 32);
  pal[1].red = 255; pal[2].green = 255; pal[3].blue = 255;
  pal[4].red = pal[4].green = pal[4].blue = 255;
  image.width = image.height = image.bytes_per_line = 8;
  image.aspectx = image.aspecty = 1;
  image.depth = 8;
  image.buffer1 = tex;
  image.red_mask = image.green_mask = image.blue_mask = image.alpha_mask = 0xfc;
  image.palette_size = 256; image.palette = pal;
  IDirect3DRM2_CreateTexture(rm, &image, (void *)&t);
  IDirect3DRMMesh_SetGroupTexture(n, 0, (IDirect3DRMTexture *)t);
  IDirect3DRMMesh_SetGroupMapping(n, 0, D3DRMMAP_PERSPCORRECT);
  verbose = 1;
  frame("after a textured mesh");
  verbose = 0;
  quad_state = 1;
  frame("without the texture");
  quad_state = 0;
  /* A translucent mesh, which Retained Mode may keep for the end. */
  IDirect3DRMMesh_SetGroupTexture(n, 0, NULL);
  IDirect3DRMDevice2_SetRenderMode(rdev, D3DRMRENDERMODE_BLENDEDTRANSPARENCY);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0x80ffff00);
  frame("translucent mesh");
  verbose = 1;
  frame("translucent mesh's states");
  verbose = 0;
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  DEL(f, n); DEL(f, far_); DEL(f, m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  IDirect3DRMLight_Release(l);
}
static void put16(FILE *f, unsigned v) { fputc(v & 255, f); fputc(v >> 8 & 255, f); }
static void put32(FILE *f, unsigned long v) { put16(f, v & 0xffff); put16(f, v >> 16); }
/* A bitmap file: pixel x, y (from the top) is x + 16 * y in its index or
   its blue; `bits` a pixel, `used` colors, `down` with a negative height. */
static void bitmap(const char *name, int w, int h, int bits, int used, int down, int rle) {
  FILE *f = fopen(name, "wb");
  int colors = bits > 8 ? 0 : used ? used : 1 << bits;
  int row = (w * bits + 31) / 32 * 4, x, y, b;
  fputs("BM", f);
  put32(f, 54 + 4 * colors + row * h); put32(f, 0); put32(f, 54 + 4 * colors);
  put32(f, 40); put32(f, w); put32(f, down ? -h : h); put16(f, 1); put16(f, bits);
  put32(f, rle); put32(f, row * h); put32(f, 0); put32(f, 0); put32(f, used); put32(f, 0);
  for (x = 0; x < colors; ++x) { fputc(x, f); fputc(255 - x, f); fputc(x * 3 & 255, f); fputc(0, f); }
  for (y = 0; y < h; ++y) {
    int from = down ? y : h - 1 - y, n = 0;
    if (bits == 8) for (x = 0; x < w; ++x, ++n) fputc((x + 16 * from) & 255 & (colors - 1), f);
    else if (bits == 4) for (x = 0; x < w; x += 2, ++n) fputc((x & 15) << 4 | ((x + 1) & 15), f);
    else if (bits == 1) for (x = 0; x < w; x += 8, ++n) fputc(0xa5, f);
    else for (x = 0; x < w; ++x) {
      if (bits == 16) { put16(f, x | from << 5); n += 2; }
      else { for (b = 0; b < bits / 8; ++b) fputc(b == 0 ? x + 16 * from : 0x40 + b, f); n += bits / 8; }
    }
    for (; n < row; ++n) fputc(0, f);
  }
  fclose(f);
}
static void show_image(IDirect3DRMTexture *t) {
  D3DRMIMAGE *i = IDirect3DRMTexture_GetImage(t);
  int k;
  if (!i) { line("  no image"); return; }
  line("  %dx%d aspect %dx%d depth %d rgb %d bytes %d masks %lx %lx %lx %lx palette %d buffer2 %d", i->width, i->height,
       i->aspectx, i->aspecty, i->depth, i->rgb, i->bytes_per_line, i->red_mask, i->green_mask, i->blue_mask,
       i->alpha_mask, i->palette_size, i->buffer2 != NULL);
  fprintf(out, "  first row");
  for (k = 0; k < 8; ++k) fprintf(out, " %02x", ((unsigned char *)i->buffer1)[k]);
  fprintf(out, ", second");
  for (k = 0; k < 8; ++k) fprintf(out, " %02x", ((unsigned char *)i->buffer1)[i->bytes_per_line + k]);
  if (i->palette)
    for (k = 0; k < 3; ++k)
      fprintf(out, ", color %d %02x %02x %02x %02x", k, i->palette[k].red, i->palette[k].green, i->palette[k].blue,
              i->palette[k].flags);
  fputc('\n', out);
  out_flush();
}
static IDirect3DRMTexture *load(const char *tag, const char *name) {
  IDirect3DRMTexture *t = (void *)0x11111111;
  HRESULT hr = IDirect3DRM_LoadTexture(first, name, &t);
  line("%s: %08lx %s", tag, hr, t == (void *)0x11111111 ? "untouched" : t ? "a texture" : "null");
  if (hr) return NULL;
  show_image(t);
  return t;
}
static void loads(void) {
  static const char file[] = "C:\\PRB\\PIC.BMP";
  static const struct { const char *tag; int w, h, bits, used, down, rle; } kind[] = {
    {"8 bit 16x16", 16, 16, 8, 0, 0, 0}, {"8 bit 256x256", 256, 256, 8, 0, 0, 0}, {"8 bit 16 colors", 16, 16, 8, 16, 0, 0},
    {"8 bit 10x6", 10, 6, 8, 0, 0, 0}, {"8 bit top down", 16, 16, 8, 0, 1, 0}, {"4 bit", 16, 16, 4, 0, 0, 0},
    {"1 bit", 16, 16, 1, 0, 0, 0}, {"16 bit", 16, 16, 16, 0, 0, 0}, {"24 bit", 16, 16, 24, 0, 0, 0},
    {"32 bit", 16, 16, 32, 0, 0, 0}, {"8 bit said to be RLE", 16, 16, 8, 0, 0, 1}};
  IDirect3DRMTexture *t, *u;
  IDirect3DRMMesh *m;
  IDirect3DRMLight *l;
  FILE *f;
  char name[60];
  DWORD n;
  int i;
  DeleteFileA(file);
  load("no file", file);
  TRY("null name", load("null name", NULL));
  load("empty name", "");
  TRY("null place", LOG("null place=%08lx", IDirect3DRM_LoadTexture(first, file, NULL)));
  for (i = 0; i < (int)(sizeof kind / sizeof *kind); ++i) {
    bitmap(file, kind[i].w, kind[i].h, kind[i].bits, kind[i].used, kind[i].down, kind[i].rle);
    TRY(kind[i].tag, t = load(kind[i].tag, file); if (t) LOG("  release=%lu", IDirect3DRMTexture_Release(t)));
  }
  f = fopen(file, "wb"); fputs("P6\n4 2\n255\n", f); for (i = 0; i < 24; ++i) fputc(i, f); fclose(f);
  TRY("PPM", load("PPM", file));
  f = fopen(file, "wb"); fputs("nothing known", f); fclose(f);
  TRY("junk", load("junk", file));
  bitmap(file, 16, 16, 8, 0, 0, 0);
  t = load("first", file);
  if (!t) return;
  line("  refs=%lu", refs(t));
  n = sizeof name; name[0] = 0;
  LOG("  name=%08lx", IDirect3DRMTexture_GetName(t, &n, name));
  line("  %lu '%s'", n, name);
  n = sizeof name;
  LOG("  class=%08lx", IDirect3DRMTexture_GetClassName(t, &n, name));
  line("  %lu '%s'", n, name);
  LOG("  colors=%lu shades=%lu", IDirect3DRMTexture_GetColors(t), IDirect3DRMTexture_GetShades(t));
  u = load("the same file again", file);
  line("  same=%d image %d", t == u, u && IDirect3DRMTexture_GetImage(t) == IDirect3DRMTexture_GetImage(u));
  LOG("deleted=%lu", DeleteFileA(file));
  u = load("after it is deleted", file);
  line("  same=%d", t == u);
  /* On a square that fills the points. */
  m = square(3, 10, 0);
  l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMMesh_SetGroupTexture(m, 0, t);
  put(m);
  frame("loaded texture");
  IDirect3DRMTexture_SetDecalTransparency(t, TRUE);
  { IDirect3DRMTexture2 *t2 = NULL;
    IDirect3DRMTexture_QueryInterface(t, &IID_IDirect3DRMTexture2, (void **)&t2);
    if (t2) t2->lpVtbl->SetDecalTransparentColor(t2, 0xff00ff00); }
  frame("loaded texture, transparent");
  take(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
  /* A name in the current directory, and one that only a search path has. */
  bitmap("C:\\PRB\\REL.BMP", 8, 8, 8, 0, 0, 0);
  SetCurrentDirectoryA("C:\\PRB");
  load("relative", "rel.bmp");
  SetCurrentDirectoryA("C:\\");
  load("relative elsewhere", "rel.bmp");
}
static void updated(IDirect3DRMDevice *d, void *arg, int count, D3DRECT *r) {
  int i;
  fprintf(out, "  update callback %d", count);
  for (i = 0; i < count && i < 4; ++i) fprintf(out, " (%ld,%ld)-(%ld,%ld)", r[i].x1, r[i].y1, r[i].x2, r[i].y2);
  fputc('\n', out);
  out_flush();
}
static void where(const char *tag, IDirect3DRMFrame2 *f) {
  D3DVECTOR p;
  IDirect3DRMFrame2_GetPosition(f, NULL, &p);
  line("%s at %.4f %.4f %.4f", tag, p.x, p.y, p.z);
}
static void ticks(void) {
  IDirect3DRMMesh *m = square(3, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMUserVisual *v = user(9);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 1);
  place(body, 0, 0, 0, 1, 0);
  put(m);
  ADD(body, v);
  IDirect3DRMFrame2_SetVelocity(body, NULL, 1, 0, 0, FALSE);
#ifndef BUILTIN
  LOG("add callback=%08lx", IDirect3DRMDevice2_AddUpdateCallback(rdev, updated, NULL));
#endif
  paint(0x1234);
  LOG("tick 0=%08lx", IDirect3DRM_Tick(first, 0.f));
  where("body", body); sample("after tick 0");
  paint(0x1234);
  LOG("tick 1=%08lx", IDirect3DRM_Tick(first, 1.f));
  where("body", body); sample("after tick 1");
  paint(0x1234);
  LOG("tick 2.5=%08lx", IDirect3DRM_Tick(first, 2.5f));
  where("body", body); sample("after tick 2.5");
  LOG("tick -1=%08lx", IDirect3DRM_Tick(first, -1.f));
  where("body", body); sample("after tick -1");
  /* Which of the scene's velocities count, and what a rotation does. */
  IDirect3DRMFrame2_SetVelocity(body, NULL, 0, 0, 0, FALSE);
  IDirect3DRMFrame2_SetRotation(body, NULL, 0, 0, 1, .5f);
  LOG("tick 2=%08lx", IDirect3DRM_Tick(first, 2.f));
  {
    D3DRMMATRIX4D m;
    int i;
    IDirect3DRMFrame2_GetTransform(body, m);
    fprintf(out, "body's matrix");
    for (i = 0; i < 16; ++i) fprintf(out, " %.4f", ((float *)m)[i]);
    fputc('\n', out);
  }
#ifndef BUILTIN
  IDirect3DRMDevice2_DeleteUpdateCallback(rdev, updated, NULL);
#endif
  DEL(body, v);
  take(m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
}
/* A camera that isn't at the origin, and a viewport that isn't the whole
   target. */
static void eye(void) {
  IDirect3DRMUserVisual *v = user(12);
  IDirect3DRMFrame2 *f = child(scene);
  place(f, 1, 2, 10, 1, 0);
  ADD(f, v);
  place(cam, 1, 2, -3, .8f, .6f);
  verbose = 1;
  frame("camera at 1 2 -3");
  LOG("configure=%08lx", IDirect3DRMViewport_Configure(view, 40, 30, 400, 300));
  frame("viewport at 40,30 with 400x300");
  LOG("configure=%08lx", IDirect3DRMViewport_Configure(view, 0, 0, 640, 480));
  verbose = 0;
  place(cam, 0, 0, 0, 1, 0);
  DEL(f, v);
}
/* What a user visual leaves for the meshes after it. Retained Mode keeps
   count of the states itself, so this part is the last one. */
static void left(void) {
  IDirect3DRMMesh *m = square(3, 10, 0), *n = square(1, 8, 0);
  IDirect3DRMUserVisual *v = user(0x702);
  IDirect3DRMFrame2 *f = child(scene);
  light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 1);
  IDirect3DRMMesh_SetGroupColorRGB(n, 0, 1, 1, 0);
  ADD(f, n); ADD(f, v); ADD(f, m);
  frame("before");
  leave_state = 1;
  frame("states left between two meshes");
  frame("the second time");
  leave_state = 0;
  frame("the next frame");
  verbose = 1;
  frame("the one after it");
}
/* states.c has a WinMain of its own. */
#ifndef PARTS
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  guard_start("C:\\USER.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    CreateDirectoryA("C:\\PRB", NULL);
    TRY("setup", setup());
    TRY("objects", objects());
    TRY("calls", calls());
    TRY("order", order());
    TRY("loads", loads());
    TRY("ticks", ticks());
    TRY("eye", eye());
    TRY("left", left());
  }
  line("done");
  ExitProcess(0);
}
#endif
