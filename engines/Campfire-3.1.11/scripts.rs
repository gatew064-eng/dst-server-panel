// SPDX-License-Identifier: MIT
//! Guarded specializations for verified vanilla Lua chunks.
//! Version gates are compatibility checks only. All changes are in an
//! ephemeral parser buffer. No source line or file on disk is replaced.
use core::{ptr, slice};

// Cache the identities of the four original builtins once when the
// verified chunk is loaded. LuaJIT can then trace the entire number loop.
// A mod replacing any of them goes through the original iterator.
const FAN_SETUP: &[u8] = b"local _cf_api=rawget(_G,'starvejit') local _cf_nav,_cf_push,_cf_floor,_cf_each if type(_cf_api)=='table' and _cf_api.campfire_fan_ops and table and math then _cf_nav,_cf_push,_cf_floor,_cf_each=_cf_api.campfire_fan_ops(type,table.insert,math.floor,ipairs) end ";
const FAN: &[u8] = b"if _cf_nav and _cf_push==table.insert and _cf_floor==math.floor and _cf_each==ipairs and _cf_nav(attempts)=='number' and attempts>=1 and attempts<=128 and _cf_floor(attempts)==attempts then local a,b=PI,TWOPI if _cf_nav(a)=='number' and _cf_nav(b)=='number' and a>0 and a<4 and b==a*2 then local k,dir=0,1 for i=1,attempts do local v=k*attempt_angle k=k+(attempts-i)*dir dir=-dir if v>a then v=v-b end ";
const FAN_END: &[u8] = b" end return end end ";
// Fetch the entire snapshot before entering Lua. Each listener sees
// exactly the original arguments and has its own Lua call frame.
const EVENTS: &[u8] = concat!(
    "local a,b,c,d,e,f,g,h if _cf_list then a,b,c,d,e,f,g,h=_cf_list(listeners,pairs,ipairs,table.insert) end ",
    // The native snapshot only emits a contiguous prefix of functions.
    // Padded nils need a single test at the first unused slot.
    "if a then a(self,data) if b then b(self,data) if c then c(self,data) ",
    "if d then d(self,data) if e then e(self,data) if f then f(self,data) ",
    "if g then g(self,data) if h then h(self,data) end end end end end end end elseif a==nil then "
).as_bytes();
// The original loop breaks its inner scan on reaching the target. The
// remaining x columns still make their first test. Keep those calls and
// hand off accepted edges only after the current predicate batch ends.
const ROOM:&[u8]=b"local _cf_seen,_cf_left local step=_cf_room and type(maxy)=='number' and _cf_room(minx,miny,width,maxy-miny+1,fx,fy,tx,ty,table.insert) if step then local x,y=fx,fy while x do local mask,bit,hit=0,1,false for dx=-1,1 do for dy=-1,1 do if dx~=0 or dy~=0 then local a,b=x+dx,y+dy if not IsTileInvalidForPathing(map,a,b) then if a==tx and b==ty then hit=true break end mask=mask+bit end bit=bit*2 end if hit then break end end end if hit then return true end local u,v,q=step(mask) if u==false then _cf_seen,_cf_left=v,q break end x,y=u,v end if not x then return false end end ";

