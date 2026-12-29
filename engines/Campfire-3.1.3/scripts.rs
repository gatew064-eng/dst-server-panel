// SPDX-License-Identifier: MIT
//! Guarded specializations for verified vanilla Lua chunks.
//! Version gates are compatibility checks only. All changes are in an
//! ephemeral parser buffer. No source line or file on disk is replaced.
use core::{ptr, slice};

// Cache the identities of the four original builtins once when the
// verified chunk is loaded. LuaJIT can then trace the entire number loop.
// A mod replacing any of them goes through the original iterator.
const FAN_SETUP: &[u8] = b"local _cf_api=rawget(_G,'starvejit') local _cf_nav,_cf_push,_cf_floor,_cf_each if type(_cf_api)=='table' and _cf_api.campfire_fan_ops and table and math then _cf_nav,_cf_push,_cf_floor,_cf_each=_cf_api.campfire_fan_ops(type,table.insert,math.floor,ipairs) end ";
const FAN: &[u8] = b"if _cf_nav and _cf_push==table.insert and _cf_floor==math.floor and _cf_each==ipairs and _cf_nav(attempts)=='number' and attempts>=1 and attempts<=128 and _cf_floor(attempts)==attempts then local a,b=PI,TWOPI if _cf_nav(a)=='number' and _cf_nav(b)=='number' and a>0 and a<4 and b==a*2 then for i=1,attempts do local k=i%2==0 and attempts-i*.5 or (i-1)*.5 local v=k*attempt_angle if v>a then v=v-b end ";
const FAN_END: &[u8] = b" end return end end ";
const EVENTS:&[u8]=b"local a,b,c,d if _cf_list then a,b,c,d=_cf_list(listeners,pairs,ipairs,table.insert) end if a then a(self,data) if b then b(self,data) end if c then c(self,data) end if d then d(self,data) end elseif a==nil then ";
// The original loop breaks its inner scan on reaching the target. The
// remaining x columns still make their first test. Keep those calls and
// hand off accepted edges only after the current predicate batch ends.
const ROOM:&[u8]=b"local _cf_seen,_cf_left local step=_cf_room and type(maxy)=='number' and _cf_room(minx,miny,width,maxy-miny+1,fx,fy,tx,ty,table.insert) if step then local x,y=fx,fy while x do local mask,bit,hit=0,1,false for dx=-1,1 do for dy=-1,1 do if dx~=0 or dy~=0 then local a,b=x+dx,y+dy if not IsTileInvalidForPathing(map,a,b) then if a==tx and b==ty then hit=true break end mask=mask+bit end bit=bit*2 end if hit then break end end end if hit then return true end local u,v,q=step(mask) if u==false then _cf_seen,_cf_left=v,q break end x,y=u,v end if not x then return false end end ";

