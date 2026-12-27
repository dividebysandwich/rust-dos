/* What Retained Mode on Windows 98 SE draws of groups whose quality has
   the light off, on top of builder.c. */
#define BUILDER_PART
#include "builder.c"

static IDirect3DRMTexture3 *quarters(void) {
  static BYTE pixels[64];
  static D3DRMPALETTEENTRY colors[256];
  static D3DRMIMAGE i;
  IDirect3DRMTexture3 *t = NULL;
  int k;
  /* Red, green, blue and white. */
  for (k = 0; k < 64; ++k) pixels[k] = 1 + ((k & 7) >= 4) + 2 * (k >= 32);
  colors[1].red = colors[2].green = colors[3].blue = 255;
  colors[4].red = colors[4].green = colors[4].blue = 255;
  i.width = i.height = i.bytes_per_line = 8;
  i.aspectx = i.aspecty = 1;
  i.depth = 8;
  i.buffer1 = pixels;
  i.red_mask = i.green_mask = i.blue_mask = i.alpha_mask = 0xfc;
  i.palette_size = 256;
  i.palette = colors;
  line("texture=%08lx", IDirect3DRM3_CreateTexture(rm3, &i, &t));
  return t;
}
/* The square of render.c, a color for each vertex and half gray for the
   group. */
static IDirect3DRMMesh *colored(void) {
  static const DWORD c[] = {0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffff00};
  IDirect3DRMMesh *m = square(3, 10, 0);
  D3DRMVERTEX v[4];
  int i;
  IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
  for (i = 0; i < 4; ++i) v[i].color = c[i];
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
  return m;
}
static void colors_of(const char *tag, IDirect3DRMMesh *m) {
  D3DRMVERTEX v[4];
  memset(v, 0, sizeof v);
  IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
  line("%s group=%08lx vertices=%08lx %08lx %08lx %08lx", tag, IDirect3DRMMesh_GetGroupColor(m, 0),
       v[0].color, v[1].color, v[2].color, v[3].color);
}
static void part(const char *tag, IDirect3DRMFrame2 *f) {
  HRESULT hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)f);
  if (hr) line("render=%08lx", hr);
  sample(tag);
}
static IDirect3DRMMeshBuilder3 *loaded(IDirect3DRMTexture3 *t, DWORD quality) {
  IDirect3DRMMeshBuilder3 *b = fresh();
  give = t;
  load(b, as_binary(cases[0].text, file), 0);
  give = NULL;
  line("quality=%08lx", IDirect3DRMMeshBuilder3_SetQuality(b, quality));
  return b;
}
/* A mesh without light in a frame of its own, drawn alone before the
   scene, which has one with light beside it. */
