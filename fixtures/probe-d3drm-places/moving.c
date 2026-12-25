/* References and parents that move themselves, the frame's own space, what
   the sort mode measures, frames among visuals, decals of several sizes,
   and blended groups in the fog, on Windows 98 SE. */
#define REST_PART
#include "rest.c"

/* corners.c's tree, with everything moving and turning. */
static void moving_tree(int turning) {
  bent_tree();
  IDirect3DRMFrame3_SetVelocity(top, NULL, .5f, 0, .25f, FALSE);
  IDirect3DRMFrame3_SetVelocity(a, top, 1, 1, 0, FALSE);
  IDirect3DRMFrame3_SetVelocity(c, top, 0, -1, 2, FALSE);
  if (!turning) return;
  IDirect3DRMFrame3_SetRotation(top, NULL, 0, 1, 0, .3f);
  IDirect3DRMFrame3_SetRotation(a, top, 1, 0, 0, .5f);
  IDirect3DRMFrame3_SetRotation(c, top, 0, 2, 1, .7f);
}
static void beside_moving(void) {
  static const float v[][3] = {{1, 0, 0}, {0, 0, 0}, {1, 2, 3}};
  int i, k, n, t;
  char tag[60];
  for (t = 0; t < 2; ++t)
    for (k = 0; k < 5; ++k)
      for (n = 0; n < 2; ++n) {
        moving_tree(t);
        line("turning %d, by %d, flag %d", t, k, n);
        motion_of(" at rest", b, by(k), n);
        for (i = 0; i < 3; ++i) {
          HRESULT hr = IDirect3DRMFrame3_SetVelocity(b, by(k), v[i][0], v[i][1], v[i][2], n);
          wsprintfA(tag, " velocity %d", i);
          motion_of(tag, b, a, FALSE);
          if (hr) line(" set=%08lx", hr);
        }
        IDirect3DRMFrame3_SetVelocity(b, a, 0, 0, 1, FALSE);
        motion_of(" by the reference", b, by(k), n);
        motion_of(" the reference by it", by(k) ? by(k) : top, b, n);
      }
  for (i = 0; i < 3; ++i) {
    bent_tree();
    line("own space, position %d=%08lx", i, IDirect3DRMFrame3_SetPosition(b, b, i == 0, i == 1, i == 2)); where(" b", b);
    line("again=%08lx", IDirect3DRMFrame3_SetPosition(b, b, i == 0, i == 1, i == 2)); where(" b", b);
    bent_tree();
    line("own space, velocity=%08lx", IDirect3DRMFrame3_SetVelocity(b, b, i == 0, i == 1, i == 2, FALSE));
    motion_of(" by a", b, a, FALSE);
    line("own space, rotation=%08lx", IDirect3DRMFrame3_SetRotation(b, b, i == 0, i == 1, i == 2, .5f));
    motion_of(" by a", b, a, FALSE);
    line("again=%08lx", IDirect3DRMFrame3_SetVelocity(b, b, i == 0, i == 1, i == 2, FALSE));
    motion_of(" by a", b, a, FALSE);
  }
}
/* From under one moving parent to another, out of it, and with the end of
   the parent. */