/// (offset to edit, exact expected prefix, bytes to skip, new text).
type Change = (usize, &'static [u8], usize, &'static [u8]);
// A verified direct caller accepts an internal six-result tuple for
// at most four sorted hits. Every other caller gets an ordinary table.
const SHORT_BEGIN: &[u8] = b"local _cf_it=ipairs local ents,_cf_mark,_cf_a,_cf_b,_cf_c,_cf_d ";
const SHORT_APPLY: &[u8]=b"if _cf_mark==false and ents==_cf_it and _cf_it then if _cf_it==ipairs then if _cf_a==nil then return end if _cf_a~=inst and _cf_a.entity:IsVisible() and (fn==nil or fn(_cf_a,inst)) then return _cf_a end if _cf_b==nil then return end if _cf_b~=inst and _cf_b.entity:IsVisible() and (fn==nil or fn(_cf_b,inst)) then return _cf_b end if _cf_c==nil then return end if _cf_c~=inst and _cf_c.entity:IsVisible() and (fn==nil or fn(_cf_c,inst)) then return _cf_c end if _cf_d==nil then return end if _cf_d~=inst and _cf_d.entity:IsVisible() and (fn==nil or fn(_cf_d,inst)) then return _cf_d end return end ents={_cf_a,_cf_b,_cf_c,_cf_d} end ";
const FAN_PLAN: &[Change] = &[
    (1120, b"local ents = TheSim:FindEntities(", 11, SHORT_BEGIN),
    (1258, b"for i, v in ipairs(ents) do", 0, SHORT_APPLY),
    (10522, b"function FindValidPositionByFan(", 0, FAN_SETUP),
    (10671, b"local tmp_angles", 0, FAN),
];
// Static room predicates may be evaluated in best-first order. All
// unsupported maps retain their ordered queue, including mod predicates.
const ASTAR:&[u8]=b"do local k=_cf_star and _cf_star(IsTileInvalidForPathing) if k and type(maxy)=='number' and TheWorld and TheWorld.Map==map and TileGroupManager then local st,h,t=nil,maxy-miny+1,TileGroupManager if k==1 then st=_cf_star(minx,miny,width,h,fx,fy,tx,ty,IsTileInvalidForPathing,table.insert,map.GetTile,t.IsInvalidTile,t.IsImpassableTile,map.IsVirtualRoomSetInLobby) if st and map:IsVirtualRoomSetInLobby(VIRTUALROOMSETS.ATRIUM) then st=nil end elseif k==2 and DataGrid then st=_cf_star(minx,miny,width,h,fx,fy,tx,ty,IsTileInvalidForPathing,table.insert,map.GetTile,t.IsInvalidTile,t.IsImpassableTile,IsVaultTileInvalid,DataGrid.GetDataAtPoint,DataGrid.GetIndex,DataGrid.GetDataAtIndex) end if st then local x,y,b=st() while type(x)=='number' do local mask,bit=0,1 for dx=-1,1 do for dy=-1,1 do if dx~=0 or dy~=0 then if b%(bit+bit)>=bit and not IsTileInvalidForPathing(map,x+dx,y+dy) then mask=mask+bit end bit=bit+bit end end end x,y,b=st(mask) end if x~=nil then return x end end end end ";
const ROOM_PLAN:&[Change]=&[
 (46938,b"local function IsPathClear_Internal(",0,b"local _cf_api=rawget(_G,'starvejit') local _cf_room,_cf_star if type(_cf_api)=='table' then _cf_room,_cf_star=_cf_api.campfire_room,_cf_api.campfire_astar end "),
 (47580,b"local visited = {}",0,ASTAR),
 (47580,b"local visited = {}",0,ROOM),
 (47596,b"{}",0,b"_cf_seen or "),
 (47655,b"{ { fx, fy } }",0,b"_cf_left or "),
];
// Inline one level of four stock dispatches. Keep the phases separate:
// a sibling can observe the previous saved result or replace a method.
// Look up each method exactly once and invoke overrides in their old order.
const TREE_PLAN:&[Change]=&[
 (2504,b"function BehaviourNode:GetTreeSleepTime()",0,b"local _cf_tree_sleep "),
 (2699,b"local t = v:GetTreeSleepTime()",30,b"local t,m=nil,v.GetTreeSleepTime if m==_cf_tree_sleep then if v.children then for _,u in ipairs(v.children) do if u.status==RUNNING then local d=u:GetTreeSleepTime() if d and (not t or t>d) then t=d end end end end local d=v:GetSleepTime() if d and (not t or t>d) then t=d end else t=m(v) end"),
 (3039,b"function BehaviourNode:GetString()",0,b"_cf_tree_sleep=BehaviourNode.GetTreeSleepTime "),
 (3346,b"function BehaviourNode:SaveStatus()",0,b"local _cf_save,_cf_step,_cf_reset "),
 (3497,b"v:SaveStatus()",14,b"local m=v.SaveStatus if m==_cf_save then v.lastresult=v.status if v.children then for _,u in pairs(v.children) do u:SaveStatus() end end else m(v) end"),
 (3537,b"function BehaviourNode:Step()",0,b"_cf_save=BehaviourNode.SaveStatus "),
 (3710,b"v:Step()",8,b"local m=v.Step if m==_cf_step then if v.status~=RUNNING then v:Reset() elseif v.children then for _,u in ipairs(v.children) do u:Step() end end else m(v) end"),
 (3744,b"function BehaviourNode:Reset()",0,b"_cf_step=BehaviourNode.Step "),
 (3937,b"child:Reset()",13,b"local m=child.Reset if m==_cf_reset then if child.status~=READY then child.status=READY if child.children then for _,u in ipairs(child.children) do u:Reset() end end end else m(child) end"),
 (3992,b"function BehaviourNode:Stop()",0,b"_cf_reset=BehaviourNode.Reset "),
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

/// Recognize a handful of pure predicates only. The compiler marks their
/// exact lines. A script with the same name or a substituted Lua closure
/// cannot acquire this marker just by occupying the same global slot.
///
/// # Safety
/// src must cover len initialized source bytes.
#[no_mangle]
pub unsafe extern "C" fn camp_tile_chunk(src: *const u8, len: usize) -> u32 {
    let (kind, expected) = match len {
        2589 => (1, 0xd291_7fd1_479a_9bbf),
        65855 => (2, 0xa087_0dfe_a9f7_2612),
        6023 => (3, 0x44c4_b238_dbd3_0bb5),
        1307 => (4, 0x39be_52c6_fa77_0437),
        893 => (5, 0xcbf8_deba_a316_eb7d),
        _ => return 0,
    };
    if stamp(slice::from_raw_parts(src, len)) == expected {
        kind
    } else {
        0
    }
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

// Use the verified game's own callback body, including the original
// trigonometry, object creation and early return. Its single line
// comment ends before the last 'end'. Keep source line numbers stable.
unsafe fn lazy_fan(buf: &[u8], dest: *mut u8, cap: usize) -> usize {
    let Some(body) = buf.get(11216..11563) else {
        return 0;
    };
    if !body.starts_with(b"local check_angle") || !body.ends_with(b"end") {
        return 0;
    }
    let comment = match body.windows(2).position(|v| v == b"--") {
        Some(i) => i,
        None => return 0,
    };
    let Some(tail) = body.get(comment..) else {
        return 0;
    };
    let end = match tail.iter().position(|b| *b == b'\n') {
        Some(i) => comment + i,
        None => return 0,
    };
    let Some(rest) = body.get(end..) else {
        return 0;
    };
    if rest != b"\n        end" {
        return 0;
    }
    let extra = SHORT_BEGIN.len()
        + SHORT_APPLY.len()
        + FAN_SETUP.len()
        + FAN.len()
        + comment
        + 4
        + FAN_END.len();
    if cap < buf.len() + extra {
        return 0;
    }
    let mut at = 0usize;
    let mut append = |q: &[u8]| {
        ptr::copy_nonoverlapping(q.as_ptr(), dest.add(at), q.len());
        at += q.len();
    };
    let mut last = 0;
    for &(offset, guard, skip, text) in FAN_PLAN {
        if !buf.get(offset..).is_some_and(|t| t.starts_with(guard)) {
            return 0;
        }
        let Some(prefix) = buf.get(last..offset) else {
            return 0;
        };
        append(prefix);
        append(text);
        last = offset + skip;
    }
    for &b in body.iter().take(comment) {
        append(&[if b == b'\n' || b == b'\r' { b' ' } else { b }]);
    }
    append(b" end");
    append(FAN_END);
    let Some(suffix) = buf.get(last..) else {
        return 0;
    };
    append(suffix);
    at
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
        19_904 => (0xb44f_0e87_9d85_bbc4, TREE_PLAN),
        67_771 => (0xaecf_80e4_9c9e_1fb7, EVENT_PLAN),
        _ => return 0,
    };
    let buf = slice::from_raw_parts(src, len);
    if stamp(buf) != expected {
        return 0;
    }
    if len == 35_269 {
        return lazy_fan(buf, dest, cap);
    }
    splice(buf, plan, dest, cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_or_partial_sources_are_not_specialized() {
        for plan in [FAN_PLAN, ROOM_PLAN, EVENT_PLAN, TREE_PLAN] {
            for (_, _, _, text) in plan {
                assert!(!text.contains(&b'\n'));
                assert!(!text.contains(&b'\r'));
            }
        }
        for size in [0, 35_269, 93_852, 67_771, 19_904, 67_770] {
            let buf = vec![0u8; size];
            let mut out = vec![0u8; size + 3072];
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