static void alone_first(IDirect3DRMTexture3 *t) {
  int with, i;
  for (with = 0; with < 2; ++with) {
    IDirect3DRMFrame2 *sky = NULL;
    IDirect3DRMMesh *m = NULL;
    IDirect3DRMMeshBuilder3 *b = loaded(with ? t : NULL, D3DRMRENDER_UNLITFLAT);
    IDirect3DRM2_CreateFrame(rm, (IDirect3DRMFrame *)scene, &sky);
    place(sky, 0, 0, 4, 1, 0);
    IDirect3DRMMeshBuilder3_CreateMesh(b, &m);
    IDirect3DRMMeshBuilder3_Release(b);
    colors_of("made", m);
    for (i = 0; i < 3; ++i) {
      IDirect3DRMViewport_Clear(view);
      IDirect3DRMFrame2_AddVisual(sky, (IDirect3DRMVisual *)m);
      part(with ? "alone, textured" : "alone", sky);
      IDirect3DRMFrame2_DeleteVisual(sky, (IDirect3DRMVisual *)m);
      part(" and the scene", scene);
    }
    IDirect3DRMFrame2_AddVisual(sky, (IDirect3DRMVisual *)m);
    frame("both in one render");
    frame("again");
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xff00ff00);
    colors_of("group green", m);
    frame("group green");
    colors_of("group green, drawn", m);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_FLAT);
    frame("flat");
    colors_of("flat, drawn", m);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    frame("unlit after flat");
    frame("again");
    IDirect3DRMFrame2_DeleteVisual(sky, (IDirect3DRMVisual *)m);
    frame("without it");
    IDirect3DRMFrame2_AddVisual(sky, (IDirect3DRMVisual *)m);
    frame("back");
    IDirect3DRMFrame2_DeleteVisual(sky, (IDirect3DRMVisual *)m);
    IDirect3DRMMesh_Release(m);
    IDirect3DRMFrame_DeleteChild((IDirect3DRMFrame *)scene, (IDirect3DRMFrame *)sky);
    IDirect3DRMFrame2_Release(sky);
  }
}
/* Vertex colors against the group's, never lit and after it was. */
static void own_colors(const char *when, IDirect3DRMTexture3 *t) {
  static const D3DRMRENDERQUALITY q[] = {D3DRMRENDER_UNLITFLAT, D3DRMSHADE_GOURAUD | D3DRMLIGHT_OFF | D3DRMFILL_SOLID};
  char tag[80];
  int i, with;
  for (with = 0; with < 2; ++with) {
    IDirect3DRMMesh *m = colored();
    put(m);
    if (with) IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
    for (i = 0; i < 4; ++i) {
      IDirect3DRMMesh_SetGroupQuality(m, 0, q[i & 1]);
      wsprintfA(tag, "%s, unlit %lx%s", when, (DWORD)q[i & 1], with ? ", textured" : "");
      frame(tag);
      if (i == 1) {
        IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
        frame(" lit");
        colors_of(" lit", m);
      }
    }
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff00ff);
    frame(" group magenta");
    take(m);
  }
}
static void as_visual(IDirect3DRMTexture3 *t) {
  int with;
  place(body, 0, 0, 4, 1, 0);
  for (with = 0; with < 2; ++with) {
    IDirect3DRMMeshBuilder3 *b = loaded(with ? t : NULL, D3DRMRENDER_UNLITFLAT);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)b);
    frame("a builder");
    IDirect3DRMMeshBuilder3_SetColorRGB(b, 0, 1, 0);
    frame("a green builder");
    IDirect3DRMMeshBuilder3_SetQuality(b, D3DRMRENDER_GOURAUD);
    frame("lit");
    IDirect3DRMMeshBuilder3_SetQuality(b, D3DRMRENDER_UNLITFLAT);
    frame("unlit again");
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)b);
    IDirect3DRMMeshBuilder3_Release(b);
  }
  place(body, 0, 0, 0, 1, 0);
}
static void in_fog(IDirect3DRMTexture3 *t) {
  IDirect3DRMMesh *m = colored();
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
  put(m);
  IDirect3DRMFrame2_SetSceneFogParams(scene, 0, 20, 1);
  IDirect3DRMFrame2_SetSceneFogColor(scene, 0xffffffff);
  IDirect3DRMFrame2_SetSceneFogEnable(scene, TRUE);
  frame("fog");
  IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t);
  frame("fog, textured");
  IDirect3DRMFrame2_SetSceneFogEnable(scene, FALSE);
  frame("no fog");
  take(m);
}
/* Whether a group's light depends on what was drawn of it before. */
static void lit_again(void) {
  D3DRMVERTEX v[4];
  int plain;
  for (plain = 0; plain < 2; ++plain) {
    IDirect3DRMMesh *m = plain ? square(3, 10, 0) : colored();
    line(plain ? "without colors of its own" : "colored");
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
    put(m);
    frame("lit first");
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    frame("then unlit");
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
    frame("lit again");
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    line("normal=%08lx %08lx %08lx", *(DWORD *)&v[0].normal.x, *(DWORD *)&v[0].normal.y, *(DWORD *)&v[0].normal.z);
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    frame("its vertices set, lit");
    take(m);
    m = plain ? square(3, 10, 0) : colored();
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080);
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
    put(m);
    frame("unlit first");
    IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
    frame("then lit");
    frame("and again");
    IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
    IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
    frame("its vertices set, lit");
    take(m);
  }
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT hr;
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\UNLIT.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    IDirect3DRMTexture3 *t;
    IDirect3DRMMesh *beside;
    IDirect3DRMLight *l[2];
    setup();
    t = quarters();
    line("# without lights"); TRY("first", own_colors("no lights", t));
    l[0] = light(D3DRMLIGHT_AMBIENT, .5f, .5f, .5f, scene);
    l[1] = light(D3DRMLIGHT_DIRECTIONAL, .8f, .8f, .8f, scene);
    /* It covers the lower left point, 250 310, and nothing else. */
    beside = square(.1f, 3.9f, 0);
    IDirect3DRMMesh_Translate(beside, -.427f, -.427f, 0);
    IDirect3DRMMesh_SetGroupColorRGB(beside, 0, 1, .5f, 0);
    put(beside);
    frame("beside");
    line("# alone first"); TRY("alone", alone_first(t));
    line("# with lights"); TRY("own", own_colors("lights", t));
    line("# builders"); TRY("builders", as_visual(t));
    line("# lit again"); TRY("again", lit_again());
    line("# fog"); TRY("fog", in_fog(t));
    IDirect3DRMFrame2_DeleteLight(scene, l[0]);
    IDirect3DRMFrame2_DeleteLight(scene, l[1]);
    line("# lights gone"); TRY("gone", own_colors("lights gone", t));
  }
  line("done");
  ExitProcess(0);
}