/// (offset to edit, exact expected prefix, bytes to skip, new text).
type Change = (usize, &'static [u8], usize, &'static [u8]);
// The complete source stamp, bytecode and builtin iterator are all
// checked before using this private tuple. Keep its four short slots
// independent of ShareTarget: BC_CALL pads every missing result with nil
// even on a zero-hit hunt. Longer hunts keep the normal table and ipairs.
// Keep live Lua calls in the original function, including any predicate
// that recurses, mutates the world, yields, or throws an error.
const SHORT_BEGIN: &[u8] = b"local _cf_it=ipairs local ents,_cf_mark,_cf_a,_cf_b,_cf_c,_cf_d ";
macro_rules! check_actor {
    ($v:literal) => {
        concat!(
            "if ",
            $v,
            "==nil then return end if ",
            $v,
            "~=inst and ",
            $v,
            ".entity:IsVisible() and (fn==nil or fn(",
            $v,
            ",inst)) then return ",
            $v,
            " end "
        )
    };
}
const SHORT_APPLY: &[u8] = concat!(
    "if _cf_mark==false and ents==_cf_it and _cf_it then if _cf_it==ipairs then ",
    check_actor!("_cf_a"), check_actor!("_cf_b"), check_actor!("_cf_c"), check_actor!("_cf_d"),
    "return end ents={_cf_a,_cf_b,_cf_c,_cf_d} end "
)
.as_bytes();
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
 (328,b"function BT:Update()",0,b"local _cf_tree=rawget(_G,'starvejit') _cf_tree=type(_cf_tree)=='table' and _cf_tree.campfire_tree "),
 (376,b"self.root:SaveStatus()",22,b"local _cf_phases=_cf_tree and _cf_tree(self) if not _cf_phases then self.root:SaveStatus() end"),
 (403,b"self.root:Step()",16,b"if _cf_phases~=2 then self.root:Step() end"),
 (633,b"return self.root:GetTreeSleepTime()",0,b"if _cf_tree then local ok,t=_cf_tree(self,true) if ok then return t end end "),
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
 (13548,b"for idx, child in ipairs(self.children) do",42,b"local _cf_each,_cf_list=ipairs,self.children local _cf_rest=not old_event and _cf_tree for idx,child in _cf_each(_cf_list) do"),
 (14320,b"child:Reset()",0,b"if _cf_rest then if _cf_rest(_cf_list,idx,child,_cf_each) then break end _cf_rest=nil end "),
];
// Build the eligibility list before the original per-brain callbacks.
// A declined batch has no visible writes, so the original for loop
// executes from its first key. Lua still clears every slot before use.
const BRAIN_PLAN: &[Change] = &[
    (1544,b"function BrainWrangler:Sleep(",0,b"local _cf_timer=rawget(_G,'starvejit') _cf_timer=type(_cf_timer)=='table' and _cf_timer.campfire_timer "),
    (1597,b"local sleep_ticks = time_to_wait/GetTickTime()",0,b"local target_tick=_cf_timer and _cf_timer(self,inst,time_to_wait,false) if target_tick==true then return end if not target_tick then "),
    (1698,b"local target_tick = math.floor(GetTick() + sleep_ticks)",6,b""),
    (1759,b"if target_tick > GetTick() then",31,b"if not (target_tick > GetTick()) then return end end do"),
    (2428,b"function BrainWrangler:Update(",0,b"local _cf_api=rawget(_G,'starvejit') local _cf_wake=type(_cf_api)=='table' and _cf_api.campfire_wake local _cf_active=type(_cf_api)=='table' and _cf_api.campfire_brain_list "),
    (2821,b"for k,v in pairs(waiters) do",28,b"local _cf_iter=pairs if not (_cf_wake and _cf_wake(self,waiters,_cf_iter,true)) then for k,v in _cf_iter(waiters) do"),
    (3003,b"self.tickwaiters[current_tick] = nil",0,b"end "),
    (3223,b"local count = 0",15,b"local count=_cf_active and _cf_active(self,pairs) if not count then count=0 "),
    (3442,b"for i = 1, count do",0,b"end "),
];