static void moved_over(void) {
  int i, t;
  for (t = 0; t < 2; ++t)
    for (i = 0; i < 7; ++i) {
      HRESULT hr = 0;
      moving_tree(t);
      IDirect3DRMFrame3_SetVelocity(b, a, 1, 2, 3, FALSE);
      IDirect3DRMFrame3_SetRotation(b, a, 2, 1, 0, .25f);
      IDirect3DRMFrame3_AddRef(b);
      switch (i) {
        case 0: hr = IDirect3DRMFrame3_AddChild(c, b); break;
        case 1: hr = IDirect3DRMFrame3_AddChild(top, b); break;
        case 2: hr = IDirect3DRMFrame3_DeleteChild(a, b); break;
        case 3: hr = IDirect3DRMFrame3_DeleteChild(a, b); IDirect3DRMFrame3_AddChild(c, b); break;
        case 4: IDirect3DRMFrame3_DeleteChild(top, a); break;
        case 5: hr = IDirect3DRMFrame3_AddChild(c, a); break;
        case 6: { IDirect3DRMFrame3 *r = root_frame(); replace(r, stretched); hr = IDirect3DRMFrame3_AddChild(r, b); break; }
      }
      line("turning %d, moved over %d=%08lx", t, i, hr);
      motion_of(" by the scene", b, NULL, FALSE);
      motion_of(" by the scene, with rotation", b, NULL, TRUE);
      line(" move=%08lx", IDirect3DRMFrame3_Move(b, 1)); where(" b", b);
    }
  /* The end of the parent. */
  for (t = 0; t < 2; ++t) {
    IDirect3DRMFrame3 *r = root_frame(), *p = under(r), *f = under(p);
    replace(r, turned); replace(p, stretched);
    IDirect3DRMFrame3_SetPosition(f, p, 1, 2, 3);
    IDirect3DRMFrame3_SetVelocity(p, r, 1, 1, 0, FALSE);
    if (t) IDirect3DRMFrame3_SetRotation(p, r, 1, 0, 0, .5f);
    IDirect3DRMFrame3_SetVelocity(f, p, 1, 2, 3, FALSE);
    IDirect3DRMFrame3_AddRef(f);
    IDirect3DRMFrame3_Release(p);
    line("turning %d, the parent ends=%lu", t, IDirect3DRMFrame3_DeleteChild(r, p));
    motion_of(" by the scene", f, NULL, FALSE);
    line(" move=%08lx", IDirect3DRMFrame3_Move(f, 1)); where(" f", f);
  }
}
/* Two frames whose order by one measure isn't that by another. */
static void measures(void) {
  /* Each: red's origin, green's origin, the camera's x, z, cosine and sine,
     the turn of the frame above. Both squares are drawn in the middle. */
  static const float at[][11] = {
    {0, 0, 10, 0, 0, 12, 0, 0, 1, 0, 0},      /* on the axis */
    {15, 0, 10, 0, 0, 12, 0, 0, 1, 0, 0},     /* red is nearer by z and farther by distance */
    {0, 0, 12, 15, 0, 10, 0, 0, 1, 0, 0},     /* the other way round */
    {0, 0, 10, 0, 0, 12, 0, 40, -1, 0, 0},    /* seen from behind */
    {12, 0, 0, 10, 0, 3, 0, 0, 0, 1, 0},      /* along x: green is nearer, and farther by z */
    {10, 0, 3, 12, 0, 0, 0, 0, 0, 1, 0},
    {0, 0, 10, 0, 0, 12, 0, 0, 1, 0, 1},      /* the frame above turned round */
    {0, 0, -10, 0, 0, -12, 0, 0, 1, 0, 1},
    {15, 0, 10, 0, 0, 12, 0, 0, 1, 0, 1},
  };
  IDirect3DRMFrame3 *f = third(body), *s = third(scene), *one, *two;
  int i, k, first;
  char tag[60];
  IDirect3DRMFrame3_SetZbufferMode(f, 2);
  IDirect3DRMFrame3_SetSortMode(s, 0);
  for (i = 0; i < 9; ++i)
    for (first = 0; first < 2; ++first) {
      const float *q = at[i];
      IDirect3DRMMesh *m = square(1, 0, 0), *n = square(1, 0, 0);
      IDirect3DRMFrame3 *red, *green, *rm_, *gm_;
      IDirect3DRMMesh_SetGroupColor(m, 0, 0xffff0000);
      IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ff00);
      place(body, 0, 0, 0, q[10] ? -1 : 1, 0);
      place(cam, q[6], 0, q[7], q[8], q[9]);
      one = under(f); two = under(f);
      red = first ? two : one; green = first ? one : two;
      IDirect3DRMFrame3_SetPosition(red, f, q[0], q[1], q[2]);
      IDirect3DRMFrame3_SetPosition(green, f, q[3], q[4], q[5]);
      /* The squares are in frames of their own, 10 before the camera. */
      rm_ = under(red); gm_ = under(green);
      IDirect3DRMFrame3_SetPosition(rm_, third(cam), 0, 0, 10);
      IDirect3DRMFrame3_SetOrientation(rm_, NULL, q[9], 0, q[8], 0, 1, 0);
      IDirect3DRMFrame3_SetPosition(gm_, third(cam), 0, 0, 10);
      IDirect3DRMFrame3_SetOrientation(gm_, NULL, q[9], 0, q[8], 0, 1, 0);
      IDirect3DRMFrame3_AddVisual(rm_, U(m)); IDirect3DRMFrame3_AddVisual(gm_, U(n));
      for (k = 1; k < 4; ++k) {
        IDirect3DRMFrame3_SetSortMode(f, k);
        wsprintfA(tag, "measure %d, red %s, sort %d", i, first ? "second" : "first", k);
        frame(tag);
      }
      IDirect3DRMFrame3_DeleteChild(f, one); IDirect3DRMFrame3_DeleteChild(f, two);
      IDirect3DRMMesh_Release(m); IDirect3DRMMesh_Release(n);
    }
  place(cam, 0, 0, 0, 1, 0);
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMFrame3_SetSortMode(f, 0);
}
/* Frames among the visuals beside meshes and children, in each order. */
static void among(void) {
  IDirect3DRMFrame3 *f = third(body), *s = third(scene);
  IDirect3DRMMesh *m[4];
  IDirect3DRMFrame3 *v, *w, *child;
  static const DWORD color[] = {0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffff00};
  int i, k;
  char tag[60];
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 0);
  for (i = 0; i < 4; ++i) { m[i] = square(2, 0, 0); IDirect3DRMMesh_SetGroupColor(m[i], 0, color[i]); }
  /* Red is a mesh, green a frame among the visuals, blue a child and
     yellow another frame among the visuals. */
  for (i = 0; i < 8; ++i) {
    v = root_frame(); w = root_frame();
    IDirect3DRMFrame3_AddVisual(v, U(m[1]));
    IDirect3DRMFrame3_AddVisual(w, U(m[3]));
    IDirect3DRMFrame3_SetPosition(v, NULL, 0, 0, i & 4 ? 14 : 10);
    IDirect3DRMFrame3_SetPosition(w, NULL, 0, 0, i & 4 ? 10 : 14);
    if (i & 1) IDirect3DRMFrame3_AddVisual(f, U(v));
    place(body, 0, 0, 0, 1, 0);
    child = under(f);
    IDirect3DRMFrame3_SetPosition(child, f, 0, 0, 12);
    if (i & 2) IDirect3DRMFrame3_AddVisual(child, U(m[2]));
    { IDirect3DRMMesh *flat_one = square(2, 11, 0); IDirect3DRMMesh_SetGroupColor(flat_one, 0, color[0]); IDirect3DRMFrame3_AddVisual(f, U(flat_one));
      if (!(i & 1)) IDirect3DRMFrame3_AddVisual(f, U(v));
      IDirect3DRMFrame3_AddVisual(f, U(w));
      for (k = 1; k < 4; ++k) {
        IDirect3DRMFrame3_SetSortMode(f, k);
        wsprintfA(tag, "among %d, sort %d", i, k);
        frame(tag);
        if (i & 4) continue;
        IDirect3DRMFrame3_DeleteVisual(f, U(w));
        frame(" without the last");
        IDirect3DRMFrame3_AddVisual(f, U(w));
      }
      IDirect3DRMFrame3_DeleteVisual(f, U(flat_one)); IDirect3DRMMesh_Release(flat_one); }
    IDirect3DRMFrame3_DeleteVisual(f, U(v)); IDirect3DRMFrame3_DeleteVisual(f, U(w));
    IDirect3DRMFrame3_DeleteChild(f, child);
  }
  /* A subtree whose deeper frame lies past the one beside it, and a part
     with the mode of the frame above it. */
  for (i = 0; i < 2; ++i) {
    IDirect3DRMFrame3 *one = under(f), *two = under(f), *deep;
    IDirect3DRMFrame3 *r = i ? two : one, *g = i ? one : two;
    IDirect3DRMFrame3_SetPosition(r, f, 0, 0, 10);
    IDirect3DRMFrame3_SetPosition(g, f, 0, 0, 14);
    deep = under(r);
    IDirect3DRMFrame3_SetPosition(deep, f, 0, 0, 20);
    IDirect3DRMFrame3_AddVisual(deep, U(m[0]));
    IDirect3DRMFrame3_AddVisual(g, U(m[1]));
    for (k = 1; k < 4; ++k) {
      HRESULT hr;
      IDirect3DRMFrame3_SetSortMode(f, k);
      wsprintfA(tag, "deep, red %s, sort %d", i ? "second" : "first", k);
      frame(tag);
      IDirect3DRMFrame3_SetSortMode(f, 0);
      IDirect3DRMFrame3_SetSortMode(s, k);
      IDirect3DRMViewport_Clear(view);
      hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)body);
      if (hr) line("part=%08lx", hr);
      wsprintfA(tag, " part, sort %d of the scene", k);
      sample(tag);
      IDirect3DRMFrame3_SetSortMode(s, 0);
    }
    IDirect3DRMFrame3_DeleteChild(f, one); IDirect3DRMFrame3_DeleteChild(f, two);
  }
  IDirect3DRMFrame3_SetSortMode(f, 0);
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
}
/* The first and the last red pixel of the middle row and column. */
static void extent(const char *tag) {
  DDSURFACEDESC s;
  HRESULT hr = IDirect3DRMViewport_Clear(view);
  int i, k, box[4] = {-1, -1, -1, -1};
  if (!hr) hr = IDirect3DRMViewport_Render(view, (IDirect3DRMFrame *)scene);
  if (hr) line("render=%08lx", hr);
  memset(&s, 0, sizeof s);
  s.dwSize = sizeof s;
  while (IDirectDrawSurface_GetBltStatus(back, DDGBS_ISBLTDONE) == DDERR_WASSTILLDRAWING) {}
  Sleep(200);
  hr = IDirectDrawSurface_Lock(back, NULL, &s, DDLOCK_WAIT | DDLOCK_READONLY, NULL);
  if (hr) { line("%s lock=%08lx", tag, hr); return; }
  for (k = 0; k < 2; ++k)
    for (i = 0; i < (k ? 480 : 640); ++i) {
      int px = k ? 321 : i, py = k ? i : 241;
      if (*(unsigned short *)((char *)s.lpSurface + py * s.lPitch + px * 2) != 0xf800) continue;
      if (box[2 * k] < 0) box[2 * k] = i;
      box[2 * k + 1] = i;
    }
  IDirectDrawSurface_Unlock(back, NULL);
  line("%s x %d to %d, y %d to %d", tag, box[0], box[1], box[2], box[3]);
}
static void sizes(void) {
  static const int side[] = {8, 32, 64};
  static unsigned char big[64 * 64];
  static D3DRMIMAGE im;
  int i, k, z;
  char tag[90];
  memset(big, 1, sizeof big);
  pal[1].red = 255; pal[1].green = pal[1].blue = 0;
  for (i = 0; i < 3; ++i)
    for (k = 0; k < 4; ++k) {
      IDirect3DRMTexture2 *t = NULL;
      memset(&im, 0, sizeof im);
      im.width = side[i]; im.height = side[i] / (i == 1 ? 2 : 1); im.bytes_per_line = side[i];
      im.aspectx = im.aspecty = 1;
      im.depth = 8;
      im.buffer1 = big;
      im.red_mask = im.green_mask = im.blue_mask = im.alpha_mask = 0xfc;
      im.palette_size = 256; im.palette = pal;
      if (IDirect3DRM2_CreateTexture(rm, &im, (void *)&t)) { line("no texture"); return; }
      if (k) t->lpVtbl->SetDecalSize(t, k == 1 ? 20 : k == 2 ? 100 : .5f, k == 1 ? 40 : k == 2 ? 50 : .5f);
      t->lpVtbl->SetDecalOrigin(t, 0, 0);
      IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t);
      for (z = 5; z <= 20; z += 15) {
        far_at((float)z);
        t->lpVtbl->SetDecalScale(t, TRUE);
        wsprintfA(tag, "decal of %d pixels, size %d, depth %d, scaled", side[i], k, z);
        extent(tag);
        t->lpVtbl->SetDecalScale(t, FALSE);
        wsprintfA(tag, "decal of %d pixels, size %d, depth %d", side[i], k, z);
        extent(tag);
        t->lpVtbl->SetDecalOrigin(t, 2, 1);
        extent(" with the origin at 2, 1");
        t->lpVtbl->SetDecalOrigin(t, 0, 0);
      }
      IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t);
    }
}
static void blended(void) {
  static const DWORD mode[] = {0, 1, 4, 5, 8, 12};
  IDirect3DRMFrame3 *s = fog_on();
  IDirect3DRMMesh *m = square(1, 0, 0), *n = square(2, 0, 0);
  IDirect3DRMFrame3 *f = third(body), *one = under(f), *two = under(f);
  int i, k;
  char tag[60];
  light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMFrame2_SetSceneBackgroundRGB(scene, 0, 0, 1);
  place(body, 0, 0, 0, 1, 0);
  IDirect3DRMMesh_SetGroupColor(n, 0, 0xff00ffff);
  IDirect3DRMFrame3_SetPosition(one, f, 0, 0, 14);
  IDirect3DRMFrame3_SetPosition(two, f, 0, 0, 7.5f);
  IDirect3DRMFrame3_AddVisual(one, U(n)); IDirect3DRMFrame3_AddVisual(two, U(m));
  IDirect3DRMFrame3_SetSceneFogColor(s, 0xffffffff);
  for (i = 0; i < 6; ++i) {
    line("render mode %lu=%08lx", mode[i], IDirect3DRMDevice2_SetRenderMode(rdev, mode[i]));
    for (k = 0; k < 6; ++k) {
      IDirect3DRMFrame3_SetSceneFogEnable(s, k & 1);
      IDirect3DRMMesh_SetGroupColor(m, 0, k < 2 ? 0x80ff0000 : k < 4 ? 0x40ff0000 : 0xffff0000);
      wsprintfA(tag, " alpha %d, fog %d", k / 2, k & 1);
      frame(tag);
    }
  }
  IDirect3DRMDevice2_SetRenderMode(rdev, 0);
  IDirect3DRMFrame3_SetSceneFogEnable(s, FALSE);
  IDirect3DRMFrame3_DeleteChild(f, one); IDirect3DRMFrame3_DeleteChild(f, two);
}
/* What shows a frame among its visuals moved and turned, more below the
   shown frame, origins on both sides of the camera, and one depth. */
