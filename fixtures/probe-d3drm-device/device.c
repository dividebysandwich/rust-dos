#define COBJMACROS
#include <windows.h>
#include <d3d.h>
static HANDLE output;
static const GUID unk = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID rm1 = {0x2bc49361, 0x8327, 0x11cf,
                         {0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1}};
static const GUID rm2 = {0x4516ecc8, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID rm3 = {0x4516ec83, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID missing = {0x12345678, 0, 0, {0}};
typedef struct Object Object;
typedef struct {
  HRESULT (WINAPI *query)(Object *, const GUID *, Object **);
  ULONG (WINAPI *add)(Object *);
  ULONG (WINAPI *drop)(Object *);
} Methods;
struct Object { Methods *v; };
typedef HRESULT (WINAPI *Create)(Object **);
static void line(char *fmt, ...) {
  char text[256];
  DWORD n;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(output, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(output);
}
static const GUID ids[] = {
  {0xe9e19280,0x6e05,0x11cf,{0xac,0x4a,0,0,0xc0,0x38,0x25,0xa1}},
  {0x4516ec78,0x8f20,0x11d0,{0x9b,0x6d,0,0,0xc0,0x78,0x1b,0xc3}},
  {0x549f498b,0xbfeb,0x11d1,{0x8e,0xd8,0,0xa0,0xc9,0x67,0xa4,0x82}},
  {0xeb16cb00,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0x4516ec7c,0x8f20,0x11d0,{0x9b,0x6d,0,0,0xc0,0x78,0x1b,0xc3}},
  {0xc5016cc0,0xd273,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}}
};
typedef HRESULT (WINAPI *Draw)(GUID *, IDirectDraw **, IUnknown *);
typedef HRESULT (WINAPI *Frame)(Object *, Object *, Object **);
typedef HRESULT (WINAPI *Wrap)(Object *, void *, void *, Object **);
typedef DWORD (WINAPI *Read)(Object *);
typedef HRESULT (WINAPI *Get)(Object *, Object **);
static IDirectDraw *dd;
static DDSURFACEDESC sd;
static ULONG refs(void *obj) {
  Object *o = obj;
  if (!o) return 0;
  o->v->add(o);
  return o->v->drop(o);
}
static void exercise(Object *a, Object *root, int version, DWORD width, int direct) {
  IDirectDrawSurface *target = NULL;
  IDirect3D2 *d3 = NULL;
  IDirect3DDevice2 *dev = NULL;
  Object *im = NULL, *d1 = NULL, *device = NULL, *got, *views[7];
  Wrap make = (Wrap)((void **)root->v)[16];
  Object *frame=NULL, *other=NULL;
  int i, j;
  HRESULT hr;
  sd.dwWidth = width;
  sd.dwHeight = width / 2;
  hr = IDirectDraw_CreateSurface(dd, &sd, &target, NULL);
  if (!hr) hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3);
  if (!hr && direct) {
    hr = IDirectDrawSurface_QueryInterface(target,&IID_IDirect3DRGBDevice,(void **)&im);
    line("direct=%08x",hr);
  } else if (!hr) hr = IDirect3D2_CreateDevice(d3, &IID_IDirect3DRGBDevice, target, &dev);
  if (!hr && !direct) hr = IDirect3DDevice2_QueryInterface(dev, &IID_IDirect3DDevice, (void **)&im);
  if (!hr) hr = IDirectDraw_QueryInterface(dd, &IID_IDirect3D, (void **)&d1);
  line("v%d direct=%d setup=%08x",version,direct,hr);
  if (hr) {
    if (im) im->v->drop(im);
    if (dev) IDirect3DDevice2_Release(dev);
    if (d3) IDirect3D2_Release(d3);
    if (target) IDirectDrawSurface_Release(target);
    return;
  }
#define COUNTS(tag) line(tag " root=%u view=%u dd=%u d1=%u d2=%u dev1=%u dev2=%u target=%u", \
  refs(a), refs(root), refs(dd), refs(d1), refs(d3), refs(im), refs(dev), refs(target))
  if (version==2) {
    hr=((Frame)((void **)root->v)[4])(root,NULL,&frame);
    line("frame=%08x present=%d",hr,!!frame);
  }
  COUNTS("before");
  device=root;
  hr = version == 1 ? make(root,d1,im,&device) : make(root,d3,dev,&device);
  line("wrap=%08x present=%d unchanged=%d",hr,!!device,device==root);
  COUNTS("during");
  if (!hr && device) {
    for (i=0;i<7;++i) {
      got = NULL;
      hr = device->v->query(device,i == 6 ? &unk : ids+i,&got);
      for (j=0;j<i && got != views[j];++j) {}
      line("view=%d hr=%08x original=%d alias=%d",i,hr,got==device,j);
      views[i]=got;
    }
    for (i=0;i<7;++i) {
      if (!views[i]) continue;
      for (j=0;j<7;++j) {
        got=NULL;
        hr=views[i]->v->query(views[i],j==6 ? &unk : ids+j,&got);
        line("qi=%d,%d hr=%08x stable=%d",i,j,hr,got==views[j]);
        if (!hr && got) got->v->drop(got);
      }
    }
    got = root;
    hr = device->v->query(device,&missing,&got);
    line("missing=%08x unchanged=%d null=%d",hr,got==root,!got);
    for (i=0;i<3;++i) {
      Object *v=views[i];
      if (!v) continue;
      line("add=%u",v->v->add(v));
      line("release=%u",device->v->drop(device));
      line("view=%d height=%u width=%u",i,((Read)((void **)v->v)[26])(v),
           ((Read)((void **)v->v)[27])(v));
      for (j=0;j<=(i!=0);++j) {
        Get get=(Get)((void **)v->v)[j ? 38 : 33];
        got=root;
        hr=get(v,&got);
        line("get%d=%08x match=%d same=%d null=%d refs=%u",j+1,hr,
             got==(j ? (Object *)dev : im),got==root,!got,refs(im));
        if (!hr && got && got!=root) got->v->drop(got);
      }
    }
    for (i=6;i>=0;--i) {
      if (views[i]) line("drop=%d count=%u",i,views[i]->v->drop(views[i]));
    }
    if (version==3) {
      IDirectDrawSurface *alt=NULL;
      sd.dwWidth+=32;
      sd.dwHeight+=8;
      hr=IDirectDraw_CreateSurface(dd,&sd,&alt,NULL);
      if (!hr) hr=IDirect3DDevice2_SetRenderTarget(dev,alt,0);
      line("retarget=%08x width=%u height=%u old=%u alt=%u",hr,
           ((Read)((void **)device->v)[27])(device),
           ((Read)((void **)device->v)[26])(device),refs(target),refs(alt));
      if (!hr) hr=IDirect3DDevice2_SetRenderTarget(dev,target,0);
      line("restore=%08x",hr);
      if (alt) IDirectDrawSurface_Release(alt);
      sd.dwWidth=width;
      sd.dwHeight=width/2;
    }
    {
      IDirectDrawSurface *target2=NULL;
      IDirect3DDevice2 *dev2=NULL;
      if (version==2) {
        hr=IDirectDraw_CreateSurface(dd,&sd,&target2,NULL);
        if (!hr) hr=IDirect3D2_CreateDevice(d3,&IID_IDirect3DRGBDevice,target2,&dev2);
        line("second setup=%08x",hr);
        COUNTS("prepared");
      }
      if (version==1) hr=make(root,d1,im,&other);
      else hr=make(root,d3,dev2 ? dev2 : dev,&other);
      line("repeat=%08x present=%d same=%d",hr,!!other,device==other);
      COUNTS("twice");
      if (version==2 && other) {
        Object *tmp=other;
        other=device;
        device=tmp;
      }
      if (other) line("other=%u",other->v->drop(other));
      COUNTS("once");
      if (dev2) IDirect3DDevice2_Release(dev2);
      if (target2) IDirectDrawSurface_Release(target2);
    }
    if (frame) {
      frame->v->drop(frame);
      COUNTS("unframed");
    }
    line("final=%u",device->v->drop(device));
  }
  if (!device && frame) frame->v->drop(frame);
  COUNTS("after");
  d1->v->drop(d1);
  im->v->drop(im);
  if (dev) IDirect3DDevice2_Release(dev);
  IDirect3D2_Release(d3);
  IDirectDrawSurface_Release(target);
}
static void pair(Object *first, Object *second, int same) {
  Draw draw=(Draw)GetProcAddress(GetModuleHandleA("ddraw"),"DirectDrawCreate");
  IDirectDraw *draws[2]={dd,NULL};
  IDirect3D2 *d[2]={NULL};
  IDirectDrawSurface *t[2]={NULL};
  IDirect3DDevice2 *dev[2]={NULL};
  Object *a[2]={first,second},*b[2]={NULL},*w[2]={NULL};
  HRESULT hr=0;
  int i;
  if (same) {
    draws[1]=dd;
    IDirectDraw_AddRef(dd);
  } else {
    hr=draw(NULL,&draws[1],NULL);
    if (!hr) hr=IDirectDraw_SetCooperativeLevel(draws[1],NULL,DDSCL_NORMAL);
  }
  for (i=0;i<2 && !hr;++i) {
    hr=IDirectDraw_CreateSurface(draws[i],&sd,&t[i],NULL);
    if (!hr) hr=IDirectDraw_QueryInterface(draws[i],&IID_IDirect3D2,(void **)&d[i]);
    if (!hr) hr=IDirect3D2_CreateDevice(d[i],&IID_IDirect3DRGBDevice,t[i],&dev[i]);
    if (!hr) hr=a[i]->v->query(a[i],&rm2,&b[i]);
  }
  line("pair same=%d setup=%08x",same,hr);
  if (!hr) {
    for (i=0;i<5;++i) {
      if (i==1 || i==2) {
        int n=i-1;
        hr=((Wrap)((void **)b[n]->v)[16])(b[n],d[n],dev[n],&w[n]);
      }
      if (i>=3 && w[i-3]) w[i-3]->v->drop(w[i-3]);
      line("step=%d hr=%08x a=%u b=%u dd=%u other=%u",i,hr,refs(first),
           refs(second),refs(draws[0]),refs(draws[1]));
    }
  }
  for (i=0;i<2;++i) {
    if (b[i]) b[i]->v->drop(b[i]);
    if (dev[i]) IDirect3DDevice2_Release(dev[i]);
    if (d[i]) IDirect3D2_Release(d[i]);
    if (t[i]) IDirectDrawSurface_Release(t[i]);
  }
  if (draws[1]) IDirectDraw_Release(draws[1]);
}
static Object *wrap(Object *root, void *owner, void *dev) {
  Object *result=NULL;
  HRESULT hr=((Wrap)((void **)root->v)[16])(root,owner,dev,&result);
  line("create=%08x present=%d",hr,!!result);
  return hr ? NULL : result;
}