const STATE_PLAN: &[Change] = &[
    (1180,b"function StateGraphWrangler:Sleep(",0,b"local _cf_timer=rawget(_G,'starvejit') _cf_timer=type(_cf_timer)=='table' and _cf_timer.campfire_timer "),
    (1275,b"local sleep_ticks = time_to_wait/GetTickTime()",0,b"local target_tick=_cf_timer and _cf_timer(self,inst,time_to_wait,true) if target_tick==true then return end if not target_tick then "),
    (1384,b"local target_tick = math.floor(GetTick() + sleep_ticks)",6,b""),
    (1452,b"local waiters = self.tickwaiters[target_tick]",0,b"end "),
    (2769,b"function StateGraphWrangler:Update(",0,b"local _cf_api=rawget(_G,'starvejit') local _cf_wake=type(_cf_api)=='table' and _cf_api.campfire_wake "),
    (2897,b"for k,v in pairs(waiters) do",28,b"local _cf_iter=pairs if not (_cf_wake and _cf_wake(self,waiters,_cf_iter,false)) then for k,v in _cf_iter(waiters) do"),
    (2982,b"self.tickwaiters[current_tick] = nil",0,b"end "),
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
        7_007 => (10, 0xce19_462e_6d1a_b3bc), // stock class.lua
        88_679 => (11, 0xc5c4_0df6_40fa_4bd0), // clock wrappers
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

// ShareTarget has its own private result ABI. Consume the rooted values
// in four-slot blocks so even a large crowd can stop on the first few
// accepted helpers. Never synthesize a target or pre-run a predicate.
// The predicate body is read from the local verified chunk at parse time.
const SHARE_BEGIN:&[u8]=b"local _cf_it=ipairs local ents,_cf_mark,_q1,_q2,_q3,_q4,_q5,_q6,_q7,_q8,_q9,_q10,_q11,_q12,_q13,_q14,_q15,_q16,_q17,_q18,_q19,_q20,_q21,_q22,_q23,_q24,_q25,_q26,_q27,_q28,_q29,_q30,_q31,_q32,_q33,_q34,_q35,_q36,_q37,_q38,_q39,_q40,_q41,_q42,_q43,_q44,_q45,_q46,_q47,_q48 ";
const SHARE_LOOP: &[u8] = concat!(
    "if _cf_mark==false and ents==_cf_it and _cf_it then if _cf_it==ipairs then ",
    "for _g=0,11 do local _a,_b,_c,_d ",
    "if _g==0 then _a,_b,_c,_d=_q1,_q2,_q3,_q4 ",
    "elseif _g==1 then _a,_b,_c,_d=_q5,_q6,_q7,_q8 ",
    "elseif _g==2 then _a,_b,_c,_d=_q9,_q10,_q11,_q12 ",
    "elseif _g==3 then _a,_b,_c,_d=_q13,_q14,_q15,_q16 ",
    "elseif _g==4 then _a,_b,_c,_d=_q17,_q18,_q19,_q20 ",
    "elseif _g==5 then _a,_b,_c,_d=_q21,_q22,_q23,_q24 ",
    "elseif _g==6 then _a,_b,_c,_d=_q25,_q26,_q27,_q28 ",
    "elseif _g==7 then _a,_b,_c,_d=_q29,_q30,_q31,_q32 ",
    "elseif _g==8 then _a,_b,_c,_d=_q33,_q34,_q35,_q36 ",
    "elseif _g==9 then _a,_b,_c,_d=_q37,_q38,_q39,_q40 ",
    "elseif _g==10 then _a,_b,_c,_d=_q41,_q42,_q43,_q44 ",
    "else _a,_b,_c,_d=_q45,_q46,_q47,_q48 ",
    "end for _j=1,4 do local v if _j==1 then v=_a elseif _j==2 then v=_b ",
    "elseif _j==3 then v=_c else v=_d end if v==nil then return end "
)
.as_bytes();
const SHARE_END:&[u8]=b" end end return end ents={_q1,_q2,_q3,_q4,_q5,_q6,_q7,_q8,_q9,_q10,_q11,_q12,_q13,_q14,_q15,_q16,_q17,_q18,_q19,_q20,_q21,_q22,_q23,_q24,_q25,_q26,_q27,_q28,_q29,_q30,_q31,_q32,_q33,_q34,_q35,_q36,_q37,_q38,_q39,_q40,_q41,_q42,_q43,_q44,_q45,_q46,_q47,_q48} end ";

unsafe fn share(buf: &[u8], dest: *mut u8, cap: usize) -> usize {
    const BEGIN: usize = 6085;
    const LOOP: usize = 6226;
    if !buf
        .get(BEGIN..)
        .is_some_and(|p| p.starts_with(b"local ents = TheSim:FindEntities("))
        || !buf
            .get(LOOP..)
            .is_some_and(|p| p.starts_with(b"for i, v in ipairs(ents) do"))
    {
        return 0;
    }
    let Some(body) = buf.get(6262..6678) else {
        return 0;
    };
    if !body.starts_with(b"if v ~= self.inst") || !body.ends_with(b"end") {
        return 0;
    }
    let Some(comment) = body.windows(2).position(|s| s == b"--") else {
        return 0;
    };
    let Some(tail) = body.iter().skip(comment).position(|c| *c == b'\n') else {
        return 0;
    };
    let extra = SHARE_BEGIN.len() + SHARE_LOOP.len() + SHARE_END.len() + body.len();
    if cap < buf.len() + extra {
        return 0;
    }
    let mut used = 0;
    let mut append = |part: &[u8]| {
        ptr::copy_nonoverlapping(part.as_ptr(), dest.add(used), part.len());
        used += part.len();
    };
    append(&buf[..BEGIN]);
    append(SHARE_BEGIN);
    append(&buf[BEGIN + 11..LOOP]);
    append(SHARE_LOOP);
    for &b in body.iter().take(comment).chain(body.iter().skip(comment + tail)) {
        append(&[if b == b'\n' || b == b'\r' { b' ' } else { b }]);
    }
    append(SHARE_END);
    append(&buf[LOOP..]);
    used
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
        49_011 => (0x1b27_2795_ed8a_25c6, &[][..]),
        93_852 => (0xeb9b_37da_16de_2e87, ROOM_PLAN),
        22_483 => (0xa0b7_98b7_d109_2e12, STATE_PLAN),
        6_206 => (0x08e0_2bf0_eb1c_99df, BRAIN_PLAN),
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
    if len == 49_011 {
        return share(buf, dest, cap);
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
        for size in [0, 35_269, 93_852, 67_771, 19_904, 49_011, 67_770] {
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
