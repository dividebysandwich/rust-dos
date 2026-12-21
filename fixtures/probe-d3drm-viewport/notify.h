typedef void (__cdecl *Notify)(Object *,void *);
typedef HRESULT (WINAPI *Change)(Object *,Notify,void *);
static Object *firstView,*secondView;
static unsigned called;
static int keys[]={10,20};

static void __cdecl notify(Object *obj,void *key) {
#ifdef VIEW_RESTORE
  if (called==0 && *(int *)key==20) Sleep(10000);
#endif
  ++called;
  line("callback key=%d first=%d second=%d",*(int *)key,
       obj==firstView,obj==secondView);
}

static void change(Object *v,int slot,int i) {
  HRESULT hr=((Change)((void **)v->v)[slot])(v,notify,&keys[i]);
  line("%s key=%d hr=%08x refs=%u",slot==4?"add":"delete",keys[i],hr,refs(v));
}

static void exercise(Object *a,Object *w,Object *peer,unsigned version,
                     DWORD width,DWORD height) {
  Object *f=NULL,*v=NULL;
  HRESULT hr;
  if (!w || ((Frame)((void **)a->v)[4])(a,NULL,&f) || !f) ExitProcess(3);
  hr=((View)((void **)a->v)[20])(a,w,f,0,0,width,height,&v);
  if (hr || !v || v->v->query(v,&view[0],&firstView) ||
      v->v->query(v,&view[1],&secondView)) ExitProcess(4);
  called=0;
  line("originalFirst=%d",v==firstView);
#ifdef VIEW_RESTORE
  if (version==1) Sleep(10000);
#endif
  change(firstView,4,0);
#ifdef VIEW_DUPLICATE
  change(firstView,4,0);
  change(secondView,5,0);
#else
  change(secondView,4,1);
  if (version==1) change(secondView,5,0);
  if (version==3) {
    change(firstView,5,1);
    change(firstView,5,1);
  }
#endif
#ifdef VIEW_RESTORE
  if (version==1) Sleep(10000);
#endif
  v->v->drop(v);
  line("penultimate=%u",firstView->v->drop(firstView));
  line("before=%u",called);
  line("final=%u",secondView->v->drop(secondView));
  line("after=%u",called);
  f->v->drop(f);
  w->v->drop(w);
  if (peer) peer->v->drop(peer);
}
