/* The setters of a Retained Mode frame's place, turn and motion, its sort
   and depth modes, the scene's fog and what it draws, and a light's
   setters, on Windows 98 SE. The screen, the scene and the samples of the
   back buffer are ../probe-d3drm-render/render.c's. */
#define WinMain render_main
#include "../probe-d3drm-render/render.c"
#undef WinMain
#include "common.h"

static IDirect3DRMFrame3 *third(IDirect3DRMFrame2 *f) {
  IDirect3DRMFrame3 *t = NULL;
  IDirect3DRMFrame2_QueryInterface(f, &IID_IDirect3DRMFrame3, (void **)&t);
  return t;
}
static IDirect3DRMFrame3 *under(IDirect3DRMFrame3 *p) {
  IDirect3DRMFrame3 *t = NULL;
  IDirect3DRM3_CreateFrame(rm3, p, &t);
  return t;
}
static void where(const char *tag, IDirect3DRMFrame3 *f) {
  D3DRMMATRIX4D m;
  memset(m, 0, sizeof m);
  IDirect3DRMFrame3_GetTransform(f, NULL, m);
  floats(tag, (float *)m, 4, 4);
}
static void three(const char *tag, HRESULT hr, D3DVECTOR *a, D3DVECTOR *b) {
  line("%s=%08lx %08lx %08lx %08lx, %08lx %08lx %08lx", tag, hr, bits(a->x), bits(a->y), bits(a->z), bits(b->x), bits(b->y), bits(b->z));
}
/* A frame turned, stretched and moved, one under it, and one beside. */
static IDirect3DRMFrame3 *top, *a, *b, *c;
static void tree(void) {
  static D3DRMMATRIX4D m = {{0, 2, 0, 0}, {-2, 0, 0, 0}, {0, 0, 2, 0}, {1, 2, 3, 1}};
  top = under(NULL); a = under(top); b = under(a); c = under(top);
  IDirect3DRMFrame3_AddTransform(a, D3DRMCOMBINE_REPLACE, m);
}
static void positions(void) {
  tree();
  line("position, parent=%08lx", IDirect3DRMFrame3_SetPosition(b, a, 4, 5, 6)); where("b", b);
  line("position, null=%08lx", IDirect3DRMFrame3_SetPosition(b, NULL, 4, 5, 6)); where("b", b);
  line("position, scene=%08lx", IDirect3DRMFrame3_SetPosition(b, top, 4, 5, 6)); where("b", b);
  line("position, beside=%08lx", IDirect3DRMFrame3_SetPosition(b, c, 7, 8, 9)); where("b", b);
  line("position, itself=%08lx", IDirect3DRMFrame3_SetPosition(b, b, 1, 1, 1)); where("b", b);
  line("position of the top=%08lx", IDirect3DRMFrame3_SetPosition(top, NULL, 1, 0, 0)); where("top", top); where("b", b);
  line("position of the top, top=%08lx", IDirect3DRMFrame3_SetPosition(top, top, 3, 0, 0)); where("top", top);
  line("position of the top, a=%08lx", IDirect3DRMFrame3_SetPosition(top, a, 3, 0, 0)); where("top", top);
  line("position under its child=%08lx", IDirect3DRMFrame3_SetPosition(a, b, 1, 1, 1)); where("a", a);
}
static void turns(void) {
  static const float d[][6] = {{0, 0, 1, 0, 1, 0}, {1, 0, 0, 0, 1, 0},    {.3f, 0, .9f, 0, 1, 0}, {0, 3, 4, 0, 1, 0},
                               {0, 0, -2, 0, -5, 0}, {1, 2, 3, 3, 2, 1}, {0, 0, 0, 0, 1, 0},     {0, 1, 0, 0, 1, 0},
                               {0, 0, 1, 0, 0, 0}};
  static D3DRMMATRIX4D m = {{0, 2, 0, 0}, {-2, 0, 0, 0}, {0, 0, 2, 0}, {1, 2, 3, 1}};
  IDirect3DRMFrame3 *f[5];
  D3DVECTOR x, y;
  int i, k;
  char tag[40];
  tree();
  IDirect3DRMFrame3_SetPosition(b, a, 4, 5, 6);
  f[0] = NULL; f[1] = top; f[2] = a; f[3] = b; f[4] = c;
  for (i = 0; i < 9; ++i) {
    for (k = 0; k < 5; ++k) {
      if (k && i > 2 && i != 5) continue;
      line("orientation %d to %d=%08lx", i, k,
           IDirect3DRMFrame3_SetOrientation(b, f[k], d[i][0], d[i][1], d[i][2], d[i][3], d[i][4], d[i][5]));
      where("b", b);
    }
    for (k = 0; k < 5; ++k) {
      HRESULT hr;
      if (k && i > 2 && i != 5) continue;
      memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
      hr = IDirect3DRMFrame3_GetOrientation(b, f[k], &x, &y);
      wsprintfA(tag, "get to %d", k);
      three(tag, hr, &x, &y);
    }
  }
  /* What stays of a frame that is stretched, turned and moved. */
  IDirect3DRMFrame3_AddTransform(c, D3DRMCOMBINE_REPLACE, m);
  k = IDirect3DRMFrame3_GetOrientation(c, top, &x, &y);
  three("stretched, get", k, &x, &y);
  line("stretched=%08lx", IDirect3DRMFrame3_SetOrientation(c, top, 1, 0, 0, 0, 1, 0)); where("c", c);
  IDirect3DRMFrame3_AddTransform(c, D3DRMCOMBINE_REPLACE, m);
  line("stretched, null=%08lx", IDirect3DRMFrame3_SetOrientation(c, NULL, 0, 0, 1, 0, 1, 0)); where("c", c);
  IDirect3DRMFrame3_AddTransform(c, D3DRMCOMBINE_REPLACE, m);
  line("stretched, position=%08lx", IDirect3DRMFrame3_SetPosition(c, NULL, 9, 8, 7)); where("c", c);
  TRY("get null", LOG("get null=%08lx", IDirect3DRMFrame3_GetOrientation(b, top, NULL, &y)));
  TRY("get null up", LOG("get null up=%08lx", IDirect3DRMFrame3_GetOrientation(b, top, &x, NULL)));
}
static void combine(void) {
  static const char *const how[] = {"replace", "before", "after", "3"};
  int i;
  tree();
  for (i = 0; i < 4; ++i) {
    IDirect3DRMFrame3_SetPosition(b, a, 4, 5, 6);
    IDirect3DRMFrame3_SetOrientation(b, a, 1, 0, 0, 0, 1, 0);
    line("translation, %s=%08lx", how[i], IDirect3DRMFrame3_AddTranslation(b, i, 1, 2, 3)); where("b", b);
    line("scale, %s=%08lx", how[i], IDirect3DRMFrame3_AddScale(b, i, 2, 3, 4)); where("b", b);
    line("rotation, %s=%08lx", how[i], IDirect3DRMFrame3_AddRotation(b, i, 0, 0, 2, .5f)); where("b", b);
    line("rotation about a slope, %s=%08lx", how[i], IDirect3DRMFrame3_AddRotation(b, i, 1, 2, 2, -1.25f)); where("b", b);
    line("rotation about nothing, %s=%08lx", how[i], IDirect3DRMFrame3_AddRotation(b, i, 0, 0, 0, 1)); where("b", b);
  }
  {
    D3DRMQUATERNION q;
    memset(&q, 0, sizeof q);
    q.s = .8660254f; q.v.y = .5f;
    line("quaternion=%08lx", IDirect3DRMFrame3_SetQuaternion(b, a, &q)); where("b", b);
    line("quaternion, null=%08lx", IDirect3DRMFrame3_SetQuaternion(b, NULL, &q)); where("b", b);
  }
}
static void looks(void) {
  static const DWORD fixed[] = {0, 1, 2, 3, 7};
  int i;
  for (i = 0; i < 5; ++i) {
    tree();
    IDirect3DRMFrame3_SetPosition(b, a, 4, 5, 6);
    IDirect3DRMFrame3_SetPosition(c, top, -3, 1, 10);
    line("look at beside, fixed %lu=%08lx", fixed[i], IDirect3DRMFrame3_LookAt(b, c, NULL, fixed[i])); where("b", b);
    line("look at beside, from the scene=%08lx", IDirect3DRMFrame3_LookAt(c, b, top, fixed[i])); where("c", c);
  }
  line("look at itself=%08lx", IDirect3DRMFrame3_LookAt(b, b, NULL, 0)); where("b", b);
  TRY("look at null", line("look at null=%08lx", IDirect3DRMFrame3_LookAt(b, NULL, NULL, 0)));
}
static void motion(void) {
  D3DVECTOR x, y;
  HRESULT hr;
  float angle = 0;
  tree();
  memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
  hr = IDirect3DRMFrame3_GetRotation(b, a, &x, &angle);
  line("new rotation=%08lx %g %g %g %g", hr, x.x, x.y, x.z, angle);
  hr = IDirect3DRMFrame3_GetVelocity(b, a, &x, FALSE);
  line("new velocity=%08lx %g %g %g", hr, x.x, x.y, x.z);
  line("rotation=%08lx", IDirect3DRMFrame3_SetRotation(b, a, 0, 3, 0, .25f));
  line("velocity=%08lx", IDirect3DRMFrame3_SetVelocity(b, a, 1, 2, 3, FALSE));
  hr = IDirect3DRMFrame3_GetRotation(b, a, &x, &angle);
  line("get rotation=%08lx %g %g %g %g", hr, x.x, x.y, x.z, angle);
  hr = IDirect3DRMFrame3_GetRotation(b, NULL, &x, &angle);
  line("get rotation, null=%08lx %g %g %g %g", hr, x.x, x.y, x.z, angle);
  hr = IDirect3DRMFrame3_GetVelocity(b, a, &x, FALSE);
  line("get velocity=%08lx %g %g %g", hr, x.x, x.y, x.z);
  hr = IDirect3DRMFrame3_GetVelocity(b, NULL, &x, FALSE);
  line("get velocity, null=%08lx %g %g %g", hr, x.x, x.y, x.z);
  hr = IDirect3DRMFrame3_GetVelocity(b, a, &x, TRUE);
  line("get velocity with rotation=%08lx %g %g %g", hr, x.x, x.y, x.z);
  where("b", b);
  line("move b 1=%08lx", IDirect3DRMFrame3_Move(b, 1)); where("b", b);
  line("move b 2=%08lx", IDirect3DRMFrame3_Move(b, 2)); where("b", b);
  line("move the top=%08lx", IDirect3DRMFrame3_Move(top, 1)); where("b", b);
#ifndef BUILTIN
  line("tick=%08lx", IDirect3DRM3_Tick(rm3, 1)); where("b", b);
#endif
  line("velocity with rotation=%08lx", IDirect3DRMFrame3_SetVelocity(b, NULL, 1, 0, 0, TRUE));
  line("move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where("b", b);
}
static void vectors(void) {
  D3DVECTOR from[2], to[2];
  HRESULT hr;
  int i;
  tree();
  memset(from, 0, sizeof from);
  from[0].x = 1; from[1].y = 2; from[1].z = 3;
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFrame3 *r = i == 0 ? NULL : i == 1 ? top : c;
    memset(to, 0, sizeof to);
    hr = IDirect3DRMFrame3_TransformVectors(a, r, 2, to, from);
    three("to", hr, to, to + 1);
    hr = IDirect3DRMFrame3_InverseTransformVectors(a, r, 2, to, from);
    three("back", hr, to, to + 1);
  }
  line("none=%08lx", IDirect3DRMFrame3_TransformVectors(a, NULL, 0, to, from));
}
static void modes(void) {
  IDirect3DRMFrame3 *s = third(scene), *f = third(body), *lone = under(NULL);
  DWORD i;
  for (i = 0; i < 6; ++i) {
    LOG("sort %lu=%08lx get=%lu z=%08lx get=%lu", i, IDirect3DRMFrame3_SetSortMode(f, i), IDirect3DRMFrame3_GetSortMode(f),
        IDirect3DRMFrame3_SetZbufferMode(f, i), IDirect3DRMFrame3_GetZbufferMode(f));
    LOG("on the scene %lu=%08lx get=%lu z=%08lx get=%lu", i, IDirect3DRMFrame3_SetSortMode(s, i), IDirect3DRMFrame3_GetSortMode(s),
        IDirect3DRMFrame3_SetZbufferMode(s, i), IDirect3DRMFrame3_GetZbufferMode(s));
  }
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFrame3 *t = i == 0 ? lone : i == 1 ? s : f;
    float p = 0, q = 0, r = 0;
    DWORD m = 77;
    HRESULT hr = IDirect3DRMFrame3_GetSceneFogParams(t, &p, &q, &r);
    line("fog of %lu enable=%lu color=%08lx mode=%lu params=%08lx %g %g %g", i, (DWORD)IDirect3DRMFrame3_GetSceneFogEnable(t),
         IDirect3DRMFrame3_GetSceneFogColor(t), (DWORD)IDirect3DRMFrame3_GetSceneFogMode(t), hr, p, q, r);
    hr = IDirect3DRMFrame3_GetSceneFogMethod(t, &m);
    line(" method=%08lx %lu", hr, m);
  }
  for (i = 0; i < 6; ++i)
    LOG("fog mode %lu=%08lx get=%lu enable=%08lx get=%lu", i, IDirect3DRMFrame3_SetSceneFogMode(s, i),
        IDirect3DRMFrame3_GetSceneFogMode(s), IDirect3DRMFrame3_SetSceneFogEnable(s, i), IDirect3DRMFrame3_GetSceneFogEnable(s));
  for (i = 0; i < 9; i = i * 2 + 1)
    LOG("fog method %lu=%08lx", i, IDirect3DRMFrame3_SetSceneFogMethod(s, i));
  IDirect3DRMFrame3_SetSceneFogMethod(s, 4);
  LOG("fog set on a part: color=%08lx enable=%08lx", IDirect3DRMFrame3_SetSceneFogColor(f, 0x12345678),
      IDirect3DRMFrame3_SetSceneFogEnable(f, FALSE));
  LOG("scene color=%08lx part color=%08lx scene enable=%lu", IDirect3DRMFrame3_GetSceneFogColor(s),
      IDirect3DRMFrame3_GetSceneFogColor(f), IDirect3DRMFrame3_GetSceneFogEnable(s));
  {
    static const float p[][3] = {{5, 5, 1}, {15, 5, 1}, {-1, 5, 1}, {0, 10, 0}, {0, 10, -1}, {1, 100, .5f}};
    for (i = 0; i < 6; ++i) {
      float x = 0, y = 0, z = 0;
      HRESULT hr = IDirect3DRMFrame3_SetSceneFogParams(s, p[i][0], p[i][1], p[i][2]);
      IDirect3DRMFrame3_GetSceneFogParams(s, &x, &y, &z);
      line("params %lu=%08lx get=%g %g %g", i, hr, x, y, z);
    }
  }
  IDirect3DRMFrame3_SetSortMode(f, 0); IDirect3DRMFrame3_SetZbufferMode(f, 0);
  IDirect3DRMFrame3_SetSortMode(s, 0); IDirect3DRMFrame3_SetZbufferMode(s, 0);
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
}
static void far_at(float z) {
  D3DRMMATRIX4D t = {{0}};
  t[0][0] = t[1][1] = z; t[2][2] = 1; t[3][3] = 1; t[3][2] = z;
  IDirect3DRMFrame2_AddTransform(body, D3DRMCOMBINE_REPLACE, t);
}
static void fog(void) {
  static const float depth[] = {2, 5, 7.5f, 10, 12.5f, 14, 20, 40};
  static const float range[][3] = {{5, 15, 1}, {30, 80, 1}, {2, 60, .05f}};
  IDirect3DRMFrame3 *s = third(scene);
  IDirect3DRMMesh *m = square(1, 0, 0);
  DWORD mode, i, r;
  char tag[60];
  light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMViewport_SetBack(view, 80);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMFrame3_SetSceneFogColor(s, 0xff00ff00);
  IDirect3DRMFrame3_SetSceneFogEnable(s, TRUE);
  for (r = 0; r < 3; ++r)
    for (mode = 0; mode < 4; ++mode) {
      IDirect3DRMFrame3_SetSceneFogMode(s, mode);
      IDirect3DRMFrame3_SetSceneFogParams(s, range[r][0], range[r][1], range[r][2]);
      for (i = 0; i < 8; ++i) {
        far_at(depth[i]);
        wsprintfA(tag, "fog range %d mode %d depth %d", r, mode, i);
        frame(tag);
      }
      wsprintfA(tag, "states %d %d", r, mode);
      states(tag);
    }
  IDirect3DRMFrame3_SetSceneFogMode(s, 0);
  IDirect3DRMFrame3_SetSceneFogParams(s, 5, 15, 1);
  for (i = 1; i < 8; i = i * 2 + 1) {
    HRESULT hr = IDirect3DRMFrame3_SetSceneFogMethod(s, i);
    far_at(10);
    line("method %lu=%08lx", i, hr);
    frame("fog by it");
    states("states");
  }
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_UNLITFLAT);
  frame("fog, unlit");
  IDirect3DRMMesh_SetGroupQuality(m, 0, D3DRMRENDER_GOURAUD);
  /* Tilted, so that its corners lie at different depths. */
  place(body, 0, 0, 10, .5f, .8660254f);
  frame("fog, tilted");
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
  frame("fog off");
  states("states");
  take(m);
}
/* A near and a far square, the near one first, with each mode. */
static void order(void) {
  IDirect3DRMMesh *m = square(2, 10, 0), *n = square(8, 20, 0);
  IDirect3DRMFrame3 *f = third(body), *s = third(scene);
  DWORD i, mode;
  char tag[60];
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  place(body, 0, 0, 0, 1, 0);
  put(m); put(n);
  for (i = 0; i < 3; ++i)
    for (mode = 0; mode < 4; ++mode) {
      IDirect3DRMFrame3_SetZbufferMode(f, i);
      IDirect3DRMFrame3_SetSortMode(f, mode);
      wsprintfA(tag, "near first, z %d sort %d", i, mode);
      frame(tag);
    }
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
  IDirect3DRMFrame3_SetSortMode(f, 0);
  for (i = 0; i < 3; ++i)
    for (mode = 0; mode < 4; ++mode) {
      IDirect3DRMFrame3_SetZbufferMode(s, i);
      IDirect3DRMFrame3_SetSortMode(s, mode);
      wsprintfA(tag, "near first, the scene's z %d sort %d", i, mode);
      frame(tag);
    }
  IDirect3DRMFrame3_SetZbufferMode(s, 0);
  IDirect3DRMFrame3_SetSortMode(s, 0);
  take(m); take(n);
}
/* Two frames under the body, the first with the near square. */
static void branches(void) {
  IDirect3DRMMesh *m = square(2, 10, 0), *n = square(8, 20, 0);
  IDirect3DRMFrame3 *f = third(body), *near_one = under(f), *far_one = under(f);
  IDirect3DRMTexture3 *d = NULL;
  DWORD i;
  char tag[60];
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMFrame3_AddVisual(near_one, U(m));
  IDirect3DRMFrame3_AddVisual(far_one, U(n));
  IDirect3DRMFrame3_SetZbufferMode(near_one, 2);
  frame("the near one without depth, first");
  IDirect3DRMFrame3_SetZbufferMode(near_one, 0);
  IDirect3DRMFrame3_SetZbufferMode(f, 2);
  for (i = 0; i < 4; ++i) {
    IDirect3DRMFrame3_SetSortMode(f, i);
    wsprintfA(tag, "both without depth, sort %d", i);
    frame(tag);
  }
  IDirect3DRMFrame3_SetZbufferMode(near_one, 1);
  frame("the near one with depth, first");
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
  IDirect3DRMFrame3_SetSortMode(f, 0);
  IDirect3DRMFrame3_SetSceneFogColor(f, 0xff0000ff);
  IDirect3DRMFrame3_SetSceneFogParams(f, 0, 20, 1);
  IDirect3DRMFrame3_SetSceneFogEnable(f, TRUE);
  frame("fog on the body, the scene drawn");
  if (d) IDirect3DRMTexture3_Release(d);
  IDirect3DRMFrame3_DeleteVisual(near_one, U(m));
  IDirect3DRMFrame3_DeleteVisual(far_one, U(n));
}
/* What the first round left open. */
static void more(void) {
  static D3DRMMATRIX4D half = {{-1, 0, 0, 0}, {0, 1, 0, 0}, {0, 0, -1, 0}, {5, 0, 0, 1}};
  static const float range[][2] = {{15, 5}, {10, 10}, {5, 5}};
  IDirect3DRMFrame3 *s = third(scene), *lone = under(NULL);
  IDirect3DRMFrame2 *second = NULL;
  IDirect3DRM2 *older = NULL;
  IDirect3DRMMesh *m;
  D3DVECTOR x, y, from, to;
  DWORD i, method;
  HRESULT hr;
  char tag[60];
  /* A top that isn't at the scene's place. */
  tree();
  IDirect3DRMFrame3_AddTransform(top, D3DRMCOMBINE_REPLACE, half);
  line("position, null=%08lx", IDirect3DRMFrame3_SetPosition(b, NULL, 4, 5, 6)); where("b", b);
  line("position, top=%08lx", IDirect3DRMFrame3_SetPosition(b, top, 4, 5, 6)); where("b", b);
  line("orientation, null=%08lx", IDirect3DRMFrame3_SetOrientation(b, NULL, 0, 0, 1, 0, 1, 0)); where("b", b);
  line("orientation, top=%08lx", IDirect3DRMFrame3_SetOrientation(b, top, 0, 0, 1, 0, 1, 0)); where("b", b);
  hr = IDirect3DRMFrame3_GetOrientation(b, NULL, &x, &y); three("get", hr, &x, &y);
  IDirect3DRMFrame3_SetPosition(c, top, -3, 1, 10);
  for (i = 0; i < 3; ++i) {
    line("look at beside, null, %lu=%08lx", i, IDirect3DRMFrame3_LookAt(b, c, NULL, i)); where("b", b);
    line("look at beside, a, %lu=%08lx", i, IDirect3DRMFrame3_LookAt(b, c, a, i)); where("b", b);
  }
  from.x = 1; from.y = 2; from.z = 3;
  for (i = 0; i < 5; ++i) {
    IDirect3DRMFrame3 *r = i == 0 ? NULL : i == 1 ? top : i == 2 ? a : i == 3 ? b : c;
    hr = IDirect3DRMFrame3_TransformVectors(b, r, 1, &to, &from);
    IDirect3DRMFrame3_InverseTransformVectors(b, r, 1, &x, &from);
    three("vectors", hr, &to, &x);
  }
  /* Motion given in the space of a frame that turns after that. */
  tree();
  IDirect3DRMFrame3_SetPosition(b, a, 5, 10, 15);
  IDirect3DRMFrame3_SetRotation(b, c, 0, 1, 0, .25f);
  IDirect3DRMFrame3_SetVelocity(b, c, 1, 0, 0, TRUE);
  for (i = 0; i < 2; ++i) {
    hr = IDirect3DRMFrame3_GetVelocity(b, a, &x, FALSE);
    IDirect3DRMFrame3_GetVelocity(b, a, &y, TRUE);
    three("velocity, plain and with rotation", hr, &x, &y);
    IDirect3DRMFrame3_SetVelocity(b, c, 1, 0, 0, FALSE);
  }
  IDirect3DRMFrame3_AddTransform(c, D3DRMCOMBINE_REPLACE, half);
  IDirect3DRMFrame3_GetVelocity(b, c, &x, FALSE);
  IDirect3DRMFrame3_GetVelocity(b, a, &y, FALSE);
  three("the other frame turned", 0, &x, &y);
  line("move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where("b", b);
  IDirect3DRMFrame3_AddTransform(a, D3DRMCOMBINE_REPLACE, half);
  IDirect3DRMFrame3_GetVelocity(b, c, &x, FALSE);
  IDirect3DRMFrame3_GetVelocity(b, a, &y, FALSE);
  three("the parent turned", 0, &x, &y);
  line("move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where("b", b);
  /* A turn that isn't about the frame's own axis. */
  IDirect3DRMFrame3_SetOrientation(b, a, 1, 0, 0, 0, 1, 0);
  IDirect3DRMFrame3_SetRotation(b, a, 0, 0, 1, .5f);
  line("move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where("b", b);
  /* Methods. */
  IDirect3DRM3_QueryInterface(rm3, &IID_IDirect3DRM2, (void **)&older);
  if (older) IDirect3DRM2_CreateFrame(older, NULL, &second);
  method = 77;
  hr = IDirect3DRMFrame3_GetSceneFogMethod(lone, &method); line("new frame method=%08lx %lu", hr, method);
  if (second) { hr = IDirect3DRMFrame3_GetSceneFogMethod(third(second), &method); line("new second frame method=%08lx %lu", hr, method); }
  for (i = 1; i < 9; i *= 2) {
    hr = IDirect3DRMFrame3_SetSceneFogMethod(lone, i);
    IDirect3DRMFrame3_GetSceneFogMethod(lone, &method);
    line("method %lu=%08lx get=%lu", i, hr, method);
  }
  /* Ranges that go backwards or have no length. */
  m = square(1, 0, 0);
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMFrame3_SetSceneFogColor(s, 0xff00ff00);
  IDirect3DRMFrame3_SetSceneFogEnable(s, TRUE);
  for (i = 0; i < 9; ++i) {
    static const float z[] = {4, 10, 18};
    IDirect3DRMFrame3_SetSceneFogParams(s, range[i / 3][0], range[i / 3][1], 1);
    far_at(z[i % 3]);
    wsprintfA(tag, "fog range %d depth %d", i / 3, i % 3);
    frame(tag);
  }
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
  take(m);
  TRY("branches", branches());
}
static void reach(const char *tag, IDirect3DRMLight *l) {
  line("%s type=%lu range=%g constant=%g linear=%g quadratic=%g", tag, (DWORD)IDirect3DRMLight_GetType(l), IDirect3DRMLight_GetRange(l),
       IDirect3DRMLight_GetConstantAttenuation(l), IDirect3DRMLight_GetLinearAttenuation(l), IDirect3DRMLight_GetQuadraticAttenuation(l));
}
static void lights(void) {
  IDirect3DRMLight *l;
  IDirect3DRMMesh *m = square(3, 10, 0);
  static const float v[] = {5, 12, 0, -1};
  DWORD i;
  char tag[40];
  IDirect3DRMLightArray *all = NULL;
  IDirect3DRMFrame2_GetLights(scene, &all);
  while (all && IDirect3DRMLightArray_GetSize(all)) {
    IDirect3DRMLightArray_GetElement(all, 0, &l);
    IDirect3DRMFrame2_DeleteLight(scene, l);
    IDirect3DRMLight_Release(l);
    IDirect3DRMLightArray_Release(all);
    all = NULL;
    IDirect3DRMFrame2_GetLights(scene, &all);
  }
  l = light(D3DRMLIGHT_POINT, 1, 1, 1, scene);
  put(m);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
  reach("new", l);
  frame("point");
  for (i = 0; i < 4; ++i) {
    line("range %g=%08lx", v[i], IDirect3DRMLight_SetRange(l, v[i])); reach("get", l);
    wsprintfA(tag, "range %d", i); frame(tag);
  }
  IDirect3DRMLight_SetRange(l, 256);
  line("constant=%08lx", IDirect3DRMLight_SetConstantAttenuation(l, 2)); reach("get", l); frame("constant 2");
  line("linear=%08lx", IDirect3DRMLight_SetLinearAttenuation(l, .1f)); reach("get", l); frame("linear .1");
  line("quadratic=%08lx", IDirect3DRMLight_SetQuadraticAttenuation(l, .02f)); reach("get", l); frame("quadratic .02");
  line("constant=%08lx", IDirect3DRMLight_SetConstantAttenuation(l, 0)); reach("get", l); frame("constant 0");
  for (i = 0; i < 7; ++i) {
    line("type %lu=%08lx", i, IDirect3DRMLight_SetType(l, i)); reach("get", l);
    wsprintfA(tag, "type %d", i); frame(tag);
  }
  take(m);
}
#ifndef PLACES_PART
int WINAPI WinMain(HINSTANCE x, HINSTANCE y, LPSTR z, int w) {
  HRESULT hr;
  (void)x; (void)y; (void)z; (void)w;
  guard_start("C:\\PLACES.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# positions"); TRY("positions", positions());
    line("# turns"); TRY("turns", turns());
    line("# combine"); TRY("combine", combine());
    line("# looks"); TRY("looks", looks());
    line("# motion"); TRY("motion", motion());
    line("# vectors"); TRY("vectors", vectors());
    line("# modes"); TRY("modes", modes());
    line("# fog"); TRY("fog", fog());
    line("# order"); TRY("order", order());
    line("# more"); TRY("more", more());
    line("# lights"); TRY("lights", lights());
  }
  line("done");
  ExitProcess(0);
}
#endif
