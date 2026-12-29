/* SPDX-License-Identifier: MIT
 * Local, synthetic ShareTarget broad phase only. Build in the patched
 * source tree with and without CAMP_RUST_DENSE. No engine assets needed.
 */
#define main original_suite
#include "tests/c_api/dst_linux/test_dst_opt_linux_r17.c"
#undef main
#include <time.h>
#include <stdio.h>
#include <assert.h>

#ifdef CAMP_RUST_QUERY
extern void camp_test_note_move(int32_t, int32_t, const void *);
extern unsigned camp_test_refit_count(void);
#endif
enum { MAX_CELL=2048 };
static FakeEnt512 actors[MAX_CELL];
static void *actors_ptr[MAX_CELL];
static uint32_t labels[MAX_CELL][4];
static SjFindEntItem out[MAX_CELL+1];
static SjSpatialCell place;
static const uint32_t require_tag=101, block_tag=301;
static size_t scan(float x, float radius, size_t budget) {
  return sj_find_ent_scan_cells_raw(&place, &place+1, 32, x,0,8,radius,
                                    &require_tag,1,&block_tag,1,NULL,0,out,budget);
}
static double now(void) {
  struct timespec d;
  clock_gettime(CLOCK_THREAD_CPUTIME_ID,&d);
  return (double)d.tv_sec*1e9 + d.tv_nsec;
}
static void verify(unsigned n, size_t cap, float x, float r) {
  size_t count=0;
  out[cap].guid=0xfedc1234;
  size_t found=scan(x,r,cap);
  for (unsigned i=0; i<n; ++i) {
    float dx=x-*(float *)(actors[i].raw+0x1e8);
    float dz=8-*(float *)(actors[i].raw+0x1f0);
    float d=dx*dx+dz*dz;
    if (d>r*r || actors[i].raw[0x1f4] || labels[i][0]!=require_tag ||
        labels[i][2]==block_tag) continue;
    if(count<cap) {
      assert(out[count].guid==5000+i);
      assert(out[count].dist2==d);
    }
    ++count;
  }
  assert(count==found && out[cap].guid==0xfedc1234);
}
static void exercise(unsigned n, unsigned step) {
  memset(&place,0,sizeof(place));
  place.begin=actors_ptr; place.end=place.cap=actors_ptr+n;
  for (unsigned i=0;i<n;++i) {
    uint32_t *t=labels[i];
    t[0]= i%step==0 || i==n-1 ? require_tag : 102;
    t[1]=201;
    t[2]= i%13==0 ? block_tag : 302;
    t[3]=401;
    actors_ptr[i]=actors+i;
    init_fake_ent(actors+i,5000+i,(float)(i%16)+.25f,0,
                  (float)(i/16%16)+.25f,0,t,4);
  }
  sj_fe_test_snapshots(1);
  verify(n,n,8,22); verify(n,n,8,22);
#ifdef CAMP_RUST_DENSE
  if (step>=4 && n/step>32) assert(sj_fe_test_index_calls()>0);
#endif
  verify(n,5,9,7);
  const unsigned loops=4096;
  unsigned fingerprint=0;
  const double t=now();
  for (unsigned i=0;i<loops;i++) {
    float x=(float)((i*7)%16)+.25f;
    size_t h=scan(x,8,n);
    fingerprint=fingerprint*33u+(unsigned)h;
    for(unsigned j=0;j<h;++j) fingerprint=fingerprint*65599u+out[j].guid;
  }
  double cost=(now()-t)/loops;
  /* Check stale positives, retirement, a newly blocked target, a
     newly eligible entity and a moved cell, always in encounter order. */
  labels[step][0]=102;
  actors[2*step].raw[0x1f4]=1;
  verify(n,n,8,22);
  labels[3*step][2]=block_tag;
  sj_fe_test_add_tag(block_tag);
  verify(n,n,8,22);
  labels[1][0]=require_tag;
  sj_fe_test_add_tag(require_tag);
  verify(n,n,8,22);
#ifdef CAMP_RUST_QUERY
  /* Cross the query circle twice without changing spatial cells. */
  unsigned changes=camp_test_refit_count();
  verify(n,n,8,8);
  *(float *)(actors[1].raw+0x1e8)=8;
  camp_test_note_move(0,0,actors+1);
  verify(n,n,8,8);
  *(float *)(actors[1].raw+0x1e8)=1.25f;
  camp_test_note_move(0,0,actors+1);
  verify(n,n,8,8);
  assert(camp_test_refit_count()==changes+2);
  /* Switch to the dirty bitmap. All positions must still be fresh. */
  for (unsigned j=1;j<=10;++j) {
    *(float *)(actors[j].raw+0x1e8)=8;
    camp_test_note_move(0,0,actors+j);
  }
  verify(n,n,8,8);
  assert(camp_test_refit_count()==changes+3);
  for (unsigned j=0; j<n; j+=7) {
    *(float *)(actors[j].raw+0x1e8)=(float)(j%9)+.75f;
    camp_test_note_move(0,0,actors+j);
  }
  verify(n,n,8,8);
  assert(camp_test_refit_count()==changes+4);
#endif
  *(float *)(actors[1].raw+0x1e8)=30;
  sj_fe_test_move_cell(0,0);
  verify(n,n,8,8);
  printf("GROUP %u %u %.1f %u\n",n,step,cost,fingerprint);
}
int main(void) {
  exercise(192,12); /* existing short list */
  exercise(192,4);
  exercise(513,12); /* odd final group of two */
  exercise(1157,19); /* odd final group of four */
  exercise(2048,24);
  exercise(192,1); /* full scan */
  puts("DENSE OK");
  return 0;
}
