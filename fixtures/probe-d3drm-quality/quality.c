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
static IDirectDraw *dd;
static DDSURFACEDESC sd;
static Object *wrap(Object *root, void *owner, void *dev) {
  Object *result=NULL;
  HRESULT hr=((Wrap)((void **)root->v)[16])(root,owner,dev,&result);
  line("create=%08x present=%d",hr,!!result);
  return hr ? NULL : result;
}

typedef HRESULT (WINAPI *Set)(Object *,DWORD);
static DWORD read(Object *v,int slot) {
  return ((Read)((void **)v->v)[slot])(v);
}
static DWORD state(IDirect3DDevice2 *d,D3DRENDERSTATETYPE key) {
  DWORD value=0;
  HRESULT hr=IDirect3DDevice2_GetRenderState(d,key,&value);
  return hr ? hr : value;
}
static void sample(Object *v, IDirect3DDevice2 *d) {
  line("quality=%x texture=%x dither=%x shades=%u",
       read(v,30),read(v,32),read(v,24),read(v,25));
  if (d) line("fill=%x shade=%x dither=%x mag=%x min=%x",
    state(d,D3DRENDERSTATE_FILLMODE),state(d,D3DRENDERSTATE_SHADEMODE),
    state(d,D3DRENDERSTATE_DITHERENABLE),state(d,D3DRENDERSTATE_TEXTUREMAG),
    state(d,D3DRENDERSTATE_TEXTUREMIN));
}
static void exercise(Object *w, IDirect3DDevice2 *d, Object *other) {
  Object *v[3]={NULL};
  unsigned i;
  static const DWORD cases[][2]={
    {21,0x89},{21,0x88},{21,0x80},{21,0x40},{21,0},{21,0x8a},
    {22,1},{22,0},{22,2},{22,3},{22,4},{22,5},
    {19,0},{19,1},{19,2},{19,1},{20,64},{20,256},{20,16},
    {20,1},{20,0},{20,2},{20,3},{20,4},{20,7},{20,8},{20,15},{20,16},
    {20,24},{20,31},{20,32},{20,33},{20,48},{20,63},{20,64},{20,96},
    {20,127},{20,128},{20,129},{20,255},{20,256},{20,257},{20,512},
    {20,32},{21,0x88},{21,0x89},{21,0x88},{21,0x89},
    {21,0x80000000},{21,0x80000089},{21,0x88},
    {22,6},{22,0x80000000},{22,0},
    {19,0xffffffff},{19,0x80000000},{19,1},
    {19,0},{20,64},{21,0x40},{22,1}
  };
  if (!w) ExitProcess(3);
  for (i=0;i<3;i++) {
    if (w->v->query(w,&ids[i],&v[i])) ExitProcess(5);
    sample(v[i],NULL);
  }
  sample(w,d);
  if (d) {
    HRESULT hr=IDirect3DDevice2_SetRenderState(d,D3DRENDERSTATE_FILLMODE,D3DFILL_WIREFRAME);
    if (!hr) hr=IDirect3DDevice2_SetRenderState(d,D3DRENDERSTATE_SHADEMODE,D3DSHADE_FLAT);
    if (!hr) hr=IDirect3DDevice2_SetRenderState(d,D3DRENDERSTATE_DITHERENABLE,TRUE);
    if (!hr) hr=IDirect3DDevice2_SetRenderState(d,D3DRENDERSTATE_TEXTUREMAG,D3DFILTER_LINEAR);
    if (!hr) hr=IDirect3DDevice2_SetRenderState(d,D3DRENDERSTATE_TEXTUREMIN,D3DFILTER_LINEAR);
    line("direct=%08x",hr);
    sample(w,d);
  }
  w->v->drop(w);
  for (i=0;i<sizeof(cases)/sizeof(cases[0]);i++) {
    Object *writer=v[i%3];
    DWORD k=cases[i][0],arg=cases[i][1];
    HRESULT hr=((Set)((void **)writer->v)[k])(writer,arg);
    line("view=%u slot=%u value=%x hr=%08x",1+i%3,k,arg,hr);
    sample(v[(i+1)%3],d);
  }
  if (other) {
    static const DWORD values[]={1,128,0x89,5};
    for (i=0;i<4;i++) {
      HRESULT hr=((Set)((void **)other->v)[19+i])(other,values[i]);
      line("other slot=%u value=%x hr=%08x",19+i,values[i],hr);
    }
    line("other live");
    sample(other,d);
    line("first live");
    sample(v[0],d);
  }
  for (i=0;i<3;i++) v[i]->v->drop(v[i]);
}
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
    if (!hr) exercise(wrap(root,d1,first),NULL,NULL);
  } else {
    if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d);
    if (!hr) hr=IDirect3D2_CreateDevice(d,&IID_IDirect3DRGBDevice,target,&dev);
    if (!hr) {
      Object *w=wrap(root,d,dev);
      Object *other=wrap(root,d,dev);
      if (!other) ExitProcess(9);
      line("other same=%d",other==w);
      sample(other,dev);
      exercise(w,dev,other);
      line("other after");
      sample(other,dev);
      other->v->drop(other);
    }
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
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d);
  if (!hr) hr=IDirect3D2_CreateDevice(d,&IID_IDirect3DHALDevice,back,&dev);
  line("hal=%08x",hr);
  if (!hr) exercise(wrap(root,d,dev),dev,NULL);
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
  output=CreateFileA("C:\\QUALITY.TXT",GENERIC_WRITE,0,NULL,CREATE_ALWAYS,0,NULL);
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
  sd.dwWidth=128;
  sd.dwHeight=64;
  rgb(a,1);
  if (a->v->query(a,&rm2,&b)) ExitProcess(7);
  rgb(b,2);
  fullscreen(b);
  b->v->drop(b);
  if (a->v->query(a,&rm3,&b)) ExitProcess(8);
  rgb(b,3);
  b->v->drop(b);
  a->v->drop(a);
  IDirectDraw_Release(dd);
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
