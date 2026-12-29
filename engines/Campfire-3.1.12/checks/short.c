/* SPDX-License-Identifier: MIT */
/* Isolated C API workload, no game installation or saved world. */
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include "luajit.h"
#include "lj_obj.h"
static double micros(void) {
  struct timespec t;
  clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);
  return t.tv_sec*1e6+t.tv_nsec*.001;
}
static int anon_kib;
static int pss(void) {
  FILE *f = fopen("/proc/self/smaps_rollup","r");
  int n=-1;
  anon_kib=-1;
  if(f){
    char line[160];
    while(fgets(line,sizeof line,f)){
      if(sscanf(line,"Pss: %d",&n)==1) continue;
      if(sscanf(line,"Pss_Anon: %d",&anon_kib)==1) break;
    }
    fclose(f);
  }
  return n;
}
static int clock_us(lua_State *L){lua_pushnumber(L,micros());return 1;}
static int tick(lua_State *L) {
  starvejit_jit_frame_reset(L);
  starvejit_gc_step_budget(L,.001f);
  return 0;
}
static void gcwork(lua_State *L) {
  enum {N=32768};
  lua_gc(L,LUA_GCCOLLECT,0);
  int base=pss(),top=-1,end=-1,ab=anon_kib,atop=-1,ae=-1;
  uint64_t before=G(L)->gc.total,peak=0,after=0,epoch=G(L)->sj_mjit_gc_epoch;
  unsigned joint=0,checks=0;
  double us=0,free_us=0,at[5],gc[5];
  for(unsigned pass=0;pass<5;pass++){
    lua_gc(L,LUA_GCSTOP,0);
    double start=micros();
    for(unsigned i=0;i<N;i++){
      unsigned count=i%4==0 ? 8 : 16+((i>>6)%15);
      GCtab *t;
      if(i&1){
        t=starvejit_tab_new_array_nothrow(L,count);
      }else{
        lua_createtable(L,count,0);
        t=tabV(L->top-1);
        --L->top;
      }
      assert(t && t->asize==count+1 && t->hmask==0);
      joint+=t->colo>0;
      TValue *v=tvref(t->array);
      for(unsigned k=0;k<=count;k++){
         assert(tvisnil(&v[k]));setnumV(&v[k],(double)(i+k));
      }
    }
    us+=(at[pass]=micros()-start);
    if(pass==0){top=pss();atop=anon_kib;peak=G(L)->gc.total;}
    start=micros();
    lua_gc(L,LUA_GCRESTART,0);
    lua_gc(L,LUA_GCCOLLECT,0);
    free_us+=(gc[pass]=micros()-start);
    after=G(L)->gc.total;
    assert(G(L)->sj_mjit_gc_epoch-epoch==N*(pass+1u));
    assert(after==before); checks+=N;
    if(pass==0){end=pss();ae=anon_kib;}
  }
  int repeated=pss(), ar=anon_kib;
  for(unsigned i=0;i<12;i++) starvejit_prefault_reserve(L,16u<<20);
  int idle=pss();
  assert(G(L)->gc.total==before);
  printf("REUSE pss_kib=%d/%d anon_kib=%d/%d\n",repeated,idle,ar,anon_kib);
  printf("ANON before=%d top=%d after=%d\n",ab,atop,ae);
  printf("WINDOWS alloc=%.0f,%.0f,%.0f,%.0f,%.0f gc=%.0f,%.0f,%.0f,%.0f,%.0f\n",at[0],at[1],at[2],at[3],at[4],gc[0],gc[1],gc[2],gc[3],gc[4]);
  printf("GC tables=%u joint=%u alloc_us=%.0f sweep_us=%.0f heap_B=%llu/%llu/%llu pss_KiB=%d/%d/%d\n",
    checks,joint,us,free_us,(unsigned long long)before,(unsigned long long)peak,(unsigned long long)after,base,top,end);
}
int main(int argc,char **argv) {
  setbuf(stdout,NULL);
  lua_State *L=luaL_newstate(); assert(L && argc==2);
  luaL_openlibs(L);
  luaJIT_setmode(L,0,LUAJIT_MODE_ENGINE|LUAJIT_MODE_ON);
  lua_register(L,"clock_us",clock_us);
  lua_register(L,"tick",tick);
  const char *last=strrchr(argv[1], '/');
  if(strcmp(last ? last+1 : argv[1], "gc.lua")==0)gcwork(L);
  if(luaL_loadfile(L,argv[1]) || lua_pcall(L,0,0,0)){
    fprintf(stderr,"FAIL %s\n",lua_tostring(L,-1));return 2;
  }
  lua_close(L);return 0;
}
