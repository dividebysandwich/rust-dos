#define COBJMACROS
#include <windows.h>
#include <d3d.h>
static HANDLE output;
static const GUID rm2 = {0x4516ecc8, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID rm3 = {0x4516ec83, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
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
typedef HRESULT (WINAPI *Wrap)(Object *, void *, void *, Object **);
typedef DWORD (WINAPI *Read)(Object *);
typedef HRESULT (WINAPI *Put)(Object *,DWORD);
static HRESULT put(Object *v,DWORD value) {
  return ((Put)((void **)v->v)[6])(v,value);
}
static IDirectDraw *dd;
static DDSURFACEDESC sd;
static Object *wrap(Object *root, void *owner, void *dev) {
  Object *result=NULL;
  HRESULT hr=((Wrap)((void **)root->v)[16])(root,owner,dev,&result);
  line("create=%08x present=%d",hr,!!result);
  return hr ? NULL : result;
}

typedef HRESULT (WINAPI *Frame)(Object *,Object *,Object **);
typedef HRESULT (WINAPI *View)(Object *,Object *,Object *,DWORD,DWORD,DWORD,DWORD,Object **);
typedef HRESULT (WINAPI *Get)(Object *,Object **);
static Object *firstRoot;

static const GUID view[]={
  {0xeb16cb02,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0x4a1b1be6,0xbfed,0x11d1,{0x8e,0xd8,0,0xa0,0xc9,0x67,0xa4,0x82}},
  {0,0,0,{0xc0,0,0,0,0,0,0,0x46}},
  {0xeb16cb00,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0x4516ec7c,0x8f20,0x11d0,{0x9b,0x6d,0,0,0xc0,0x78,0x1b,0xc3}}
};
static const GUID frames[]={
  {0xeb16cb03,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0xff6b7f70,0xa40e,0x11d1,{0x91,0xf9,0,0,0xf8,0x75,0x8e,0x66}}
};
static DWORD read(Object *v,int slot) {
  return ((Read)((void **)v->v)[slot])(v);
}
static DWORD refs(Object *p) {
  p->v->add(p);
  return p->v->drop(p);
}
static void counts(Object *a,Object *b,Object *c) {
  line("first=%u root=%u device=%u camera=%u",refs(firstRoot),refs(a),refs(b),refs(c));
}
static void check(Object *v,int slot,Object *base,const GUID *iid) {
  Object *result=NULL,*expected=NULL;
  HRESULT hr=((Get)((void **)v->v)[slot])(v,&result);
  DWORD n=refs(base);
  if (base->v->query(base,iid,&expected)) ExitProcess(10);
  line("get=%d hr=%08x count=%u same=%d expected=%d",slot,hr,n,
       result==base,result==expected);
  expected->v->drop(expected);
  if (result) result->v->drop(result);
}
static void edge(Object *a,Object *w,Object *f,DWORD x,DWORD y,DWORD dx,DWORD dy) {
  Object *result=w;
  View make=(View)((void **)a->v)[20];
  HRESULT hr=make(a,w,f,x,y,dx,dy,&result);
  line("edge %u,%u %ux%u hr=%08x cleared=%d same=%d",x,y,dx,dy,
       hr,!result,result==w);
  if (!hr && result) {
    line("xy=%d,%d size=%ux%u",read(result,30),read(result,31),
         read(result,32),read(result,33));
    result->v->drop(result);
  }
}
#if defined(VIEW_DEPTH)
#include "depth.h"
#elif defined(VIEW_CALLBACK)
#include "notify.h"
#else
static void exercise(Object *a,Object *w,Object *peer,unsigned version,DWORD width,DWORD height) {
  Object *f=NULL,*v=NULL,*q[5]={NULL};
  unsigned i;
  HRESULT hr;
  if (!w) ExitProcess(3);
  hr=((Frame)((void **)a->v)[4])(a,NULL,&f);
  if (hr || !f) ExitProcess(5);
  counts(a,w,f);
#ifdef VIEW_RESTORE
  if (version==1) Sleep(10000);
#endif
  hr=((View)((void **)a->v)[20])(a,w,f,0,0,width,height,&v);
  line("viewport=%08x present=%d",hr,!!v);
  counts(a,w,f);
  if (v && !hr) {
#ifdef VIEW_RESTORE
    if (version==1) Sleep(10000);
#endif
    for (i=0;i<5;i++) {
      hr=v->v->query(v,&view[i],&q[i]);
      line("query=%u hr=%08x present=%d original=%d first=%d second=%d refs=%u",
           i,hr,!!q[i],q[i]==v,q[i]==q[0],q[i]==q[1],refs(v));
    }
    if (q[0] && q[1] && q[3]) {
      line("app default=%08x",read(v,7));
      line("app first=%08x",put(q[0],0x1234abcd));
      line("app second reads=%08x",read(q[1],7));
      line("app second=%08x",put(q[1],0xfedcba98));
      line("app first reads=%08x object=%08x",read(q[0],7),read(q[3],7));
    }
    for (i=0;i<2;i++) if (q[i]) {
      Object *p=q[i];
      line("xy=%d,%d size=%ux%u uniform=%u projection=%u",
           read(p,30),read(p,31),read(p,32),read(p,33),read(p,29),read(p,37));
      check(p,25,f,&frames[i]);
      check(p,26,w,&ids[i*2]);
    }
    for (i=0;i<5;i++) if (q[i]) {
      unsigned j,mask=0;
      for (j=0;j<5;j++) {
        Object *next=NULL;
        if (!q[i]->v->query(q[i],&view[j],&next) && next) {
          if (next==q[j]) mask|=1u<<j;
          next->v->drop(next);
        }
      }
      line("query from=%u match=%x",i,mask);
    }
    for (i=0;i<5;i++) if (q[i]) q[i]->v->drop(q[i]);
    {
      View make=(View)((void **)a->v)[20];
      Object *p=NULL,*t=NULL;
      HRESULT alt;
      hr=make(a,w,f,4,8,width/2,height/2,&p);
      line("second=%08x present=%d",hr,!!p);
      counts(a,w,f);
      if (!hr && p) {
        line("xy=%d,%d size=%ux%u",read(p,30),read(p,31),read(p,32),read(p,33));
        line("app independent=%08x",read(p,7));
        line("app write=%08x",put(p,1));
        line("app both=%08x,%08x",read(v,7),read(p,7));
        line("second drop=%u",p->v->drop(p));
        line("app retained=%08x",read(v,7));
        line("app clear=%08x",put(v,0));
        line("app cleared=%08x",read(v,7));
        counts(a,w,f);
      }
      p=w;
      hr=make(a,w,f,4,8,width,height,&p);
      line("overhang=%08x present=%d",hr,!!p);
      if (!hr && p) {
        line("xy=%d,%d size=%ux%u",read(p,30),read(p,31),read(p,32),read(p,33));
        p->v->drop(p);
      }
      p=w;
      hr=make(a,w,f,0,0,0,height,&p);
      line("zero width=%08x cleared=%d same=%d",hr,!p,p==w);
      if (!hr && p) {
        line("reported=%ux%u",read(p,32),read(p,33));
        p->v->drop(p);
      }
      p=w;
      hr=make(a,w,f,0,0,width,0,&p);
      line("zero height=%08x cleared=%d same=%d",hr,!p,p==w);
      if (!hr && p) {
        line("reported=%ux%u",read(p,32),read(p,33));
        p->v->drop(p);
      }
      p=NULL;
      hr=make(a,w,f,width-1,height-1,1,1,&p);
      line("corner=%08x present=%d",hr,!!p);
      if (!hr && p) {
        line("xy=%d,%d size=%ux%u",read(p,30),read(p,31),read(p,32),read(p,33));
        p->v->drop(p);
      }
      edge(a,w,f,1,0,width,height);
      edge(a,w,f,0,1,width,height);
      edge(a,w,f,width,0,0,height);
      edge(a,w,f,0,height,width,0);
      edge(a,w,f,width+1,0,0,height);
      edge(a,w,f,0,height+1,width,0);
      edge(a,w,f,width,height,0,0);
      edge(a,w,f,0,0,0,0);
      counts(a,w,f);
      t=w;
      alt=v->v->query(v,&rm2,&t);
      line("unsupported same=%d",t==w);
      line("unsupported=%08x present=%d",alt,!!t);
      if (!alt && t) t->v->drop(t);
    }
    line("final=%u",v->v->drop(v));
    counts(a,w,f);
  }
  v=NULL;
  hr=((View)((void **)a->v)[20])(a,w,f,0,0,width,height,&v);
  line("again=%08x present=%d",hr,!!v);
  if (v && !hr) {
    Object *cam=NULL;
    HRESULT get;
    line("camera released=%u",f->v->drop(f));
    get=((Get)((void **)v->v)[25])(v,&cam);
    line("held camera=%08x present=%d",get,!!cam);
    if (!get && cam) f=cam;
    else ExitProcess(11);
  }
  if (peer) {
    Object *other=NULL;
    HRESULT second=((View)((void **)a->v)[20])(a,peer,f,0,0,width,height,&other);
    line("peer=%08x present=%d",second,!!other);
    line("device drop=%u",w->v->drop(w));
    if (!second && other) {
      check(other,26,peer,&ids[version==3?2:0]);
      other->v->drop(other);
    }
    peer->v->drop(peer);
  } else line("device drop=%u",w->v->drop(w));
  if (v && !hr) {
    Object *obj=f;
    HRESULT get=((Get)((void **)v->v)[26])(v,&obj);
    line("after device hr=%08x present=%d",get,!!obj);
    if (!get && obj && obj!=f) obj->v->drop(obj);
    line("viewport drop=%u",v->v->drop(v));
  }
  line("camera drop=%u",f->v->drop(f));
}
#endif

static void rgb(Object *root,int version) {
  IDirectDrawSurface *target=NULL;
  IDirect3D2 *d=NULL;
  IDirect3DDevice2 *dev=NULL;
  Object *d1=NULL,*first=NULL;
  HRESULT hr=IDirectDraw_CreateSurface(dd,&sd,&target,NULL);
  line("rgb=%u",version);
  if (version==1) {
    if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D,(void **)&d1);
    if (!hr) hr=IDirectDrawSurface_QueryInterface(target,&IID_IDirect3DRGBDevice,
                                                   (void **)&first);
    if (!hr) exercise(root,wrap(root,d1,first),NULL,version,128,64);
  } else {
    if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d);
    if (!hr) hr=IDirect3D2_CreateDevice(d,&IID_IDirect3DRGBDevice,target,&dev);
    if (!hr) exercise(root,wrap(root,d,dev),wrap(root,d,dev),version,128,64);
  }
  if (hr) ExitProcess(6);
  if (first) first->v->drop(first);
  if (d1) d1->v->drop(d1);
  if (dev) IDirect3DDevice2_Release(dev);
  if (d) IDirect3D2_Release(d);
  IDirectDrawSurface_Release(target);
}
static void fullscreen(Object *root) {
  HWND hwnd=CreateWindowA("STATIC","Retained device",WS_POPUP|WS_VISIBLE,
                          0,0,640,480,NULL,NULL,GetModuleHandleA(NULL),NULL);
  IDirectDrawSurface *primary=NULL,*back=NULL;
#ifdef VIEW_DEPTH
  IDirectDrawSurface *z=NULL;
  static DDSURFACEDESC depth;
#endif
  IDirect3D2 *d=NULL;
  IDirect3DDevice2 *dev=NULL;
  static DDSURFACEDESC desc;
  DDSCAPS caps={DDSCAPS_BACKBUFFER};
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
#ifdef VIEW_DEPTH
  depth.dwSize=sizeof(depth);
  depth.dwFlags=DDSD_CAPS|DDSD_WIDTH|DDSD_HEIGHT|DDSD_ZBUFFERBITDEPTH;
  depth.ddsCaps.dwCaps=DDSCAPS_ZBUFFER|DDSCAPS_VIDEOMEMORY;
  depth.dwWidth=640;
  depth.dwHeight=480;
  depth.dwZBufferBitDepth=16;
  if (!hr) hr=IDirectDraw_CreateSurface(dd,&depth,&z,NULL);
  if (!hr) hr=IDirectDrawSurface_AddAttachedSurface(back,z);
  line("depth=%08x",hr);
#endif
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d);
  if (!hr) hr=IDirect3D2_CreateDevice(d,&IID_IDirect3DHALDevice,back,&dev);
  line("hal=%08x",hr);
  if (!hr) exercise(root,wrap(root,d,dev),NULL,2,640,480);
  if (dev) IDirect3DDevice2_Release(dev);
  if (d) IDirect3D2_Release(d);
