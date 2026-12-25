/* The corners that places.c leaves open on Windows 98 SE: other cameras,
   methods and depths for the fog, the order with the far one first,
   references that are turned, flat or the frame itself, frames that lost
   their parent, null pointers, and the two older interfaces. */
#define PLACES_PART
#include "places.c"

static const D3DRMMATRIX4D turned = {{.6f, 0, -.8f, 0}, {0, 1, 0, 0}, {.8f, 0, .6f, 0}, {5, 1, 2, 1}};
static const D3DRMMATRIX4D stretched = {{0, 3, 0, 0}, {-3, 0, 0, 0}, {0, 0, 3, 0}, {-2, 4, 1, 1}};
static const D3DRMMATRIX4D flat = {{0, 2, 0, 0}, {-2, 0, 0, 0}, {0, 0, 0, 0}, {1, 2, 3, 1}};
static void replace(IDirect3DRMFrame3 *f, const D3DRMMATRIX4D m) {
  D3DRMMATRIX4D copy;
  memcpy(copy, m, sizeof copy);
  IDirect3DRMFrame3_AddTransform(f, D3DRMCOMBINE_REPLACE, copy);
}
/* places.c's tree, with every frame turned and stretched another way. */
static void bent_tree(void) {
  tree();
  replace(top, turned);
  replace(c, stretched);
  IDirect3DRMFrame3_SetPosition(b, a, 4, 5, 6);
  IDirect3DRMFrame3_AddRotation(b, D3DRMCOMBINE_BEFORE, 1, 2, 3, .7f);
}
static IDirect3DRMFrame3 *by(int k) { return k == 0 ? NULL : k == 1 ? top : k == 2 ? a : k == 3 ? b : c; }