static void lifetime(Object *root) {
  IDirectDrawSurface *t[3]={NULL};
  IDirect3D2 *d=NULL;
  IDirect3DDevice2 *dev=NULL;
  Object *w,*back=NULL;
  int i;
  HRESULT hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d);
  for (i=0;i<3 && !hr;++i) {
    sd.dwWidth=128+i*32;
    sd.dwHeight=sd.dwWidth/2;
    hr=IDirectDraw_CreateSurface(dd,&sd,&t[i],NULL);
  }
  if (!hr) hr=IDirect3D2_CreateDevice(d,&IID_IDirect3DRGBDevice,t[0],&dev);
  if (!hr) hr=IDirect3DDevice2_SetRenderTarget(dev,t[1],0);
  line("lifetime=%08x",hr);
  if (hr) ExitProcess(4);
  w=wrap(root,d,dev);
  if (!w) ExitProcess(4);
  hr=IDirect3DDevice2_SetRenderTarget(dev,t[2],0);
  line("changed=%08x width=%u height=%u a=%u b=%u c=%u",hr,
       ((Read)((void **)w->v)[27])(w),((Read)((void **)w->v)[26])(w),
       refs(t[0]),refs(t[1]),refs(t[2]));
  line("caller=%u",IDirect3DDevice2_Release(dev));
  hr=((Get)((void **)w->v)[38])(w,&back);
  line("get=%08x same=%d count=%u",hr,back==(Object *)dev,refs(back));
  line("drop wrapper=%u",w->v->drop(w));
  line("after drop a=%u b=%u c=%u",refs(t[0]),refs(t[1]),refs(t[2]));
  if (back) line("last=%u",back->v->drop(back));
  for (i=0;i<3;++i) IDirectDrawSurface_Release(t[i]);
  IDirect3D2_Release(d);
}