#ifdef VIEW_DEPTH
  if (z) IDirectDrawSurface_Release(z);
#endif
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
  output=CreateFileA("C:\\VIEW.TXT",GENERIC_WRITE,0,NULL,CREATE_ALWAYS,0,NULL);
  if (!draw || !create || create(&a) || draw(NULL,&dd,NULL) ||
      IDirectDraw_SetCooperativeLevel(dd,NULL,DDSCL_NORMAL)) ExitProcess(2);
  firstRoot=a;
  sd.dwSize=sizeof(sd);
  sd.dwFlags=DDSD_CAPS | DDSD_HEIGHT | DDSD_WIDTH | DDSD_PIXELFORMAT;
  sd.ddsCaps.dwCaps=DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE | DDSCAPS_SYSTEMMEMORY;
  sd.ddpfPixelFormat.dwSize=sizeof(DDPIXELFORMAT);
  sd.ddpfPixelFormat.dwFlags=DDPF_RGB;
  sd.ddpfPixelFormat.dwRGBBitCount=16;
  sd.ddpfPixelFormat.dwRBitMask=0xf800;
  sd.ddpfPixelFormat.dwGBitMask=0x07e0;
  sd.ddpfPixelFormat.dwBBitMask=0x001f;
  sd.dwWidth=128;
  sd.dwHeight=64;
#ifndef VIEW_DEPTH
  rgb(a,1);
#endif
  if (a->v->query(a,&rm2,&b)) ExitProcess(7);
#ifndef VIEW_DEPTH
  rgb(b,2);
#endif
  fullscreen(b);
  b->v->drop(b);
#ifndef VIEW_DEPTH
  if (a->v->query(a,&rm3,&b)) ExitProcess(8);
  rgb(b,3);
  b->v->drop(b);
#endif
  a->v->drop(a);
  IDirectDraw_Release(dd);
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