/* The samples of a column of the back buffer, from the top. */
static void column(const char *tag) {
  DDSURFACEDESC s;
  HRESULT hr = IDirect3DRMViewport_Clear(view);
  int i;
  if (!hr) hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (hr) line("render=%08lx", hr);
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  while (IDirectDrawSurface_GetBltStatus(back, DDGBS_ISBLTDONE) == DDERR_WASSTILLDRAWING) {}
  Sleep(200);
  hr = IDirectDrawSurface_Lock(back, NULL, &s, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
  if (hr) { line("%s lock=%08lx", tag, hr); return; }
  fprintf(out, "%s", tag);
  for (i = 0; i < 24; ++i)
    fprintf(out, " %04x", *(unsigned short *)((char *)s.lpSurface + (10 + 20 * i) * s.lPitch + 320 * 2));
  fputc('\n', out);
  IDirectDrawSurface_Unlock(back, NULL);
  out_flush();
}
static void fog_states(const char *tag) {
  static const DWORD s[] = {9, 28, 29, 34, 35, 36, 37, 38};
  unsigned i;
  fprintf(out, "%s", tag);
  for (i = 0; i < 8; ++i) {
    DWORD v = 0;
    IDirect3DDevice2_GetRenderState(dev, s[i], &v);
    fprintf(out, " %lu:%lx", s[i], v);
  }
  fputc('\n', out);
  out_flush();
}
/* A floor from near the camera to far away, whose top is far. */
static IDirect3DRMMesh *slope(void) {
  IDirect3DRMMesh *m = square(1, 0, 0);
  D3DRMVERTEX v[4];
  int i;
  IDirect3DRMMesh_GetVertices(m, 0, 0, 4, v);
  for (i = 0; i < 4; ++i) {
    float z = i < 2 ? 40 : 2;
    v[i].position.z = z;
    v[i].position.x = (i == 1 || i == 2 ? .5f : -.5f) * z;
    v[i].position.y = (i < 2 ? .37f : -.37f) * z;
  }
  IDirect3DRMMesh_SetVertices(m, 0, 0, 4, v);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  return m;
}
static IDirect3DRMFrame3 *fog_on(void) {
  IDirect3DRMFrame3 *s = third(scene);
  IDirect3DRMFrame3_SetSceneFogColor(s, 0xff00ff00);
  IDirect3DRMFrame3_SetSceneFogMode(s, 0);
  IDirect3DRMFrame3_SetSceneFogMethod(s, 4);
  IDirect3DRMFrame3_SetSceneFogParams(s, 5, 15, 1);
  IDirect3DRMFrame3_SetSceneFogEnable(s, TRUE);
  return s;
}
static void fogs(void) {
  static const DWORD method[] = {1, 2, 4};
  static const float density[] = {1, .05f};
  static const float depth[] = {7.5f, 12.5f};
  IDirect3DRMFrame3 *s;
  IDirect3DRMMesh *m = square(1, 0, 0), *n = slope();
  int i, k, j, mode;
  char tag[90];
  light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMViewport_SetBack(view, 80);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  s = fog_on();
  for (i = 0; i < 3; ++i) {
    IDirect3DRMFrame3_SetSceneFogMethod(s, method[i]);
    for (mode = 0; mode < 6; ++mode) {
      IDirect3DRMFrame3_SetSceneFogMode(s, mode);
      for (k = 0; k < 2; ++k) {
        IDirect3DRMFrame3_SetSceneFogParams(s, 5, 15, density[k]);
        put(m);
        for (j = 0; j < 2; ++j) {
          far_at(depth[j]);
          wsprintfA(tag, "method %lu mode %d density %d depth %d", method[i], mode, k, j);
          frame(tag);
        }
        IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
        place(body, 0, 0, 0, 1, 0);
        put(n);
        wsprintfA(tag, "slope, method %lu mode %d density %d", method[i], mode, k);
        column(tag);
        fog_states(" states");
        IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)n);
      }
    }
  }
  /* A table that the program chose itself. */
  s = fog_on();
  put(n);
  for (i = 0; i < 4; ++i) {
    static const float sided[] = {30, 60, .01f};
    IDirect3DDevice2_SetRenderState(dev, 35, i);
    IDirect3DDevice2_SetRenderState(dev, 34, 0xffffff);
    IDirect3DDevice2_SetRenderState(dev, 36, bits(sided[0]));
    IDirect3DDevice2_SetRenderState(dev, 37, bits(sided[1]));
    IDirect3DDevice2_SetRenderState(dev, 38, bits(sided[2]));
    fog_states("table before");
    column("slope, the program's table");
    fog_states("table after");
  }
  IDirect3DDevice2_SetRenderState(dev, 35, 0);
  /* Backwards, on both sides of the start. */
  IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)n);
  put(m);
  IDirect3DRMFrame3_SetSceneFogParams(s, 15, 5, 1);
  for (i = 0; i < 6; ++i) {
    static const float z[] = {5.5f, 9, 11, 14.5f, 15.5f, 17};
    far_at(z[i]);
    wsprintfA(tag, "fog from 15 to 5, depth %d", i);
    frame(tag);
  }
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
  take(m);
  IDirect3DRMMesh_Release(n);
}
static void cameras(void) {
  static D3DRMMATRIX4D t = {{2, 0, 0, 0}, {0, 2, 0, 0}, {0, 0, 2, 0}, {0, 0, 0, 1}};
  IDirect3DRMFrame3 *s = fog_on();
  IDirect3DRMMesh *m = square(3, 0, 0);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  put(m);
  place(body, 0, 0, 10, 1, 0);
  frame("camera at the origin");
  place(cam, 0, 0, 3, 1, 0); frame("camera at 3");
  place(cam, 0, 0, -3, 1, 0); frame("camera at -3");
  place(cam, 0, 0, -20, 1, 0); IDirect3DRMFrame3_SetSceneFogParams(s, 25, 35, 1); frame("camera at -20, fog 25 to 35");
  IDirect3DRMFrame3_SetSceneFogParams(s, 5, 15, 1);
  /* It looks along the x axis, with the square turned to it. */
  place(cam, 0, 0, 0, 0, 1);
  place(body, 10, 0, 0, 0, 1); frame("camera turned, the square 10 along x");
  place(body, 7, 0, 0, 0, 1); frame("camera turned, the square 7 along x");
  place(body, 0, 0, 10, 1, 0);
  place(cam, 0, 0, 0, .8f, .6f); frame("camera turned a little");
  IDirect3DRMFrame2_AddTransform(cam, D3DRMCOMBINE_REPLACE, t); frame("camera of twice the size");
  t[0][0] = t[1][1] = t[2][2] = .5f;
  IDirect3DRMFrame2_AddTransform(cam, D3DRMCOMBINE_REPLACE, t); frame("camera of half the size");
  place(cam, 0, 0, 0, 1, 0); frame("camera back");
  /* Whose fog and depth mode count for a part of a scene. */
  {
    IDirect3DRMFrame3 *f = third(body);
    int i;
    IDirect3DRMFrame3_SetSceneFogColor(f, 0xffffffff);
    IDirect3DRMFrame3_SetSceneFogParams(f, 8, 12, 1);
    for (i = 0; i < 4; ++i) {
      HRESULT hr;
      IDirect3DRMFrame3_SetSceneFogEnable(s, i & 1);
      IDirect3DRMFrame3_SetSceneFogEnable(f, i >> 1);
      IDirect3DRMViewport_Clear(view);
      hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)body);
      line("part, fog of the scene %d, of the part %d=%08lx", i & 1, i >> 1, hr);
      sample(" part");
      frame(" all");
    }
    IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
    IDirect3DRMFrame3_SetSceneFogEnable(f, FALSE);
    for (i = 0; i < 9; ++i) {
      IDirect3DRMMesh *n = square(8, 15, 0);
      HRESULT hr;
      IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
      put(n);
      IDirect3DRMFrame3_SetZbufferMode(s, i % 3);
      IDirect3DRMFrame3_SetZbufferMode(f, i / 3);
      IDirect3DRMViewport_Clear(view);
      hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)body);
      line("part, depth of the scene %d, of the part %d=%08lx", i % 3, i / 3, hr);
      sample(" part");
      take(n);
    }
    IDirect3DRMFrame3_SetZbufferMode(s, 0);
    IDirect3DRMFrame3_SetZbufferMode(f, 0);
  }
  take(m);
}
/* The far one first and last, in frames of different depths too. */
static void orders(void) {
  IDirect3DRMMesh *m = square(2, 0, 0), *n = square(8, 0, 0);
  IDirect3DRMFrame3 *f = third(body), *s = third(scene), *one, *two;
  int i, z, first;
  char tag[80];
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  place(body, 0, 0, 0, 1, 0);
  for (first = 0; first < 2; ++first) {
    one = under(f); two = under(f);
    IDirect3DRMFrame3_SetPosition(one, f, 0, 0, first ? 20 : 10);
    IDirect3DRMFrame3_SetPosition(two, f, 0, 0, first ? 10 : 20);
    IDirect3DRMFrame3_AddVisual(one, U(first ? n : m));
    IDirect3DRMFrame3_AddVisual(two, U(first ? m : n));
    for (z = 0; z < 7; ++z)
      for (i = 0; i < 6; ++i) {
        IDirect3DRMFrame3_SetZbufferMode(f, z);
        IDirect3DRMFrame3_SetSortMode(f, i);
        IDirect3DRMFrame3_SetSortMode(s, i);
        wsprintfA(tag, "frames, %s first, z %d sort %d", first ? "far" : "near", z, i);
        frame(tag);
      }
    IDirect3DRMFrame3_DeleteChild(f, one);
    IDirect3DRMFrame3_DeleteChild(f, two);
  }
  IDirect3DRMMesh_Release(m); IDirect3DRMMesh_Release(n);
  m = square(2, 10, 0); n = square(8, 20, 0);
  IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
  put(n); put(m);
  IDirect3DRMFrame3_SetZbufferMode(f, 2);
  for (i = 0; i < 6; ++i) {
    IDirect3DRMFrame3_SetSortMode(f, i);
    IDirect3DRMFrame3_SetSortMode(s, i);
    wsprintfA(tag, "meshes, far first, z 2 sort %d", i);
    frame(tag);
  }
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
  IDirect3DRMFrame3_SetSortMode(f, 0);
  IDirect3DRMFrame3_SetSortMode(s, 0);
  take(m); take(n);
}
/* Fog on other looks: a texture, a see-through group, a material, and a
   texture that is a visual itself. */