static void mixed(Object *a, Object *b, int reverse) {
  Draw draw=(Draw)GetProcAddress(GetModuleHandleA("ddraw"),"DirectDrawCreate");
  IDirectDraw *other=NULL;
  IDirectDrawSurface *s=NULL,*t=NULL;
  IDirect3D *d1=NULL;
  IDirect3D2 *d2=NULL,*alt=NULL;
  IDirect3DDevice *v1=NULL;
  IDirect3DDevice2 *v2=NULL,*from1=NULL;
  Object *x,*y,*bad;
  HRESULT hr=draw(NULL,&other,NULL);
  if (!hr) hr=IDirectDraw_SetCooperativeLevel(other,NULL,DDSCL_NORMAL);
  if (!hr) hr=IDirectDraw_CreateSurface(dd,&sd,&s,NULL);
  if (!hr) hr=IDirectDraw_CreateSurface(other,&sd,&t,NULL);
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D,(void **)&d1);
  if (!hr) hr=IDirectDraw_QueryInterface(other,&IID_IDirect3D2,(void **)&d2);
  if (!hr) hr=IDirectDrawSurface_QueryInterface(s,&IID_IDirect3DRGBDevice,(void **)&v1);
  if (!hr) hr=IDirect3D2_CreateDevice(d2,&IID_IDirect3DRGBDevice,t,&v2);
  line("mixed reverse=%d setup=%08x",reverse,hr);
  if (hr) ExitProcess(4);
  if (!reverse) {
    hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&alt);
    if (hr) ExitProcess(4);
    hr=IDirect3DDevice_QueryInterface(v1,&IID_IDirect3DDevice2,(void **)&from1);
    line("v1 to v2=%08x present=%d",hr,!!from1);
    if (!hr && from1) {
      y=wrap(b,alt,from1);
      if (y) y->v->drop(y);
      IDirect3DDevice2_Release(from1);
    }
    line("alternate owner");
    y=wrap(b,alt,v2);
    line("alt=%u real=%u",refs(dd),refs(other));
    if (y) y->v->drop(y);
    IDirect3D2_Release(alt);
    {
      IDirect3D *alternate=NULL;
      hr=IDirectDraw_QueryInterface(other,&IID_IDirect3D,(void **)&alternate);
      if (hr) ExitProcess(4);
      line("alternate legacy owner");
      x=wrap(a,alternate,v1);
      line("alt=%u real=%u",refs(other),refs(dd));
      if (x) x->v->drop(x);
      IDirect3D_Release(alternate);
    }
  }
  if (reverse) {
    y=wrap(b,d2,v2);
    x=wrap(a,d1,v1);
  } else {
    x=wrap(a,d1,v1);
    y=wrap(b,d2,v2);
  }
  if (!x || !y) ExitProcess(4);
  bad=a;
  hr=y->v->query(y,&missing,&bad);
  line("unknown=%08x same=%d",hr,bad==a);
  IDirect3DDevice_Release(v1);
  IDirect3DDevice2_Release(v2);
  IDirectDrawSurface_Release(s);
  IDirectDrawSurface_Release(t);
  IDirect3D_Release(d1);
  IDirect3D2_Release(d2);
  line("both=%u,%u",refs(dd),refs(other));
  y->v->drop(y);
  line("legacy=%u,%u",refs(dd),refs(other));
  x->v->drop(x);
  line("none=%u,%u",refs(dd),refs(other));
  IDirectDraw_Release(other);
}

