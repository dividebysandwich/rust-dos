#define COBJMACROS
#include <windows.h>
#include <d3d.h>
static HANDLE output;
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
typedef HRESULT (WINAPI *Draw)(GUID *, IDirectDraw **, IUnknown *);

static ULONG refs(void *obj) {
  IUnknown *u=obj;
  if (!u) return 0;
  IUnknown_AddRef(u);
  return IUnknown_Release(u);
}

// A surface-created Direct3D 1 device and the same view obtained
// from a Direct3D 2 device can have different sets of interfaces.
static void inspect(IDirect3DDevice *v1, IDirectDrawSurface *s, IDirectDrawSurface4 *f) {
  static const GUID *ids[]={&IID_IUnknown,&IID_IDirect3DDevice,
                            &IID_IDirect3DDevice2,&IID_IDirect3DDevice3,
                            &IID_IDirectDrawSurface,&IID_IDirectDrawSurface4};
  unsigned i;
  ULONG added=IDirect3DDevice_AddRef(v1);
  line("add=%u s1=%u s4=%u",added,refs(s),refs(f));
  line("balance=%u",IDirect3DDevice_Release(v1));
  for (i=0;i<6;i++) {
    IUnknown *other=(IUnknown *)v1;
    HRESULT hr=IDirect3DDevice_QueryInterface(v1,ids[i],(void **)&other);
    line("query=%u hr=%08x present=%d same=%d first=%u view=%u",
         i,hr,!!other,other==(IUnknown *)v1,refs(v1),SUCCEEDED(hr) ? refs(other) : 0);
    if (SUCCEEDED(hr) && other) {
      line("target=%d s1=%u s4=%u",other==(IUnknown *)s,refs(s),refs(f));
      line("view release=%u",IUnknown_Release(other));
    }
  }
}

static void test(IDirectDraw *dd, int hal, int born4, int via, int early) {
  IDirectDraw4 *dd4=NULL;
  IDirectDrawSurface *first=NULL,*front=NULL;
  IDirectDrawSurface4 *fourth=NULL,*front4=NULL;
  IDirect3D *d1=NULL;
  IDirect3D2 *d2=NULL;
  IDirect3DDevice *v1=NULL;
  IDirect3DDevice2 *v2=NULL;
  DDSCAPS caps={DDSCAPS_BACKBUFFER};
  DDSCAPS2 caps2={DDSCAPS_BACKBUFFER};
  static DDSURFACEDESC sd;
  static DDSURFACEDESC2 sd2;
  const GUID *model=hal ? &IID_IDirect3DHALDevice : &IID_IDirect3DRGBDevice;
  HRESULT hr=IDirectDraw_QueryInterface(dd,&IID_IDirectDraw4,(void **)&dd4);
  line("hal=%d born4=%d via=%d early=%d",hal,born4,via,early);
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D,(void **)&d1);
  if (!hr) hr=IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d2);
  if (hr) goto done;
  sd.dwSize=sizeof(sd);
  sd2.dwSize=sizeof(sd2);
  if (hal==2) {
    // Match the offscreen target in win32_d3d_tests.
    static DDSURFACEDESC offscreen;
    offscreen.dwSize=sizeof(offscreen);
    offscreen.dwFlags=DDSD_CAPS|DDSD_WIDTH|DDSD_HEIGHT;
    offscreen.dwWidth=offscreen.dwHeight=64;
    offscreen.ddsCaps.dwCaps=DDSCAPS_OFFSCREENPLAIN|DDSCAPS_3DDEVICE;
    hr=IDirectDraw_CreateSurface(dd,&offscreen,&first,NULL);
  } else if (hal) {
    sd.dwFlags=sd2.dwFlags=DDSD_CAPS|DDSD_BACKBUFFERCOUNT;
    sd.ddsCaps.dwCaps=sd2.ddsCaps.dwCaps=DDSCAPS_PRIMARYSURFACE|
      DDSCAPS_FLIP|DDSCAPS_COMPLEX|DDSCAPS_VIDEOMEMORY|DDSCAPS_3DDEVICE;
    sd.dwBackBufferCount=sd2.dwBackBufferCount=1;
    if (born4) {
      hr=IDirectDraw4_CreateSurface(dd4,&sd2,&front4,NULL);
      if (!hr) hr=IDirectDrawSurface4_GetAttachedSurface(front4,&caps2,&fourth);
    } else {
      hr=IDirectDraw_CreateSurface(dd,&sd,&front,NULL);
      if (!hr) hr=IDirectDrawSurface_GetAttachedSurface(front,&caps,&first);
    }
  } else {
    sd.dwFlags=sd2.dwFlags=DDSD_CAPS|DDSD_HEIGHT|DDSD_WIDTH|DDSD_PIXELFORMAT;
    sd.ddsCaps.dwCaps=sd2.ddsCaps.dwCaps=DDSCAPS_OFFSCREENPLAIN|
      DDSCAPS_3DDEVICE|DDSCAPS_SYSTEMMEMORY;
    sd.dwWidth=sd.dwHeight=sd2.dwWidth=sd2.dwHeight=128;
    sd.ddpfPixelFormat.dwSize=sizeof(DDPIXELFORMAT);
    sd.ddpfPixelFormat.dwFlags=DDPF_RGB;
    sd.ddpfPixelFormat.dwRGBBitCount=16;
    sd.ddpfPixelFormat.dwRBitMask=0xf800;
    sd.ddpfPixelFormat.dwGBitMask=0x07e0;
    sd.ddpfPixelFormat.dwBBitMask=0x001f;
    sd2.ddpfPixelFormat=sd.ddpfPixelFormat;
    if (born4) hr=IDirectDraw4_CreateSurface(dd4,&sd2,&fourth,NULL);
    else hr=IDirectDraw_CreateSurface(dd,&sd,&first,NULL);
  }
  if (!hr && born4 && via!=4)
    hr=IDirectDrawSurface4_QueryInterface(fourth,&IID_IDirectDrawSurface,(void **)&first);
  if (!hr && !born4 && via==4)
    hr=IDirectDrawSurface_QueryInterface(first,&IID_IDirectDrawSurface4,(void **)&fourth);
  if (hr) goto done;
  line("before a=%u b=%u d1=%u d2=%u",refs(first),refs(fourth),refs(d1),refs(d2));
  if (via==1 || via==4)
    v1=(IDirect3DDevice *)(via==1 ? (void *)first : (void *)fourth);
  if (via==1) hr=IDirectDrawSurface_QueryInterface(first,model,(void **)&v1);
  if (via==4) hr=IDirectDrawSurface4_QueryInterface(fourth,model,(void **)&v1);
  if (hr) {
    line("cleared=%d",v1==NULL);
    v1=NULL;
  }
  if (via==2) {
    hr=IDirect3D2_CreateDevice(d2,model,first,&v2);
    if (!hr) hr=IDirect3DDevice2_QueryInterface(v2,&IID_IDirect3DDevice,(void **)&v1);
  }
  line("create=%08x v1=%u v2=%u a=%u b=%u d1=%u d2=%u",hr,
       refs(v1),refs(v2),refs(first),refs(fourth),refs(d1),refs(d2));
  if (!hr && v1 && early) {
    IDirectDrawSurface *again=NULL;
    line("extra=%u",IDirect3DDevice_AddRef(v1));
    line("caller=%u",IDirectDrawSurface_Release(first));
    first=NULL;
    line("balance=%u",IDirect3DDevice_Release(v1));
    hr=IDirect3DDevice_QueryInterface(v1,&IID_IDirectDrawSurface,(void **)&again);
    line("surface=%08x refs=%u",hr,refs(again));
    if (again) line("surface drop=%u",IDirectDrawSurface_Release(again));
  } else if (!hr && v1) inspect(v1,first,fourth);
  if (v1) line("v1 release=%u",IDirect3DDevice_Release(v1));
  if (v2) line("v2 release=%u",IDirect3DDevice2_Release(v2));
  line("after a=%u b=%u d1=%u d2=%u",refs(first),refs(fourth),refs(d1),refs(d2));
  hr=0;