static void looks_in_fog(void) {
  IDirect3DRMFrame3 *s = fog_on();
  IDirect3DRMMesh *m = square(3, 0, 0);
  IDirect3DRMTexture2 *t = NULL;
  IDirect3DRMMaterial *k = NULL;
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
  line("texture=%08lx", IDirect3DRM2_CreateTexture(rm, &image, (void *)&t));
  IDirect3DRMFrame3_SetSceneFogColor(s, 0xffff00ff);
  put(m);
  place(body, 0, 0, 10, 1, 0);
  for (i = 0; i < 2; ++i) {
    IDirect3DRMFrame3_SetSceneFogEnable(s, i);
    line("# fog %d", i);
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xff808080); frame("plain");
    IDirect3DRMMesh_SetGroupColor(m, 0, 0x80808080); frame("see-through");
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
    IDirect3DRMMesh_SetGroupTexture(m, 0, (IDirect3DRMTexture *)t); frame("textured");
    IDirect3DRMMesh_SetGroupColor(m, 0, 0x80ffffff); frame("textured, see-through");
    IDirect3DRMMesh_SetGroupTexture(m, 0, NULL);
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xff404040);
    if (!k) { IDirect3DRM2_CreateMaterial(rm, 10, &k); IDirect3DRMMaterial_SetEmissive(k, 0, .5f, 0); }
    IDirect3DRMMesh_SetGroupMaterial(m, 0, k); frame("material");
    {
      IDirect3DRMLight *l = light(D3DRMLIGHT_DIRECTIONAL, .5f, .5f, .5f, scene);
      frame("material with a highlight");
      IDirect3DRMFrame2_DeleteLight(scene, l);
      IDirect3DRMLight_Release(l);
    }
    IDirect3DRMMesh_SetGroupMaterial(m, 0, NULL);
    IDirect3DRMMesh_SetGroupColor(m, 0, 0xffffffff);
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)m);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t); frame("decal");
    t->lpVtbl->SetDecalScale(t, FALSE);
    frame("decal of its own size");
    t->lpVtbl->SetDecalScale(t, TRUE);
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t);
    put(m);
  }
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
  take(m);
}
static void turned_references(void) {
  D3DVECTOR x, y, from = {1, 2, 3};
  D3DRMQUATERNION q;
  float angle = 0;
  int k, n;
  char tag[60];
  bent_tree();
  where("top", top); where("a", a); where("b", b); where("c", c);
  for (k = 0; k < 5; ++k) {
    HRESULT hr;
    memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
    hr = IDirect3DRMFrame3_GetOrientation(b, by(k), &x, &y);
    wsprintfA(tag, "get orientation by %d", k); three(tag, hr, &x, &y);
    hr = IDirect3DRMFrame3_GetPosition(b, by(k), &x);
    wsprintfA(tag, "get position by %d", k); three(tag, hr, &x, &x);
  }
  for (k = 0; k < 5; ++k) {
    bent_tree();
    line("set position by %d=%08lx", k, IDirect3DRMFrame3_SetPosition(b, by(k), 1, 2, 3)); where("b", b);
    bent_tree();
    line("set orientation by %d=%08lx", k, IDirect3DRMFrame3_SetOrientation(b, by(k), 1, 2, 3, 0, 1, 0)); where("b", b);
    for (n = 0; n < 4; ++n) {
      static const float qs[][4] = {{.8f, .6f, 0, 0}, {2, 0, 1, 0}, {1, 1, 1, 1}, {0, 0, 0, 0}};
      q.s = qs[n][0]; q.v.x = qs[n][1]; q.v.y = qs[n][2]; q.v.z = qs[n][3];
      if (n && k != 2) continue;
      bent_tree();
      line("set quaternion %d by %d=%08lx", n, k, IDirect3DRMFrame3_SetQuaternion(b, by(k), &q)); where("b", b);
    }
    for (n = 0; n < 3; ++n) {
      bent_tree();
      line("look at by %d, constraint %d=%08lx", k, n, IDirect3DRMFrame3_LookAt(b, c, by(k), n)); where("b", b);
    }
    /* A turning reference, its motion and what the flag adds. */
    for (n = 0; n < 2; ++n) {
      HRESULT h1, h2;
      bent_tree();
      IDirect3DRMFrame3_SetRotation(top, NULL, 0, 1, 0, .3f);
      IDirect3DRMFrame3_SetRotation(a, top, 1, 0, 0, .5f);
      IDirect3DRMFrame3_SetRotation(c, top, 0, 0, 1, .7f);
      IDirect3DRMFrame3_SetVelocity(a, top, 1, 1, 0, FALSE);
      h1 = IDirect3DRMFrame3_SetVelocity(b, by(k), 1, 2, 3, n);
      h2 = IDirect3DRMFrame3_SetRotation(b, by(k), 2, 1, 0, .25f);
      line("set velocity and rotation by %d, flag %d=%08lx %08lx", k, n, h1, h2);
      IDirect3DRMFrame3_GetVelocity(b, a, &x, FALSE); IDirect3DRMFrame3_GetVelocity(b, a, &y, TRUE);
      three(" velocity by a", 0, &x, &y);
      for (h1 = 0; h1 < 2; ++h1) {
        memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
        h2 = IDirect3DRMFrame3_GetVelocity(b, by(k), &x, h1);
        IDirect3DRMFrame3_GetRotation(b, by(k), &y, &angle);
        wsprintfA(tag, " velocity, flag %d, and rotation by itself", h1); three(tag, h2, &x, &y);
      }
      line(" move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where(" b", b);
    }
    memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
    bent_tree();
    n = IDirect3DRMFrame3_TransformVectors(b, by(k), 1, &x, &from);
    IDirect3DRMFrame3_InverseTransformVectors(b, by(k), 1, &y, &from);
    wsprintfA(tag, "vectors by %d", k); three(tag, n, &x, &y);
  }
}
/* What a read of the parent, a Render or nothing changes for the motion
   that is read after the parent turned. */
static void motion_read(int how, int whose) {
  D3DVECTOR x, y;
  D3DRMMATRIX4D m;
  float angle;
  char tag[60];
  bent_tree();
  IDirect3DRMFrame3_SetVelocity(b, a, 1, 2, 3, FALSE);
  IDirect3DRMFrame3_SetRotation(b, a, 2, 1, 0, .25f);
  replace(whose ? top : a, stretched);
  if (whose == 2) replace(a, turned);
  if (how == 1) IDirect3DRMFrame3_GetTransform(a, NULL, m);
  if (how == 2) IDirect3DRMFrame3_GetTransform(b, NULL, m);
  if (how == 3) IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (how == 4) IDirect3DRMFrame3_GetPosition(a, NULL, &x);
  if (how == 5) IDirect3DRMFrame3_GetTransform(top, NULL, m);
  IDirect3DRMFrame3_GetVelocity(b, NULL, &x, FALSE);
  IDirect3DRMFrame3_GetRotation(b, NULL, &y, &angle);
  wsprintfA(tag, "motion after change %d, read %d", whose, how); three(tag, 0, &x, &y);
}
static void parents(void) {
  D3DVECTOR x, y;
  float angle;
  D3DRMQUATERNION q = {.8f, {.6f, 0, 0}};
  int i;
  char tag[60];
  /* Motion when the frame gets another parent. */
  for (i = 0; i < 3; ++i) {
    HRESULT hr;
    bent_tree();
    IDirect3DRMFrame3_SetVelocity(b, a, 1, 2, 3, FALSE);
    IDirect3DRMFrame3_SetRotation(b, a, 2, 1, 0, .25f);
    hr = i == 0 ? IDirect3DRMFrame3_AddChild(c, b) : i == 1 ? IDirect3DRMFrame3_DeleteChild(a, b) : IDirect3DRMFrame3_AddChild(top, b);
    IDirect3DRMFrame3_GetVelocity(b, NULL, &x, FALSE);
    IDirect3DRMFrame3_GetRotation(b, NULL, &y, &angle);
    wsprintfA(tag, "motion, other parent %d", i); three(tag, hr, &x, &y);
    where(" b", b);
    line(" move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where(" b", b);
  }
  /* A frame that lost its parent, moved or not since. */
  for (i = 0; i < 14; ++i) {
    HRESULT hr = 0;
    bent_tree();
    IDirect3DRMFrame3_AddRef(b);
    IDirect3DRMFrame3_DeleteChild(a, b);
    if (i >= 7) IDirect3DRMFrame3_AddTranslation(b, D3DRMCOMBINE_AFTER, 0, 0, 1);
    where("orphan", b);
    IDirect3DRMFrame3_SetVelocity(b, NULL, 1, 2, 3, FALSE);
    switch (i % 7) {
      case 0: hr = IDirect3DRMFrame3_SetPosition(b, NULL, 1, 2, 3); break;
      case 1: hr = IDirect3DRMFrame3_SetOrientation(b, NULL, 1, 2, 3, 0, 1, 0); break;
      case 2: hr = IDirect3DRMFrame3_SetQuaternion(b, NULL, &q); break;
      case 3: hr = IDirect3DRMFrame3_LookAt(b, c, NULL, 0); break;
      case 4: hr = IDirect3DRMFrame3_Move(b, 1); break;
      case 5: hr = IDirect3DRMFrame3_SetPosition(b, c, 1, 2, 3); break;
      case 6: hr = IDirect3DRMFrame3_AddTranslation(b, D3DRMCOMBINE_AFTER, 0, 0, 1); break;
    }
    line(" call %d=%08lx", i, hr); where(" b", b);
  }
  /* A frame squeezed flat above, or as the reference. */
  for (i = 0; i < 9; ++i) {
    HRESULT hr = 0;
    IDirect3DRMFrame3 *r = i < 4 ? NULL : i < 8 ? c : a;
    bent_tree();
    replace(i < 4 || i == 8 ? a : c, flat);
    memset(&x, 0, sizeof x); memset(&y, 0, sizeof y);
    switch (i % 4) {
      case 0: hr = IDirect3DRMFrame3_SetPosition(b, r, 1, 2, 3); break;
      case 1: hr = IDirect3DRMFrame3_SetOrientation(b, r, 1, 2, 3, 0, 1, 0); break;
      case 2: hr = IDirect3DRMFrame3_SetVelocity(b, r, 1, 2, 3, FALSE); break;
      case 3: hr = IDirect3DRMFrame3_TransformVectors(b, r, 1, &x, &x); break;
    }
    line("flat %d=%08lx", i, hr); where(" b", b);
    hr = IDirect3DRMFrame3_GetVelocity(b, r, &x, FALSE);
    IDirect3DRMFrame3_GetOrientation(b, r, &y, &y); three(" get", hr, &x, &y);
    { D3DRMMATRIX4D m; memset(m, 0, sizeof m); IDirect3DRMFrame3_GetTransform(b, a, m); floats(" by a", (float *)m, 4, 4); }
  }
}
/* Which calls bring the place of a camera that moved up to date. */
static void seen(void) {
  static const char *const what[] = {"nothing", "SetPosition", "SetOrientation", "GetOrientation", "SetQuaternion", "LookAt", "SetVelocity",
    "GetVelocity", "SetRotation", "GetRotation", "Move", "Move without motion", "AddRotation", "AddScale", "TransformVectors",
    "LookAt of another at it", "reference of SetPosition", "reference of SetVelocity", "reference of GetVelocity", "SetSortMode", "SetZbufferMode", "LookAt of another by it", "GetTransform"};
  D3DRMQUATERNION q = {1, {0, 0, 0}};
  IDirect3DRMFrame3 *f = third(cam), *o = under(third(scene));
  int i;
  for (i = 0; i < 23; ++i) {
    D3DVECTOR p = {0, 0, 10}, x, y;
    D3DRMVECTOR4D to;
    D3DRMMATRIX4D m;
    float angle;
    HRESULT hr = 0;
    place(cam, 0, 0, 0, 1, 0);
    IDirect3DRMFrame3_GetTransform(f, NULL, m);
    IDirect3DRMFrame3_SetVelocity(f, NULL, 0, 0, 0, FALSE);
    IDirect3DRMFrame3_GetTransform(f, NULL, m);
    place(cam, 2, 1, 0, 1, 0);
    switch (i) {
      case 1: hr = IDirect3DRMFrame3_SetPosition(f, NULL, 3, 1, 0); break;
      case 2: hr = IDirect3DRMFrame3_SetOrientation(f, NULL, 0, 0, 1, 0, 1, 0); break;
      case 3: hr = IDirect3DRMFrame3_GetOrientation(f, NULL, &x, &y); break;
      case 4: hr = IDirect3DRMFrame3_SetQuaternion(f, NULL, &q); break;
      case 5: hr = IDirect3DRMFrame3_LookAt(f, o, NULL, 0); break;
      case 6: hr = IDirect3DRMFrame3_SetVelocity(f, NULL, 1, 0, 0, FALSE); break;
      case 7: hr = IDirect3DRMFrame3_GetVelocity(f, NULL, &x, FALSE); break;
      case 8: hr = IDirect3DRMFrame3_SetRotation(f, NULL, 0, 1, 0, 0); break;
      case 9: hr = IDirect3DRMFrame3_GetRotation(f, NULL, &x, &angle); break;
      case 10: IDirect3DRMFrame3_SetVelocity(f, NULL, 1, 0, 0, FALSE); hr = IDirect3DRMFrame3_Move(f, 1); break;
      case 11: hr = IDirect3DRMFrame3_Move(f, 1); break;
      case 12: hr = IDirect3DRMFrame3_AddRotation(f, D3DRMCOMBINE_BEFORE, 0, 1, 0, .1f); break;
      case 13: hr = IDirect3DRMFrame3_AddScale(f, D3DRMCOMBINE_BEFORE, 1, 1, 1); break;
      case 14: hr = IDirect3DRMFrame3_TransformVectors(f, NULL, 1, &x, &p); break;
      case 15: hr = IDirect3DRMFrame3_LookAt(o, f, NULL, 0); break;
      case 16: hr = IDirect3DRMFrame3_SetPosition(o, f, 1, 1, 1); break;
      case 17: hr = IDirect3DRMFrame3_SetVelocity(o, f, 1, 1, 1, FALSE); break;
      case 18: hr = IDirect3DRMFrame3_GetVelocity(o, f, &x, FALSE); break;
      case 19: hr = IDirect3DRMFrame3_SetSortMode(f, 1); break;
      case 20: hr = IDirect3DRMFrame3_SetZbufferMode(f, 0); break;
      case 21: hr = IDirect3DRMFrame3_LookAt(o, third(scene), f, 0); break;
      case 22: hr = IDirect3DRMFrame3_GetTransform(f, NULL, m); break;
    }
    memset(&to, 0, sizeof to);
    IDirect3DRMViewport_Transform(view, &to, &p);
    line("seen after %s=%08lx %08lx %08lx %08lx %08lx", what[i], hr, bits(to.x), bits(to.y), bits(to.z), bits(to.w));
  }
  place(cam, 0, 0, 0, 1, 0);
}
static void nulls(void) {
  D3DVECTOR x = {1, 2, 3};
  float f = 7, g = 8, h = 9;
  IDirect3DRMFrame3 *s = third(scene);
  bent_tree();
  TRY("get rotation, no axis", LOG("get rotation, no axis=%08lx %08lx", IDirect3DRMFrame3_GetRotation(b, a, NULL, &f), bits(f)));
  TRY("get rotation, no angle", LOG("get rotation, no angle=%08lx %08lx", IDirect3DRMFrame3_GetRotation(b, a, &x, NULL), bits(x.x)));
  TRY("get velocity, null", LOG("get velocity, null=%08lx", IDirect3DRMFrame3_GetVelocity(b, a, NULL, FALSE)));
  TRY("set quaternion, null", LOG("set quaternion, null=%08lx", IDirect3DRMFrame3_SetQuaternion(b, a, NULL)));
  TRY("get orientation, no direction", LOG("get orientation, no direction=%08lx", IDirect3DRMFrame3_GetOrientation(b, a, NULL, &x)));
  TRY("get orientation, no up", LOG("get orientation, no up=%08lx", IDirect3DRMFrame3_GetOrientation(b, a, &x, NULL)));
  TRY("vectors, no output", LOG("vectors, no output=%08lx", IDirect3DRMFrame3_TransformVectors(b, a, 1, NULL, &x)));
  TRY("vectors, no input", LOG("vectors, no input=%08lx", IDirect3DRMFrame3_TransformVectors(b, a, 1, &x, NULL)));
  TRY("vectors back, no output", LOG("vectors back, no output=%08lx", IDirect3DRMFrame3_InverseTransformVectors(b, a, 1, NULL, &x)));
  TRY("vectors, none and null", LOG("vectors, none and null=%08lx", IDirect3DRMFrame3_TransformVectors(b, a, 0, NULL, NULL)));
  TRY("vectors, the frame itself, none", LOG("vectors, the frame itself, none=%08lx", IDirect3DRMFrame3_TransformVectors(b, b, 0, &x, &x)));
  TRY("fog params, no start", LOG("fog params, no start=%08lx %08lx %08lx", IDirect3DRMFrame3_GetSceneFogParams(s, NULL, &g, &h), bits(g), bits(h)));
  g = 8; h = 9;
  TRY("fog params, no end", LOG("fog params, no end=%08lx %08lx %08lx", IDirect3DRMFrame3_GetSceneFogParams(s, &f, NULL, &h), bits(f), bits(h)));
  TRY("fog params, no density", LOG("fog params, no density=%08lx %08lx %08lx", IDirect3DRMFrame3_GetSceneFogParams(s, &f, &g, NULL), bits(f), bits(g)));
  TRY("fog method, null", LOG("fog method, null=%08lx", IDirect3DRMFrame3_GetSceneFogMethod(s, NULL)));
  TRY("look at, no target", LOG("look at, no target=%08lx", IDirect3DRMFrame3_LookAt(b, NULL, a, 0)));
}
/* The same calls through the first and the second interface. */
static void older(void) {
  static const float turn[][3] = {{1, 2, 3}, {0, 1, 0}};
  IDirect3DRMFrame *f1 = NULL, *a1 = NULL;
  IDirect3DRMFrame2 *f2 = NULL, *a2 = NULL;
  IDirect3DRMFrame *lone = NULL;
  IDirect3DRMFrame3 *made;
  D3DVECTOR x, y;
  D3DRMQUATERNION q = {.8f, {.6f, 0, 0}};
  DWORD method = 77;
  float angle = 0;
  HRESULT hr;
  bent_tree();
  IDirect3DRMFrame3_QueryInterface(b, &IID_IDirect3DRMFrame, (void **)&f1);
  IDirect3DRMFrame3_QueryInterface(a, &IID_IDirect3DRMFrame, (void **)&a1);
  IDirect3DRMFrame3_QueryInterface(b, &IID_IDirect3DRMFrame2, (void **)&f2);
  IDirect3DRMFrame3_QueryInterface(a, &IID_IDirect3DRMFrame2, (void **)&a2);
#define BOTH(tag, one, two) \
  bent_tree(); \
  IDirect3DRMFrame3_QueryInterface(b, &IID_IDirect3DRMFrame, (void **)&f1); IDirect3DRMFrame3_QueryInterface(a, &IID_IDirect3DRMFrame, (void **)&a1); \
  line("first, " tag "=%08lx", one); where(" b", b); \
  bent_tree(); \
  IDirect3DRMFrame3_QueryInterface(b, &IID_IDirect3DRMFrame2, (void **)&f2); IDirect3DRMFrame3_QueryInterface(a, &IID_IDirect3DRMFrame2, (void **)&a2); \
  line("second, " tag "=%08lx", two); where(" b", b);
  BOTH("position", IDirect3DRMFrame_SetPosition(f1, a1, 1, 2, 3), IDirect3DRMFrame2_SetPosition(f2, (void *)a2, 1, 2, 3))
  BOTH("orientation", IDirect3DRMFrame_SetOrientation(f1, a1, turn[0][0], turn[0][1], turn[0][2], turn[1][0], turn[1][1], turn[1][2]),
       IDirect3DRMFrame2_SetOrientation(f2, (void *)a2, turn[0][0], turn[0][1], turn[0][2], turn[1][0], turn[1][1], turn[1][2]))
  BOTH("look at", IDirect3DRMFrame_LookAt(f1, a1, NULL, 0), IDirect3DRMFrame2_LookAt(f2, (void *)a2, NULL, 0))
  BOTH("translation", IDirect3DRMFrame_AddTranslation(f1, 1, 1, 2, 3), IDirect3DRMFrame2_AddTranslation(f2, 1, 1, 2, 3))
  BOTH("scale", IDirect3DRMFrame_AddScale(f1, 1, 1, 2, 3), IDirect3DRMFrame2_AddScale(f2, 1, 1, 2, 3))
  BOTH("rotation", IDirect3DRMFrame_AddRotation(f1, 1, 1, 2, 3, .5f), IDirect3DRMFrame2_AddRotation(f2, 1, 1, 2, 3, .5f))
  BOTH("velocity and move", (IDirect3DRMFrame_SetVelocity(f1, a1, 1, 2, 3, FALSE), IDirect3DRMFrame_Move(f1, 1)),
       (IDirect3DRMFrame2_SetVelocity(f2, (void *)a2, 1, 2, 3, FALSE), IDirect3DRMFrame2_Move(f2, 1)))
  BOTH("turn and move", (IDirect3DRMFrame_SetRotation(f1, a1, 1, 2, 3, .5f), IDirect3DRMFrame_Move(f1, 1)),
       (IDirect3DRMFrame2_SetRotation(f2, (void *)a2, 1, 2, 3, .5f), IDirect3DRMFrame2_Move(f2, 1)))
  line("second, quaternion=%08lx", IDirect3DRMFrame2_SetQuaternion(f2, (void *)a2, &q)); where(" b", b);
  hr = IDirect3DRMFrame_GetOrientation(f1, a1, &x, &y); three("first, get orientation", hr, &x, &y);
  hr = IDirect3DRMFrame2_GetOrientation(f2, (void *)a2, &x, &y); three("second, get orientation", hr, &x, &y);
  hr = IDirect3DRMFrame2_GetVelocity(f2, (void *)a2, &x, FALSE);
  IDirect3DRMFrame2_GetRotation(f2, (void *)a2, &y, &angle); three("second, motion", hr, &x, &y);
  LOG("first, modes=%08lx %lu %08lx %lu", IDirect3DRMFrame_SetSortMode(f1, 2), IDirect3DRMFrame_GetSortMode(f1), IDirect3DRMFrame_SetZbufferMode(f1, 1), IDirect3DRMFrame_GetZbufferMode(f1));
  LOG("second, modes=%08lx %lu %08lx %lu", IDirect3DRMFrame2_SetSortMode(f2, 2), IDirect3DRMFrame2_GetSortMode(f2), IDirect3DRMFrame2_SetZbufferMode(f2, 1), IDirect3DRMFrame2_GetZbufferMode(f2));
  LOG("first, fog=%08lx %08lx %08lx %08lx", IDirect3DRMFrame_SetSceneFogEnable(f1, TRUE), IDirect3DRMFrame_SetSceneFogColor(f1, 0x12345678), IDirect3DRMFrame_SetSceneFogMode(f1, 3), IDirect3DRMFrame_SetSceneFogParams(f1, 2, 3, 4));
  LOG(" get=%lu %08lx %lu", IDirect3DRMFrame_GetSceneFogEnable(f1), IDirect3DRMFrame_GetSceneFogColor(f1), IDirect3DRMFrame_GetSceneFogMode(f1));
  hr = IDirect3DRM_CreateFrame(rm1, NULL, &lone);
  if (!hr) {
    IDirect3DRMFrame_QueryInterface(lone, &IID_IDirect3DRMFrame3, (void **)&made);
    hr = IDirect3DRMFrame3_GetSceneFogMethod(made, &method);
    line("the first root's frame, fog method=%08lx %lu", hr, method);
  }
}
#ifndef CORNERS_PART
int WINAPI WinMain(HINSTANCE x, HINSTANCE y, LPSTR z, int w) {
  HRESULT hr;
  int i, k;
  (void)x; (void)y; (void)z; (void)w;
  guard_start("C:\\CORNERS.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# references"); TRY("references", turned_references());
    line("# reads");
    for (k = 0; k < 3; ++k) for (i = 0; i < 6; ++i) TRY("reads", motion_read(i, k));
    line("# parents"); TRY("parents", parents());
    line("# seen"); TRY("seen", seen());
    line("# nulls"); TRY("nulls", nulls());
    line("# older"); TRY("older", older());
    line("# fogs"); TRY("fogs", fogs());
    line("# cameras"); TRY("cameras", cameras());
    line("# orders"); TRY("orders", orders());
    line("# looks in fog"); TRY("looks in fog", looks_in_fog());
  }
  line("done");
  ExitProcess(0);
}
#endif