static void shown(void) {
  IDirect3DRMFrame3 *f = third(body), *s = third(scene), *v, *near_, *far_, *child, *one, *two;
  IDirect3DRMMesh *m[4];
  static const DWORD color[] = {0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffff00};
  /* The showing frame's z and cosine, the shown one's z, the child's z. */
  static const float at[][4] = {{20, 1, 5, 3}, {20, 1, 3, 5}, {20, -1, 5, 3}, {20, -1, 3, 5}, {0, 1, 12, 12}, {20, 1, 4, 4}};
  int i, k, n;
  char tag[60];
  for (i = 0; i < 4; ++i) { m[i] = square(2, 0, 0); IDirect3DRMMesh_SetGroupColor(m[i], 0, color[i]); }
  IDirect3DRMFrame3_SetZbufferMode(f, 2);
  IDirect3DRMFrame3_SetSortMode(s, 0);
  /* Green is shown by a frame among the visuals, blue by a child. Each mesh
     is in a frame of its own 10 before the camera. */
  for (i = 0; i < 6; ++i)
    for (n = 0; n < 2; ++n) {
      place(body, 0, 0, at[i][0], at[i][1], 0);
      v = root_frame();
      IDirect3DRMFrame3_SetPosition(v, NULL, 0, 0, at[i][2]);
      if (n) IDirect3DRMFrame3_AddVisual(f, U(v));
      child = under(f);
      IDirect3DRMFrame3_SetPosition(child, f, 0, 0, at[i][3]);
      if (!n) IDirect3DRMFrame3_AddVisual(f, U(v));
      near_ = under(v); far_ = under(child);
      /* The shown frame's own place is in the showing frame's space. */
      IDirect3DRMFrame3_SetPosition(near_, NULL, 0, 0, (10 - at[i][0]) * at[i][1]);
      IDirect3DRMFrame3_SetOrientation(near_, NULL, 0, 0, at[i][1], 0, 1, 0);
      IDirect3DRMFrame3_SetPosition(far_, s, 0, 0, 10);
      IDirect3DRMFrame3_SetOrientation(far_, s, 0, 0, 1, 0, 1, 0);
      IDirect3DRMFrame3_AddVisual(near_, U(m[1]));
      IDirect3DRMFrame3_AddVisual(far_, U(m[2]));
      for (k = 1; k < 4; ++k) {
        IDirect3DRMFrame3_SetSortMode(f, k);
        wsprintfA(tag, "shown %d, first %d, sort %d", i, n, k);
        frame(tag);
      }
      IDirect3DRMFrame3_DeleteVisual(f, U(v));
      IDirect3DRMFrame3_DeleteChild(f, child);
    }
  place(body, 0, 0, 0, 1, 0);
  /* Two children of a shown frame, with a child of the showing one between
     them, and the shown one's own mode. */
  for (i = 0; i < 4; ++i)
    for (n = 0; n < 2; ++n) {
      v = root_frame();
      IDirect3DRMFrame3_SetPosition(v, NULL, 0, 0, i & 1 ? 16 : 8);
      one = under(v); two = under(v);
      IDirect3DRMFrame3_SetPosition(n ? two : one, NULL, 0, 0, 10);
      IDirect3DRMFrame3_SetPosition(n ? one : two, NULL, 0, 0, 14);
      IDirect3DRMFrame3_AddVisual(one, U(m[0])); IDirect3DRMFrame3_AddVisual(two, U(m[1]));
      child = under(f);
      IDirect3DRMFrame3_SetPosition(child, f, 0, 0, 12);
      if (i & 2) IDirect3DRMFrame3_AddVisual(child, U(m[2]));
      IDirect3DRMFrame3_AddVisual(f, U(v));
      for (k = 0; k < 12; ++k) {
        IDirect3DRMFrame3_SetSortMode(f, k % 3 + 1);
        IDirect3DRMFrame3_SetSortMode(v, k / 3);
        wsprintfA(tag, "below %d, first %d, sort %d and %d", i, n, k % 3 + 1, k / 3);
        frame(tag);
      }
      IDirect3DRMFrame3_DeleteVisual(f, U(v));
      IDirect3DRMFrame3_DeleteChild(f, child);
    }
  /* An origin before the camera and one behind it. */
  for (i = 0; i < 4; ++i)
    for (n = 0; n < 2; ++n) {
      static const float z[][2] = {{10, -12}, {12, -10}, {10, -3}, {3, -10}};
      one = under(f); two = under(f);
      IDirect3DRMFrame3_SetPosition(one, f, 0, 0, z[i][n]);
      IDirect3DRMFrame3_SetPosition(two, f, 0, 0, z[i][!n]);
      near_ = under(one); far_ = under(two);
      IDirect3DRMFrame3_SetPosition(near_, s, 0, 0, 10); IDirect3DRMFrame3_SetPosition(far_, s, 0, 0, 10);
      IDirect3DRMFrame3_AddVisual(near_, U(m[0])); IDirect3DRMFrame3_AddVisual(far_, U(m[1]));
      for (k = 1; k < 4; ++k) {
        IDirect3DRMFrame3_SetSortMode(f, k);
        wsprintfA(tag, "both sides %d, behind %s, sort %d", i, n ? "first" : "second", k);
        frame(tag);
      }
      IDirect3DRMFrame3_DeleteChild(f, one); IDirect3DRMFrame3_DeleteChild(f, two);
    }
  IDirect3DRMFrame3_SetSortMode(f, 0);
  IDirect3DRMFrame3_SetZbufferMode(f, 0);
  /* Pick with all at one depth: red a mesh, green in a frame among the
     visuals, blue a child, yellow a second child. */
  for (i = 0; i < 16; ++i) {
    IDirect3DRMPickedArray *a = NULL;
    HRESULT hr;
    DWORD j, size;
    v = root_frame();
    IDirect3DRMFrame3_AddVisual(v, U(m[1]));
    IDirect3DRMFrame3_SetPosition(v, NULL, 0, 0, 10);
    if (i & 1) IDirect3DRMFrame3_AddVisual(f, U(v));
    one = under(f); two = under(f);
    IDirect3DRMFrame3_SetPosition(one, f, 0, 0, 10); IDirect3DRMFrame3_SetPosition(two, f, 0, 0, 10);
    IDirect3DRMFrame3_AddVisual(one, U(m[2]));
    if (i & 2) IDirect3DRMFrame3_AddVisual(two, U(m[3]));
    if (!(i & 1)) IDirect3DRMFrame3_AddVisual(f, U(v));
    if (i & 4) { place(body, 0, 0, 10, 1, 0); IDirect3DRMFrame3_SetPosition(one, s, 0, 0, 20);
      IDirect3DRMFrame3_SetPosition(two, s, 0, 0, 20); IDirect3DRMFrame3_AddVisual(f, U(m[0])); }
    if (i & 8) IDirect3DRMFrame3_SetSortMode(f, 3);
    IDirect3DRMViewport_ForceUpdate(view, 0, 0, 640, 480);
    frame("before Pick");
    hr = IDirect3DRMViewport_Pick(view, 322, 243, &a);
    size = a ? IDirect3DRMPickedArray_GetSize(a) : 0;
    line("pick %d=%08lx n=%lu", i, hr, size);
    for (j = 0; j < size; ++j) {
      IDirect3DRMVisual *what = NULL;
      IDirect3DRMFrameArray *path = NULL;
      D3DRMPICKDESC d;
      IDirect3DRMPickedArray_GetPick(a, j, &what, &path, &d);
      for (k = 0; k < 4; ++k) if ((void *)what == (void *)m[k]) line(" %lu: mesh %d at %g", j, k, d.vPosition.z);
      if (path) IDirect3DRMFrameArray_Release(path);
      if (what) IDirect3DRMVisual_Release(what);
    }
    if (a) IDirect3DRMPickedArray_Release(a);
    if (i & 4) IDirect3DRMFrame3_DeleteVisual(f, U(m[0]));
    place(body, 0, 0, 0, 1, 0);
    IDirect3DRMFrame3_SetSortMode(f, 0);
    IDirect3DRMFrame3_DeleteVisual(f, U(v));
    IDirect3DRMFrame3_DeleteChild(f, one); IDirect3DRMFrame3_DeleteChild(f, two);
  }
}
/* What Pick gives for hits of one depth, 10, in meshes that are 0 to 4
   below the scene: in the order that Render draws them, or another? */