done:
  if (hr) line("setup=%08x",hr);
  if (first) IDirectDrawSurface_Release(first);
  if (fourth) IDirectDrawSurface4_Release(fourth);
  if (front) IDirectDrawSurface_Release(front);
  if (front4) IDirectDrawSurface4_Release(front4);
  if (d1) IDirect3D_Release(d1);
  if (d2) IDirect3D2_Release(d2);
  if (dd4) IDirectDraw4_Release(dd4);
}

static HRESULT WINAPI device(GUID *id, LPSTR desc, LPSTR name,
                             LPD3DDEVICEDESC hw, LPD3DDEVICEDESC sw, LPVOID context) {
  unsigned i;
  for (i=0;i<sizeof(GUID);i++)
    if (((BYTE *)id)[i]!=((const BYTE *)&IID_IDirect3DHALDevice)[i]) return D3DENUMRET_OK;
  *(int *)context=1;
  return D3DENUMRET_OK;
}

void start(void) {
  Draw draw=(Draw)GetProcAddress(LoadLibraryA("ddraw"),"DirectDrawCreate");
  IDirectDraw *dd=NULL;
  HWND hwnd=CreateWindowA("STATIC","Device interfaces",WS_POPUP|WS_VISIBLE,
                          0,0,640,480,NULL,NULL,GetModuleHandleA(NULL),NULL);
  IDirect3D2 *d2=NULL;
  int i,j,hal=0;
  output=CreateFileA("C:\\DEVQI.TXT",GENERIC_WRITE,0,NULL,CREATE_ALWAYS,0,NULL);
  if (!hwnd || !draw || draw(NULL,&dd,NULL) ||
      IDirectDraw_SetCooperativeLevel(dd,NULL,DDSCL_NORMAL)) ExitProcess(2);
  if (IDirectDraw_QueryInterface(dd,&IID_IDirect3D2,(void **)&d2) ||
      IDirect3D2_EnumDevices(d2,device,&hal)) ExitProcess(4);
  line("advertised HAL=%d",hal);
  IDirect3D2_Release(d2);
  for (i=0;i<=1;i++) {
    if (i && (IDirectDraw_SetCooperativeLevel(dd,hwnd,DDSCL_EXCLUSIVE|DDSCL_FULLSCREEN) ||
              IDirectDraw_SetDisplayMode(dd,640,480,16))) ExitProcess(3);
    for (j=0;j<=1;j++) {
      test(dd,i,j,1,0);
      test(dd,i,j,1,1);
      test(dd,i,j,4,0);
      test(dd,i,j,2,0);
    }
  }
  test(dd,2,0,1,0);
  test(dd,2,0,1,1);
  IDirectDraw_RestoreDisplayMode(dd);
  IDirectDraw_SetCooperativeLevel(dd,hwnd,DDSCL_NORMAL);
  IDirectDraw_Release(dd);
  DestroyWindow(hwnd);
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