static void third(Object *a, Object *b, Object *c) {
  IDirect3D3 *d=NULL;
  IDirect3DDevice3 *dev=NULL;
  IDirectDrawSurface *target=NULL;
  IDirectDrawSurface4 *surface=NULL;
  Object *root[3]={a,b,c},*im,*owner,*w;
  int i;
  HRESULT hr=IDirectDraw_CreateSurface(dd,&sd,&target,NULL);
  if (!hr) hr=IDirectDrawSurface_QueryInterface(target,&IID_IDirectDrawSurface4,(void **)&surface);
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D3,(void **)&d);
  if (!hr) hr=IDirect3D3_CreateDevice(d,&IID_IDirect3DRGBDevice,surface,&dev,NULL);
  line("third=%08x",hr);
  for (i=0;dev && i<3;++i) {
    hr=IDirect3DDevice3_QueryInterface(dev,i ? &IID_IDirect3DDevice2 : &IID_IDirect3DDevice,(void **)&im);
    line("third view=%d hr=%08x",i,hr);
    if (hr) continue;
    hr=IDirectDraw_QueryInterface(dd,i ? &IID_IDirect3D2 : &IID_IDirect3D,(void **)&owner);
    if (hr) ExitProcess(4);
    w=wrap(root[i],owner,im);
    line("refs=%u surface=%u target=%u",refs(dev),refs(surface),refs(target));
    if (w) w->v->drop(w);
    im->v->drop(im);
    owner->v->drop(owner);
  }
  if (dev) IDirect3DDevice3_Release(dev);
  if (d) IDirect3D3_Release(d);
  if (surface) IDirectDrawSurface4_Release(surface);
  if (target) IDirectDrawSurface_Release(target);
}
static void fullscreen(Object *root) {
  HWND hwnd=CreateWindowA("STATIC","Retained device",WS_POPUP|WS_VISIBLE,
                          0,0,640,480,NULL,NULL,GetModuleHandleA(NULL),NULL);
  IDirectDrawSurface *primary=NULL,*back=NULL;
  IDirect3D2 *d=NULL;
  IDirect3DDevice2 *dev=NULL;
  static DDSURFACEDESC desc;
  DDSCAPS caps={DDSCAPS_BACKBUFFER};
  Object *w,*got=NULL;
  HRESULT hr;
  if (!hwnd) ExitProcess(4);
  hr=IDirectDraw_SetCooperativeLevel(dd,hwnd,DDSCL_EXCLUSIVE|DDSCL_FULLSCREEN);
  if (!hr) hr=IDirectDraw_SetDisplayMode(dd,640,480,16);
  line("mode=%08x",hr);
  desc.dwSize=sizeof(desc);
  desc.dwFlags=DDSD_CAPS|DDSD_BACKBUFFERCOUNT;
  desc.ddsCaps.dwCaps=DDSCAPS_PRIMARYSURFACE|DDSCAPS_FLIP|DDSCAPS_COMPLEX|
                      DDSCAPS_VIDEOMEMORY|DDSCAPS_3DDEVICE;
  desc.dwBackBufferCount=1;
  if (!hr) hr=IDirectDraw_CreateSurface(dd,&desc,&primary,NULL);
  if (!hr) hr=IDirectDrawSurface_GetAttachedSurface(primary,&caps,&back);
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d);
  if (!hr) hr=IDirect3D2_CreateDevice(d,&IID_IDirect3DHALDevice,back,&dev);
  line("hal=%08x",hr);
  if (!hr) {
    line("before dd=%u dev=%u back=%u",refs(dd),refs(dev),refs(back));
    w=wrap(root,d,dev);
    if (w) {
      line("width=%u height=%u dd=%u dev=%u back=%u",
           ((Read)((void **)w->v)[27])(w),((Read)((void **)w->v)[26])(w),
           refs(dd),refs(dev),refs(back));
      line("caller=%u",IDirect3DDevice2_Release(dev));
      hr=((Get)((void **)w->v)[38])(w,&got);
      line("getter=%08x same=%d",hr,got==(Object *)dev);
      line("wrapper=%u",w->v->drop(w));
      if (got) line("last=%u",got->v->drop(got));
      dev=NULL;
    }
  }
  if (dev) IDirect3DDevice2_Release(dev);
  if (d) IDirect3D2_Release(d);
  if (back) IDirectDrawSurface_Release(back);
  if (primary) IDirectDrawSurface_Release(primary);
  IDirectDraw_RestoreDisplayMode(dd);
  IDirectDraw_SetCooperativeLevel(dd,NULL,DDSCL_NORMAL);
  DestroyWindow(hwnd);
}
void start(void) {
  Draw draw=(Draw)GetProcAddress(LoadLibraryA("ddraw"),"DirectDrawCreate");
  Create create=(Create)GetProcAddress(LoadLibraryA("d3drm"),"Direct3DRMCreate");
  Object *a=NULL,*b=NULL;
  output=CreateFileA("C:\\DEVICE.TXT",GENERIC_WRITE,0,NULL,CREATE_ALWAYS,0,NULL);
  if (!draw || !create || create(&a) || draw(NULL,&dd,NULL) ||
      IDirectDraw_SetCooperativeLevel(dd,NULL,DDSCL_NORMAL)) ExitProcess(2);
  sd.dwSize=sizeof(sd);
  sd.dwFlags=DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT;
  sd.ddsCaps.dwCaps=DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
  sd.ddpfPixelFormat.dwSize=sizeof(DDPIXELFORMAT);
  sd.ddpfPixelFormat.dwFlags=DDPF_RGB;
  sd.ddpfPixelFormat.dwRGBBitCount=16;
  sd.ddpfPixelFormat.dwRBitMask=0xf800;
  sd.ddpfPixelFormat.dwGBitMask=0x07e0;
  sd.ddpfPixelFormat.dwBBitMask=0x001f;
  exercise(a,a,1,128,0);

  if (!a->v->query(a,&rm2,&b)) {
    exercise(a,b,2,160,0);
    b->v->drop(b);
  }
  if (!a->v->query(a,&rm3,&b)) {
    exercise(a,b,3,192,0);
    b->v->drop(b);
  }
  exercise(a,a,1,128,1);
  if (!create(&b)) {
    pair(a,b,1);
    pair(a,b,0);
    b->v->drop(b);
  }
  if (!a->v->query(a,&rm2,&b)) {
    Object *c=NULL;
    lifetime(b);
    mixed(a,b,0);
    mixed(a,b,1);
    if (!a->v->query(a,&rm3,&c)) {
      third(a,b,c);
      c->v->drop(c);
    }
    b->v->drop(b);
  }
  if (!a->v->query(a,&rm2,&b)) {
    fullscreen(b);
    b->v->drop(b);
  }
  a->v->drop(a);
  IDirectDraw_Release(dd);
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