static void pick_order(void) {
  IDirect3DRMFrame3 *f = third(body), *s = third(scene), *v, *one, *two, *deep, *other;
  IDirect3DRMMesh *m[4];
  static const char *what[] = {"deep and its parent's sibling", "deep under a shown frame and a child",
    "deep, its parent's sibling and that one's child", "the frame's own, deep and a child",
    "origins at 5 and 15", "origins at 15 and 5", "four, origins at 5 and 15", "four, origins at 15 and 5",
    "a shown frame, the frame's own and a child", "the frame's own, a shown frame and a child"};
  int i, k;
  char tag[90];
  for (i = 0; i < 4; ++i) m[i] = square(2, 0, 0);
  place(body, 0, 0, 0, 1, 0);
  for (i = 0; i < 10; ++i)
    for (k = 0; k < 4; ++k) {
      IDirect3DRMPickedArray *a = NULL;
      HRESULT hr;
      DWORD j, n, size;
      char found[40] = "";
      v = NULL;
      one = under(f); two = under(f);
      if (i == 1) { v = root_frame(); IDirect3DRMFrame3_AddVisual(f, U(v)); }
      deep = under(i == 1 ? v : one); other = under(two);
      IDirect3DRMFrame3_SetPosition(one, s, 0, 0, i > 3 ? i & 1 ? 15 : 5 : 10);
      IDirect3DRMFrame3_SetPosition(two, s, 0, 0, i > 3 ? i & 1 ? 5 : 15 : 10);
      IDirect3DRMFrame3_SetPosition(deep, i == 1 ? v : s, 0, 0, 10);
      IDirect3DRMFrame3_SetPosition(other, s, 0, 0, 10);
      if (i == 3) { place(body, 0, 0, 10, 1, 0); IDirect3DRMFrame3_AddVisual(f, U(m[0]));
        IDirect3DRMFrame3_SetPosition(one, s, 0, 0, 10); IDirect3DRMFrame3_SetPosition(two, s, 0, 0, 10);
        IDirect3DRMFrame3_SetPosition(deep, s, 0, 0, 10); }
      if (i > 7) { place(body, 0, 0, 10, 1, 0); v = root_frame();
        IDirect3DRMFrame3_AddVisual(f, i == 8 ? U(v) : U(m[0])); IDirect3DRMFrame3_AddVisual(f, i == 8 ? U(m[0]) : U(v));
        IDirect3DRMFrame3_SetPosition(two, s, 0, 0, 10); }
      IDirect3DRMFrame3_AddVisual(i > 7 ? v : deep, U(m[1]));
      IDirect3DRMFrame3_AddVisual(i > 3 && i < 8 ? other : two, U(m[2]));
      if (i == 2) IDirect3DRMFrame3_AddVisual(other, U(m[3]));
      if (i == 6 || i == 7) { IDirect3DRMFrame3_AddVisual(deep, U(m[0])); IDirect3DRMFrame3_AddVisual(other, U(m[3])); }
      IDirect3DRMFrame3_SetSortMode(f, k);
      IDirect3DRMViewport_ForceUpdate(view, 0, 0, 640, 480);
      frame("before Pick");
      hr = IDirect3DRMViewport_Pick(view, 322, 243, &a);
      size = a ? IDirect3DRMPickedArray_GetSize(a) : 0;
      for (j = 0; j < size; ++j) {
        IDirect3DRMVisual *mesh = NULL;
        IDirect3DRMFrameArray *path = NULL;
        D3DRMPICKDESC d;
        IDirect3DRMPickedArray_GetPick(a, j, &mesh, &path, &d);
        for (n = 0; n < 4; ++n)
          if ((void *)mesh == (void *)m[n]) wsprintfA(found + lstrlenA(found), " %lu%s", n, d.vPosition.z == 0 ? "?" : "");
        if (!j || j + 1 == size) line("  z=%08lx", *(DWORD *)&d.vPosition.z);
        if (path) IDirect3DRMFrameArray_Release(path);
        if (mesh) IDirect3DRMVisual_Release(mesh);
      }
      wsprintfA(tag, "%s, sort %d", what[i], k);
      line("%s=%08lx:%s", tag, hr, found);
      if (a) IDirect3DRMPickedArray_Release(a);
      IDirect3DRMFrame3_SetSortMode(f, 0);
      if (i == 3 || i > 7) { IDirect3DRMFrame3_DeleteVisual(f, U(m[0])); place(body, 0, 0, 0, 1, 0); }
      if (v) IDirect3DRMFrame3_DeleteVisual(f, U(v));
      IDirect3DRMFrame3_DeleteChild(f, one); IDirect3DRMFrame3_DeleteChild(f, two);
    }
}
/* Images whose sides aren't powers of two, and one with an aspect. */
static void odd_sizes(void) {
  static const int side[][4] = {{100, 50, 1, 1}, {24, 24, 1, 1}, {130, 70, 1, 1}, {300, 200, 1, 1}, {64, 64, 2, 1}, {64, 64, 1, 2}};
  static unsigned char big[300 * 200];
  static D3DRMIMAGE im;
  int i;
  char tag[90];
  memset(big, 1, sizeof big);
  far_at(10);
  for (i = 0; i < 6; ++i) {
    IDirect3DRMTexture2 *t = NULL;
    HRESULT hr;
    memset(&im, 0, sizeof im);
    im.width = side[i][0]; im.height = side[i][1]; im.bytes_per_line = side[i][0];
    im.aspectx = side[i][2]; im.aspecty = side[i][3];
    im.depth = 8;
    im.buffer1 = big;
    im.red_mask = im.green_mask = im.blue_mask = im.alpha_mask = 0xfc;
    im.palette_size = 256; im.palette = pal;
    hr = IDirect3DRM2_CreateTexture(rm, &im, (void *)&t);
    wsprintfA(tag, "decal of %d by %d, aspect %d to %d", side[i][0], side[i][1], side[i][2], side[i][3]);
    if (hr) { line("%s=%08lx", tag, hr); continue; }
    t->lpVtbl->SetDecalOrigin(t, 0, 0);
    IDirect3DRMFrame2_AddVisual(body, (IDirect3DRMVisual *)t);
    extent(tag);
    t->lpVtbl->SetDecalSize(t, 3, 2);
    t->lpVtbl->SetDecalScale(t, TRUE);
    extent(" scaled, 3 by 2");
    t->lpVtbl->SetDecalScale(t, FALSE);
    extent(" without the scale");
    far_at(20);
    extent(" without it, farther");
    far_at(10);
    IDirect3DRMFrame2_DeleteVisual(body, (IDirect3DRMVisual *)t);
  }
}
int WINAPI WinMain(HINSTANCE x, HINSTANCE y, LPSTR z, int w) {
  HRESULT hr;
  (void)x; (void)y; (void)z; (void)w;
  guard_start("C:\\MOVING.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    line("# beside moving"); TRY("beside moving", beside_moving());
    line("# moved over"); TRY("moved over", moved_over());
    line("# blended"); TRY("blended", blended());
    line("# measures"); TRY("measures", measures());
    line("# among"); TRY("among", among());
    line("# shown"); TRY("shown", shown());
    line("# sizes"); TRY("sizes", sizes());
    line("# odd sizes"); TRY("odd sizes", odd_sizes());
    line("# pick order"); TRY("pick order", pick_order());
  }
  line("done");
  ExitProcess(0);
}
