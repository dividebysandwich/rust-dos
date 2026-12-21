// Viewport and Viewport2 have these six methods in the same slots.
int _fltused;
typedef HRESULT (WINAPI *SetDistance)(Object *, float);
typedef float (WINAPI *GetDistance)(Object *);

static DWORD distanceBits(Object *v,int slot) {
  union { float value; DWORD bits; } u;
  u.value=((GetDistance)((void **)v->v)[slot])(v);
  return u.bits;
}

static void distances(Object *v) {
  DWORD front=distanceBits(v,36);
  DWORD back=distanceBits(v,35);
  DWORD field=distanceBits(v,34);
  line("front=%08x back=%08x field=%08x",front,back,field);
}

static void setDistance(Object *v,Object *other,int slot,float value) {
  HRESULT hr=((SetDistance)((void **)v->v)[slot])(v,value);
  line("set=%d hr=%08x",slot,hr);
  distances(other);
}

#ifdef VIEW_SPECIAL
typedef void (__cdecl *Notify)(Object *,void *);
typedef HRESULT (WINAPI *Register)(Object *,Notify,void *);

static void __cdecl readOnDestroy(Object *obj,void *expected) {
  line("destroy same=%u",obj==expected);
  if (obj==expected) distances(obj);
}
#endif

static void exercise(Object *a,Object *w,Object *peer,unsigned version,
                     DWORD width,DWORD height) {
  Object *f=NULL,*v=NULL,*first=NULL,*second=NULL;
  HRESULT hr;
  if (!w || ((Frame)((void **)a->v)[4])(a,NULL,&f) || !f) ExitProcess(3);
  line("quality=%08x",((Put)((void **)w->v)[21])(w,0x89));
  line("dither=%08x",((Put)((void **)w->v)[19])(w,0));
  hr=((View)((void **)a->v)[20])(a,w,f,0,0,width,height,&v);
  if (hr || !v || v->v->query(v,&view[0],&first) ||
      v->v->query(v,&view[1],&second)) ExitProcess(4);
#ifdef VIEW_RESTORE
  Sleep(10000);
#endif
  distances(first);
  distances(second);
  setDistance(v,v,14,0.1f);
  setDistance(v,v,15,250.0f);
  setDistance(v,v,16,0.75f);
  distances(second);
#ifdef VIEW_RESTORE
  Sleep(10000);
#endif
  setDistance(second,first,14,2.0f);
  setDistance(second,first,15,500.0f);
  setDistance(second,first,16,1.25f);
#ifdef VIEW_SPECIAL
  {
    Object *other=NULL;
    union { DWORD bits; float value; } sample;
    int slot;
    hr=((View)((void **)a->v)[20])(a,w,f,0,0,width,height,&other);
    if (hr || !other) ExitProcess(5);
    line("other");
    distances(other);
    setDistance(other,other,14,3.0f);
    setDistance(other,other,15,300.0f);
    setDistance(other,other,16,1.5f);
    hr=((Register)((void **)other->v)[4])(other,readOnDestroy,other);
    line("register=%08x",hr);
    line("original");
    distances(first);
    other->v->drop(other);
    distances(second);
    for (slot=14;slot<=16;slot++) {
      line("quiet NaN");
      sample.bits=0x7fc00000;
      setDistance(first,second,slot,sample.value);
      if (slot==14) setDistance(second,first,15,200.0f);
      line("positive infinity");
      sample.bits=0x7f800000;
      setDistance(second,first,slot,sample.value);
      if (slot==14) {
        setDistance(first,second,15,100.0f);
        setDistance(first,second,15,sample.value);
      }
      line("negative infinity");
      sample.bits=0xff800000;
      setDistance(first,second,slot,sample.value);
      line("restore");
      setDistance(second,first,slot,slot==15 ? 500.0f : 2.0f);
    }
  }
#endif
#ifdef VIEW_RANGE
  setDistance(first,second,14,0.0f);
  setDistance(second,first,14,-1.0f);
  setDistance(first,second,16,0.0f);
  setDistance(second,first,16,-1.0f);
  setDistance(first,second,15,2.0f);
  setDistance(second,first,15,1.0f);
  setDistance(first,second,15,0.0f);
  setDistance(second,first,15,-1.0f);
  setDistance(first,second,15,10.0f);
  setDistance(second,first,14,10.0f);
  setDistance(first,second,14,12.0f);
  setDistance(second,first,14,1.0f);
#endif
  first->v->drop(first);
#ifdef VIEW_SECOND_RELEASE
  v->v->drop(v);
  line("release2=%u",second->v->drop(second));
#else
  second->v->drop(second);
  v->v->drop(v);
#endif
  f->v->drop(f);
  w->v->drop(w);
  if (peer) peer->v->drop(peer);
}
