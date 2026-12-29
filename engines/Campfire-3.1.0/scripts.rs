// SPDX-License-Identifier: MIT
//! Optional specializations for three verified vanilla Lua chunks.
//! Version gates are compatibility checks only. All changes are in an
//! ephemeral parser buffer. No source line or file on disk is replaced.
use core::{ptr, slice};

const FAN:&[u8]=b"local angles=_cf_nav and _cf_nav(attempts,attempt_angle,PI,TWOPI,table.insert,math.floor,ipairs) if not angles then ";
const EVENTS:&[u8]=b"local a,b,c,d if _cf_list then a,b,c,d=_cf_list(listeners,pairs,ipairs,table.insert) end if a then a(self,data) if b then b(self,data) end if c then c(self,data) end if d then d(self,data) end elseif a==nil then ";
// The original loop breaks its inner scan on reaching the target. The
// remaining x columns still make their first test. Keep those calls and
// hand off accepted edges only after the current predicate batch ends.
const ROOM:&[u8]=b"local _cf_seen,_cf_left local step=_cf_room and type(maxy)=='number' and _cf_room(minx,miny,width,maxy-miny+1,fx,fy,tx,ty,table.insert) if step then local x,y=fx,fy while x do local mask,bit,hit=0,1,false for dx=-1,1 do for dy=-1,1 do if dx~=0 or dy~=0 then local a,b=x+dx,y+dy if not IsTileInvalidForPathing(map,a,b) then if a==tx and b==ty then hit=true break end mask=mask+bit end bit=bit*2 end if hit then break end end end if hit then return true end local u,v,q=step(mask) if u==false then _cf_seen,_cf_left=v,q break end x,y=u,v end if not x then return false end end ";

/// (offset to edit, exact expected prefix, bytes to skip, new text).
type Change = (usize, &'static [u8], usize, &'static [u8]);
const FAN_PLAN:&[Change]=&[
 (10522,b"function FindValidPositionByFan(",0,b"local _cf_nav=rawget(_G,'starvejit') _cf_nav=type(_cf_nav)=='table' and _cf_nav.campfire_fan "),
 (10671,b"local tmp_angles",0,FAN),
 (10888,b"local angles",6,b""),
 (11178,b"for i, v in ipairs(angles)",0,b"end "),
];
const ROOM_PLAN:&[Change]=&[
 (46938,b"local function IsPathClear_Internal(",0,b"local _cf_room=rawget(_G,'starvejit') _cf_room=type(_cf_room)=='table' and _cf_room.campfire_room "),
 (47580,b"local visited = {}",0,ROOM),
 (47596,b"{}",0,b"_cf_seen or "),
 (47655,b"{ { fx, fy } }",0,b"_cf_left or "),
];
const EVENT_PLAN:&[Change]=&[
 (38458,b"function EntityScript:PushEvent_Internal(",0,b"local _cf_list=rawget(_G,'starvejit') _cf_list=type(_cf_list)=='table' and _cf_list.campfire_listeners "),
 (38772,b"local tocall = {}",0,EVENTS),
 (39055,b"\n        end",0,b" end"),
];

fn stamp(s: &[u8]) -> u64 {
    s.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ (*b as u64)).wrapping_mul(0x100_0000_01b3)
    })
}

unsafe fn splice(buf: &[u8], plan: &[Change], dest: *mut u8, cap: usize) -> usize {
    let mut from = 0;
    let mut n = 0;
    for &(at, expected, skip, text) in plan {
        if at < from
            || at > buf.len()
            || skip > expected.len()
            || !buf.get_unchecked(at..).starts_with(expected)
            || at - from + text.len() > cap - n
        {
            return 0;
        }
        ptr::copy_nonoverlapping(buf.as_ptr().add(from), dest.add(n), at - from);
        n += at - from;
        ptr::copy_nonoverlapping(text.as_ptr(), dest.add(n), text.len());
        n += text.len();
        from = at + skip;
    }
    if buf.len() - from > cap - n {
        return 0;
    }
    ptr::copy_nonoverlapping(buf.as_ptr().add(from), dest.add(n), buf.len() - from);
    n + buf.len() - from
}

/// # Safety
/// src covers len bytes and dest at least cap disjoint bytes. Returns zero
/// on a different revision, a modded copy, a short read or a bad anchor.
#[no_mangle]
pub unsafe extern "C" fn camp_prepare_chunk(
    src: *const u8,
    len: usize,
    dest: *mut u8,
    cap: usize,
) -> usize {
    let (expected, plan) = match len {
        35_269 => (0xa759_ac00_8f7d_d555, FAN_PLAN),
        93_852 => (0xeb9b_37da_16de_2e87, ROOM_PLAN),
        67_771 => (0xaecf_80e4_9c9e_1fb7, EVENT_PLAN),
        _ => return 0,
    };
    let buf = slice::from_raw_parts(src, len);
    if stamp(buf) != expected {
        return 0;
    }
    splice(buf, plan, dest, cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_or_partial_sources_are_not_specialized() {
        for plan in [FAN_PLAN, ROOM_PLAN, EVENT_PLAN] {
            for (_, _, _, text) in plan {
                assert!(!text.contains(&b'\n'));
                assert!(!text.contains(&b'\r'));
            }
        }
        for size in [0, 35_269, 93_852, 67_771, 67_770] {
            let buf = vec![0u8; size];
            let mut out = vec![0u8; size + 1024];
            assert_eq!(
                unsafe { camp_prepare_chunk(buf.as_ptr(), size, out.as_mut_ptr(), out.len()) },
                0
            );
        }
        let mut out = [0u8; 16];
        let plan: &[Change] = &[(1, b"bc", 1, b"XYZ")];
        assert_eq!(unsafe { splice(b"abc", plan, out.as_mut_ptr(), 4) }, 0);
        assert_eq!(unsafe { splice(b"abc", plan, out.as_mut_ptr(), 5) }, 5);
        assert_eq!(&out[..5], b"aXYZc");
    }
}
