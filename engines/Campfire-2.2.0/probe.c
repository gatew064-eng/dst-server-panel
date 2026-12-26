/* Native VM smoke workload. Contains no game files, identifiers or networking. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include "luajit.h"

#include "lj_dispatch.h"
static void slots(lua_State *L) {
  static const uint32_t sizes[] = {16,24,32,40,48,56,64,72,80,88,96,112,128,160,192,256,320,384,448,512,768,832,1024,1536,1600,200,208,224,240,264,288,352,416,480,520,576,640,704,896,960,1032,1152,1280,1408};
  global_State *g=G(L);
  GG_State *gg=G2GG(g);
  size_t live=0;
  for (unsigned i=0;i<SJ_SLAB_NCLASSES;++i) {
#ifdef SJ_SLAB_HOT_CLASSES
    SJSlabBin *bin=i<25?&g->sj_slab.bins[i]:&gg->camp_bins[i-25];
    SJSlabChunk *ch=i<25?gg->sj_slab_chunks[i]:gg->camp_chunks[i-25];
#else
    SJSlabBin *bin=&g->sj_slab.bins[i];
    SJSlabChunk *ch=gg->sj_slab_chunks[i];
#endif
    size_t slots=0,unused=bin->bump?(bin->bump_end-bin->bump)/sizes[i]:0;
    for(;ch;ch=ch->next) slots+=ch->total_slots;
    if (slots<bin->free_cnt+unused) abort();
    live+=(slots-bin->free_cnt-unused)*sizes[i];
  }
  printf("slots_bytes=%zu ",live);
}
static int native_field(lua_State *L) {
  const char *k=luaL_checkstring(L,2);
  lua_getfield(L,1,k);
  return 1;
}

static long resident(void) {
  long rss=-1;
  FILE *f=fopen("/proc/self/smaps_rollup","r");
  if(f) {
    char buf[240];
    while(fgets(buf,sizeof buf,f))
      if(sscanf(buf,"Rss: %ld",&rss)==1) break;
    fclose(f);
  }
  return rss;
}
static int sample(lua_State *L) {
  size_t ready=starvejit_prefault_reserve(L,16u<<20);
  slots(L);
  printf("%s rss_kib=%ld ready_kib=%zu heap_kib=%d\n",luaL_checkstring(L,1),resident(),ready/1024,lua_gc(L,LUA_GCCOUNT,0));
  return 0;
}
static int tick(lua_State *L) {
  starvejit_jit_frame_reset(L);
  starvejit_gc_step_budget(L,0.001f);
  return 0;
}
int main(int argc,char **argv) {
  setbuf(stdout,NULL);
  lua_State *L=luaL_newstate();
  if(!L) return 2;
  luaL_openlibs(L);
  luaJIT_setmode(L,0,LUAJIT_MODE_ENGINE|LUAJIT_MODE_ON);
  lua_register(L,"sample",sample);
  lua_register(L,"tick",tick);
  lua_register(L,"native_field",native_field);
  if(luaL_loadfile(L,argc>=2?argv[1]:"workload.lua")||lua_pcall(L,0,1,0)) {
    fprintf(stderr,"workload error: %s\n",lua_tostring(L,-1));return 3;
  }
  SJRuntimeSnapshot stats={0};
  starvejit_get_runtime_snapshot(L,&stats);
  printf("checksum=%d baseline=%llu failed=%llu traces=%llu\n",(int)lua_tointeger(L,-1),
    (unsigned long long)stats.mjit_compiled_funcs,(unsigned long long)stats.mjit_failed_funcs,
    (unsigned long long)stats.traces_compiled);
  int ok=lua_tointeger(L,-1)==76507500 && stats.mjit_compiled_funcs>0;
  lua_close(L);
  return ok?0:4;
}
