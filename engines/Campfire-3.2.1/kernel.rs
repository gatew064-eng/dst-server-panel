//! Native kernels for the Linux x86-64 StarveJIT VM. No runtime, threads,
//! allocations or cached Lua references. Called while the VM owns the heap.
#![no_std]
mod astar;
mod callbacks;
mod events;
mod gc;
mod nursery;
mod grid;
mod navigation;
mod numeric;
mod schedule;
mod timer;
mod tree;
mod scripts;
mod replica;
use core::{arch::x86_64::*, ptr};

/// One contiguous GC64 prototype. All three readers use this same plan.
/// Keep the split constant boundary aligned. Preserve the Linux loader's
/// PC-relative fields. Names remain last for the bytecode writer.
/// The C side asserts header, descriptor and output-field sizes.
///
/// # Safety
/// out points to four writable u32 offsets. Zero indicates an invalid size.
#[no_mangle]
pub unsafe extern "C" fn camp_proto_layout(
    out: *mut u32,
    bc: u32,
    gc: u32,
    numbers: u32,
    extra: u32,
    up: u32,
    lines: usize,
    names: usize,
) -> u32 {
    if bc == 0 || up > 255 || lines > u32::MAX as usize || names > u32::MAX as usize {
        return 0;
    }
    let k = (128 + 4 * bc as usize + 7) & !7;
    let k = k + 8 * gc as usize;
    let uv = k + 8 * (numbers as usize + extra as usize);
    let line = uv + 2 * ((up as usize + 1) & !1);
    let symbols = line + lines;
    let size = symbols + names;
    if size > u32::MAX as usize {
        return 0;
    }
    out.cast::<[u32; 4]>()
        .write([k as u32, uv as u32, line as u32, symbols as u32]);
    size as u32
}

// Trace helpers use the VM's internal convention, never the C ABI.
// Only x86-64 Linux GC64 selects these labels. C asserts every structure
// offset, tag and node size before the JIT can refer to them. Do not
// allocate, retain GC pointers, or call Lua from these paths.
// next: RCX table, EDX cursor -> RAX pair, EDX cursor. Preserve XMMs.
// nil: RDX tagged constant key, EAX immutable sid, RCX table -> ZF
// when absent or nil. Caller saves live inputs in RAX, RCX and RDX.
// shape: untag RDX in place (caller saves it or overwrites with the
// result), RCX table -> RCX slot address or zero, ZF when missing.
// All key slots are now relative to the start of a single vector.
// hmask > 0 always means an ordinary hash. With zero mask only
// a tagged shape has entries. An empty hash advances over its nil node.
// The dictionary mask is a byte and both probe indices wrap in AL.
// For a 24-byte Node and <=26 hash bits, the low dword suffices
// for both 3*index and 24*index. A collision still checks each link.
// Form the first address within the comparison on a constant nil test.
// All nonempty hash parts have hmask = 2^k-1. Compute the bucket
// for numeric 1 once for each k. Keep this read-only, outside GCtab.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
static ONE_BUCKET: [u32; 32] = {
    let mut offsets = [0; 32];
    let mut k = 0;
    while k < 32 {
        let mask = (1u64 << (k + 1)) - 1;
        offsets[k] = (0x3ff00000u64 % mask) as u32;
        k += 1;
    }
    offsets
};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
static SMALL_CURSOR: [f64; 64] = {
    let mut keys = [0.0; 64];
    let mut i = 0;
    while i < keys.len() {
        keys[i] = i as f64;
        i += 1;
    }
    keys
};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
core::arch::global_asm!(
r#"
.pushsection .text.camp_trace,"ax",@progbits
// Length is frame-critical in SG and behavior tree work lists. Preserve
// Lua 5.1's *chosen* boundary in arrays with holes. For a power-of-two
// upper bound each remaining subtree is exactly half as large, even if
// the table contains other islands of values. Never guess from the tail.
// Input RCX = table. Return EAX. Only RCX, RDX, flags may be destroyed.
.p2align 5
.globl camp_t2_length
.hidden camp_t2_length
.type camp_t2_length,@function
camp_t2_length:
    endbr64
    mov eax,dword ptr [rcx+48]
    cmp eax,1
    jbe .Lcf_len_hash
    dec eax
    mov rdx,qword ptr [rcx+16]
    cmp qword ptr [rdx+rax*8],-1
    jne .Lcf_len_tail
    cmp eax,4
    jbe .Lcf_len_short
    lea ecx,[rax-1]
    test ecx,eax
    jnz .Lcf_len_uneven
    // EAX is the current step, ECX the current lower boundary.
    push r8
    xor ecx,ecx
    shr eax,1
.Lcf_len_pow2:
    lea r8d,[rax+rcx]
    cmp qword ptr [rdx+r8*8],-1
    cmovne ecx,r8d
    shr eax,1
    jnz .Lcf_len_pow2
    mov eax,ecx
    pop r8
    ret
.Lcf_len_uneven:
    push r8
    xor ecx,ecx
.Lcf_len_half:
    lea r8d,[rax+rcx]
    shr r8d,1
    cmp qword ptr [rdx+r8*8],-1
    cmove eax,r8d
    cmovne ecx,r8d
    lea r8d,[rcx+1]
    cmp eax,r8d
    ja .Lcf_len_half
    mov eax,ecx
    pop r8
    ret
.Lcf_len_short:
    // For hi=1 the tail we just examined is nil. For hi=2/3,
    // first inspect slot 1; for hi=4 the first pivot is 2.
    cmp eax,4
    je .Lcf_len_four
    cmp eax,1
    je .Lcf_len_zero
    cmp qword ptr [rdx+8],-1
    je .Lcf_len_zero
    cmp eax,3
    mov eax,1
    jne .Lcf_len_ret
    cmp qword ptr [rdx+16],-1
    je .Lcf_len_ret
    inc eax
    ret
.Lcf_len_four:
    cmp qword ptr [rdx+16],-1
    je .Lcf_len_one
    xor eax,eax
    cmp qword ptr [rdx+24],-1
    setne al
    add eax,2
    ret
.Lcf_len_one:
    xor eax,eax
    cmp qword ptr [rdx+8],-1
    setne al
    ret
.Lcf_len_hash:
    // Hash-only objects have no array entry for numeric index 1.
    // Check its exact hash chain before saving XMMs for the C helper.
    bsr eax,dword ptr [rcx+52]
    jz .Lcf_len_zero
    lea rdx,[rip+{numone}]
    mov edx,dword ptr [rdx+rax*4]
    lea eax,[rdx+rdx*2]
    mov rdx,qword ptr [rcx+40]
    lea rdx,[rdx+rax*8]
    movabs rax,0x3ff0000000000000
.Lcf_len_probe:
    cmp qword ptr [rdx+8],rax
    je .Lcf_len_found
    mov rdx,qword ptr [rdx+16]
    test rdx,rdx
    jnz .Lcf_len_probe
.Lcf_len_zero:
    xor eax,eax
.Lcf_len_ret:
    ret
.Lcf_len_found:
    cmp qword ptr [rdx],-1
    je .Lcf_len_zero
    jmp lj_vm_tab_len_fast
.Lcf_len_tail:
    cmp dword ptr [rcx+52],0
    jne lj_vm_tab_len_fast
    ret
.size camp_t2_length,.-camp_t2_length

.p2align 5
.globl camp_t2_first
.hidden camp_t2_first
.type camp_t2_first,@function
// The recorder proved a zero incoming cursor. First try the live head.
// An empty hash or a record starts with the nil sentinel by ABI. Avoid
// walking the order map until the first structural candidate is deleted.
camp_t2_first:
    endbr64
    xor edx, edx
    cmp dword ptr [rcx+48], 0
    jne .Lcf_array
    mov rax, qword ptr [rcx+40]
    cmp qword ptr [rax], -1
    je .Lcf_first_empty
    inc edx
    ret
.Lcf_first_empty:
    cmp dword ptr [rcx+52], 0
    jne .Lcf_skip
    test byte ptr [rcx+59], 128
    jz .Lcf_nohash_end
    movzx edx, byte ptr [rax+47]
    test edx, edx
    jz .Lcf_end
    push r8
    mov r8, rax
    mov rcx, qword ptr [rcx+16]
    movzx eax, byte ptr [r8+46]
    jmp .Lcf_dense_read
.size camp_t2_first,.-camp_t2_first

.p2align 5
.globl camp_t2_next
.hidden camp_t2_next
.type camp_t2_next,@function
camp_t2_next:
    endbr64
    cmp dword ptr [rcx+48], 0
    jne .Lcf_array
    mov eax, dword ptr [rcx+52]
    test eax, eax
    jz .Lcf_nohash
    cmp edx, eax
    ja .Lcf_end
    imul eax, edx, 24
    add rax, qword ptr [rcx+40]
    cmp qword ptr [rax], -1
    je .Lcf_skip
    inc edx
    ret
.Lcf_skip:
    mov ecx, dword ptr [rcx+52]
.Lcf_skip_limit:
    // Most sparse component maps have only one or two gaps. Do not
    // save a register or load four more cache lines for those cases.
    cmp edx, ecx
    jae .Lcf_gap_end
    inc edx
    cmp qword ptr [rax+24], -1
    jne .Lcf_one
    cmp edx, ecx
    jae .Lcf_gap_end
    inc edx
    add rax, 48
    cmp qword ptr [rax], -1
    je .Lcf_holes
    inc edx
    ret
.Lcf_one:
    add rax, 24
    inc edx
    ret
.Lcf_gap_end:
    inc edx
    jmp .Lcf_end
.Lcf_holes:
    // EDX is the last known hole. Convert the inclusive mask (or mixed
    // bound) to a remaining count. Consume a hit in place: no spill, no
    // second pass over a partial group and no loads beyond the first hit.
    sub ecx,edx
.Lcf_more:
    cmp ecx,4
    jb .Lcf_remainder
    cmp qword ptr [rax+24],-1
    jne .Lcf_hit1
    cmp qword ptr [rax+48],-1
    jne .Lcf_hit2
    cmp qword ptr [rax+72],-1
    jne .Lcf_hit3
    add edx,4
    add rax,96
    sub ecx,4
    cmp qword ptr [rax],-1
    je .Lcf_more
    inc edx
    ret
.Lcf_hit3:
    add rax,72
    add edx,4
    ret
.Lcf_hit2:
    add rax,48
    add edx,3
    ret
.Lcf_hit1:
    add rax,24
    add edx,2
    ret
.Lcf_remainder:
    add ecx,edx
.Lcf_again:
    inc edx
    cmp edx, ecx
    ja .Lcf_end
    add rax, 24
    cmp qword ptr [rax], -1
    je .Lcf_again
    inc edx
    ret
.Lcf_nohash:
    test byte ptr [rcx+59], 128
    jnz .Lcf_dense
.Lcf_nohash_end:
    cmp edx, 1
    adc edx, 0
.Lcf_end:
    lea rax, [rsp+8]
    mov qword ptr [rsp+16], -1
    ret
.Lcf_array:
    // Mixed tables and arrays. A live numeric slot is returned using
    // the same two caller-owned TValues without saving r8/r9 or repeating
    // the table-kind dispatch. Preserve both halves of XMM0 (SysV red zone).
    cmp edx, dword ptr [rcx+48]
    jae .Lcf_array_end
    mov edx, edx
    mov rax, qword ptr [rcx+16]
.Lcf_array_seek:
    cmp qword ptr [rax+rdx*8], -1
    jne .Lcf_array_value
    inc edx
    cmp edx, dword ptr [rcx+48]
    jae .Lcf_array_end
    // Index zero is frequently nil. Start a block only *after* the
    // second confirmed hole. Never inspect either confirmed hole again.
    cmp qword ptr [rax+rdx*8], -1
    jne .Lcf_array_value
    inc edx
    cmp edx, dword ptr [rcx+48]
    jae .Lcf_array_end
    push r8
.Lcf_array_gaps:
    lea r8d,[rdx+4]
    cmp r8d,dword ptr [rcx+48]
    ja .Lcf_array_tail
    cmp qword ptr [rax+rdx*8], -1
    jne .Lcf_array_found
    cmp qword ptr [rax+rdx*8+8], -1
    jne .Lcf_array_1
    cmp qword ptr [rax+rdx*8+16], -1
    jne .Lcf_array_2
    cmp qword ptr [rax+rdx*8+24], -1
    jne .Lcf_array_3
    add edx,4
    jmp .Lcf_array_gaps
.Lcf_array_3:
    inc edx
.Lcf_array_2:
    inc edx
.Lcf_array_1:
    inc edx
.Lcf_array_found:
    pop r8
    jmp .Lcf_array_value
.Lcf_array_tail:
    pop r8
    cmp edx, dword ptr [rcx+48]
    jb .Lcf_array_seek
.Lcf_array_end:
    // Mixed listener/component tables. EDX already counts all skipped
    // array slots. Do not restart the generic iterator at this boundary.
    // Compute the hash row relative to asize but keep the caller's
    // combined cursor even on nil chains and the final sentinel.
    mov eax, edx
    sub eax, dword ptr [rcx+48]
    cmp eax, dword ptr [rcx+52]
    ja .Lcf_end
    // Pure arrays end with a logical nil node, not a live hash entry.
    // Preserve its extra cursor increment without chasing the sentinel.
    cmp dword ptr [rcx+52], 0
    je .Lcf_gap_end
    imul eax, eax, 24
    add rax, qword ptr [rcx+40]
    cmp qword ptr [rax], -1
    je .Lcf_mixed_gap
    inc edx
    ret
.Lcf_mixed_gap:
    push r8
    mov r8d, dword ptr [rcx+48]
    add r8d, dword ptr [rcx+52]
    mov ecx, r8d
    pop r8
    jmp .Lcf_skip_limit
.Lcf_array_value:
    // The live value is never cached. Common child/component arrays
    // need no XMM save, numeric conversion, restore or red-zone spill.
    mov rcx, qword ptr [rax+rdx*8]
    cmp edx, 64
    jae .Lcf_array_convert
    lea rax, [rip+{cursor_keys}]
    mov qword ptr [rsp+8], rcx
    mov rcx, qword ptr [rax+rdx*8]
    lea rax, [rsp+8]
    mov qword ptr [rsp+16], rcx
    inc edx
    ret
.Lcf_array_convert:
    movlps qword ptr [rsp-8], xmm0
    cvtsi2sd xmm0, edx
    mov qword ptr [rsp+8], rcx
    lea rax, [rsp+8]
    movsd qword ptr [rsp+16], xmm0
    movlps xmm0, qword ptr [rsp-8]
    inc edx
    ret
.Lcf_dense:
    // Keep the end check free of stack writes. On hits only R8 needs
    // saving. R8 is the descriptor, RCX the value vector and EDX the
    // exact Lua cursor. RAX alternates between the order map and slot.
    mov rax, qword ptr [rcx+40]
    movzx eax, byte ptr [rax+41]
    cmp edx, eax
    jae .Lcf_end
    push r8
    mov r8, qword ptr [rcx+40]
    mov rcx, qword ptr [rcx+16]
    mov edx, edx
    jmp .Lcf_dense_slot
.Lcf_pos:
    movzx eax, byte ptr [r8+41]
    cmp edx, eax
    jae .Lcf_dense_end
.Lcf_dense_slot:
    mov rax, qword ptr [r8+24]
    movzx eax, byte ptr [rax+rdx]
    cmp eax, 64
    jae .Lcf_hole
    inc edx
.Lcf_dense_read:
    // Never touch the key after a deletion. The two adjacent reads
    // cannot straddle a Lua callback or GC step.
    cmp qword ptr [rcx+rax*8], -1
    je .Lcf_pos
    mov rcx, qword ptr [rcx+rax*8]
    mov qword ptr [rsp+16], rcx
    movabs rcx, {strtag}
    or rcx, qword ptr [r8+rax*8+120]
    mov qword ptr [rsp+24], rcx
    lea rax, [rsp+16]
    pop r8
    ret
.Lcf_hole:
    lea edx, [rax-64]
    jmp .Lcf_pos
.Lcf_dense_end:
    pop r8
    jmp .Lcf_end
.size camp_t2_next,.-camp_t2_next

.p2align 5
.globl camp_t2_nil
.hidden camp_t2_nil
.type camp_t2_nil,@function
camp_t2_nil:
    endbr64
    test byte ptr [rcx+59],128
    jnz .Lcf_nil_dense
    and eax, dword ptr [rcx+52]
    mov rcx, qword ptr [rcx+40]
    lea eax, [rax+rax*2]
    cmp qword ptr [rcx+rax*8+8],rdx
    jne .Lcf_chain_head
    cmp qword ptr [rcx+rax*8],-1
    ret
.Lcf_chain_head:
    mov rax, qword ptr [rcx+rax*8+16]
    test rax,rax
    jnz .Lcf_check
    ret
.Lcf_check:
    cmp qword ptr [rax+8],rdx
    je .Lcf_compare
    mov rax,qword ptr [rax+16]
    test rax,rax
    jnz .Lcf_check
    ret
.Lcf_compare:
    cmp qword ptr [rax],-1
    ret
.Lcf_nil_dense:
    // The trace already checked the table's low 5 SID bits. A second
    // disjoint set of 6 bits in the immutable shape rejects collisions.
    // 0 in the entire word means "unknown", never "missing".
    push r8
    mov r8, qword ptr [rcx+40]
    shr eax,5
    and eax,63
    bt qword ptr [r8+80],rax
    jc .Lcf_nil_miss
    shl rdx,17
    shr rdx,17
    cmp byte ptr [r8+96], 4
    ja .Lcf_nil_dict
    cmp qword ptr [r8+120], rdx
    je .Lcf_nil_first
    cmp qword ptr [r8+128], rdx
    je .Lcf_nil_second
    cmp byte ptr [r8+96], 2
    jbe .Lcf_nil_miss
    cmp qword ptr [r8+136], rdx
    je .Lcf_nil_third
    cmp qword ptr [r8+144], rdx
    jne .Lcf_nil_miss
    mov eax, 4
    jmp .Lcf_nil_slot
.Lcf_nil_first:
    mov eax, 1
    jmp .Lcf_nil_slot
.Lcf_nil_second:
    mov eax, 2
    jmp .Lcf_nil_slot
.Lcf_nil_third:
    mov eax, 3
.Lcf_nil_slot:
    mov rcx, qword ptr [rcx+16]
    cmp qword ptr [rcx+rax*8-8], -1
    pop r8
    ret
.Lcf_nil_miss:
    xor eax, eax
    pop r8
    ret
.Lcf_nil_dict:
    // The common empty/home bucket needs just one extra GPR. Reload
    // the hot directory pointer only on an actual probe collision.
    push r9
    movzx eax, byte ptr [rdx+12]
.Lcf_nil_seek:
    mov r9, qword ptr [r8+112]
    and al, byte ptr [r8+97]
    movzx r9d, byte ptr [r9+rax]
    test r9d, r9d
    jz .Lcf_nil_done
    cmp qword ptr [r8+r9*8+112], rdx
    je .Lcf_nil_found
    inc al
    jmp .Lcf_nil_seek
.Lcf_nil_found:
    mov rcx, qword ptr [rcx+16]
    cmp qword ptr [rcx+r9*8-8], -1
.Lcf_nil_done:
    pop r9
    pop r8
    ret
.size camp_t2_nil,.-camp_t2_nil

.p2align 5
.globl camp_t2_shape
.hidden camp_t2_shape
.type camp_t2_shape,@function
camp_t2_shape:
    endbr64
    shl rdx,17
    shr rdx,17
    push rax
    push r8
    mov r8, qword ptr [rcx+40]
    cmp byte ptr [r8+96],4
    ja .Lcf_dict
    cmp qword ptr [r8+120],rdx
    je .Lcf_slot0
    cmp qword ptr [r8+128],rdx
    je .Lcf_slot1
    cmp byte ptr [r8+96],2
    jbe .Lcf_missing
    cmp qword ptr [r8+136],rdx
    je .Lcf_slot2
    cmp qword ptr [r8+144],rdx
    jne .Lcf_missing
    mov eax,3
    jmp .Lcf_address
.Lcf_slot0:
    xor eax,eax
    jmp .Lcf_address
.Lcf_slot1:
    mov eax,1
    jmp .Lcf_address
.Lcf_slot2:
    mov eax,2
.Lcf_address:
    mov rcx, qword ptr [rcx+16]
    lea rcx,[rcx+rax*8]
    test rcx,rcx
    pop r8
    pop rax
    ret
.Lcf_missing:
    xor ecx,ecx
    pop r8
    pop rax
    ret
.Lcf_dict:
    push r9
    push r10
    movzx eax,byte ptr [rdx+12]
    mov r10,qword ptr [r8+112]
.Lcf_find:
    and al,byte ptr [r8+97]
    movzx r9d,byte ptr [r10+rax]
    test r9d,r9d
    jz .Lcf_dict_miss
    cmp qword ptr [r8+r9*8+112],rdx
    je .Lcf_dict_hit
    inc al
    jmp .Lcf_find
.Lcf_dict_hit:
    mov rcx,qword ptr [rcx+16]
    lea rcx,[rcx+r9*8-8]
    test rcx,rcx
    jmp .Lcf_dict_done
.Lcf_dict_miss:
    xor ecx,ecx
.Lcf_dict_done:
    pop r10
    pop r9
    pop r8
    pop rax
    ret
.size camp_t2_shape,.-camp_t2_shape
.popsection
"#,
numone = sym ONE_BUCKET,
cursor_keys = sym SMALL_CURSOR,
strtag = const ((!4u64 << 47) as i64)
);

/// Directory for compressed Lua string chain heads. A 256 MiB region
/// plus the aligned low address bits restores the whole pointer. Slot
/// zero also represents an empty bucket with or without a secondary flag.
/// Region IDs are never recycled while a VM is alive, including during GC.
///
/// # Safety
/// bases is a zero-initialized 64-word array, private to this VM. base
/// has 28 low zero bits. Only a new string (add = 1) may add a region.
#[no_mangle]
pub unsafe extern "C" fn camp_region(bases: *mut usize, base: usize, add: u32) -> u32 {
    if base == 0 {
        return 0;
    }
    let mut pos = (base >> 28) & 63;
    for _ in 0..63 {
        if pos == 0 {
            pos = 1;
        }
        let slot = bases.add(pos);
        let here = *slot;
        if here == base {
            return pos as u32;
        }
        if here == 0 {
            if add != 0 {
                slot.write(base);
                return pos as u32;
            }
            break;
        }
        pos = (pos + 1) & 63;
    }
    64
}

/// Root strings are interned and eight-byte aligned. Store their stable
/// region number and offset only. The ordinary lookup table, string data,
/// length and hash algorithm do not change. Failure declines admission.
///
/// # Safety
/// bases is the current VM's 64-position region map. keys has n live
/// interned addresses. out is a disjoint n-word staging area.
#[no_mangle]
pub unsafe extern "C" fn camp_symbol_ids(
    bases: *mut usize,
    keys: *const usize,
    n: usize,
    out: *mut u32,
) -> u32 {
    for i in 0..n {
        let p = *keys.add(i);
        if p == 0 || (p & 7) != 0 {
            return 0;
        }
        let base = p & !0x0fff_ffff;
        let slot = camp_region(bases, base, 1);
        if slot >= 64 {
            return 0;
        }
        *out.add(i) = (slot << 26) | ((p as u32 & 0x0fff_ffff) >> 2);
    }
    1
}

/// Mark the bounded per-VM string roots once, irrespective of how many
/// independent records use a given field. Do not dirty already marked data.
///
/// # Safety
/// ids contains n live root handles, bases is immutable during marking.
/// The VM validates the GC64 mark offset and colour mask at compile time.
#[no_mangle]
pub unsafe extern "C" fn camp_mark_symbols(ids: *const u32, n: usize, bases: *const usize) {
    for i in 0..n {
        let id = *ids.add(i);
        let p = *bases.add((id >> 26) as usize) | (((id & 0x03ff_fffe) as usize) << 2);
        let byte = (p as *mut u8).add(8);
        let flag = *byte;
        if flag & 3 != 0 {
            *byte = flag & !3;
        }
    }
}

/// Expand all live heads before admitting a string that does not fit
/// the region directory. Neither the chain nor any string moves.
///
/// # Safety
/// bases has 64 entries, src and dst are disjoint arrays of n entries.
#[no_mangle]
pub unsafe extern "C" fn camp_widen_heads(
    dst: *mut usize,
    src: *const u32,
    n: usize,
    bases: *const usize,
) {
    for i in 0..n {
        let w = *src.add(i) as usize;
        let p = *bases.add(w >> 26) | ((w & 0x03ff_fffe) << 2) | (w & 1);
        dst.add(i).write(p);
    }
}

/// Size the cold intern buckets separately from the fixed weak hot set.
/// Large, mostly cold dictionaries may keep up to three names per
/// bucket on average. After a shrink at 5/4, the new average is at
/// most 5/2. Keep the original small-index policy at the boundary.
/// Called at resize only, never on the hit path.
#[no_mangle]
pub extern "C" fn camp_string_plan(slots: u32) -> u64 {
    let (hi, lo) = if slots < 4096 {
        (slots, (slots - 1) / 4)
    } else if slots >= 16384 {
        (
            slots * 3,
            if slots == 16384 {
                slots / 2
            } else {
                slots + slots / 4
            },
        )
    } else {
        (slots + 3 * (slots / 8), 3 * (slots / 8))
    };
    ((lo as u64) << 32) | hi as u64
}

/// Build both iteration maps in one tail allocation. The VM reconstructed
/// the ordinary Lua hash, with slot numbers in place of the actual values.
/// Empty nodes contain nil (~0). Never inspect key or chain pointers.
///
/// # Safety
/// nodes is an aligned array of len 24-byte GC64 Nodes; out has len+n bytes.
/// The arrays are disjoint and the caller owns both for this call.
#[no_mangle]
pub unsafe extern "C" fn camp_shape_index(
    out: *mut u8,
    nodes: *const u64,
    len: usize,
    n: usize,
) -> u32 {
    // Each logical slot is <56. A hole stores 64 + the next physical
    // position. Compute all jumps in one reverse walk. Live values may
    // still become nil at any time and must be checked by every reader.
    let mut next = len;
    let mut span = 0;
    for i in (0..len).rev() {
        let slot = *nodes.add(i * 3) as usize;
        if slot < n {
            *out.add(i) = slot as u8;
            *out.add(len + slot) = i as u8;
            if next == len {
                span = (i + 1) as u32;
            }
            next = i;
        } else {
            *out.add(i) = 64 + next as u8;
        }
    }
    span
}

// A regular 8-byte-aligned slab loses the four bytes saved by a tail
// link for half of all string lengths. Keep these links in a vector
// growing down from the end of each page. Bodies grow upwards and stay
// eight-byte aligned. No reference can outlive its own VM.
//
// heads[0] is the list of 64 KiB blocks with unassigned pages. Other
// heads list non-full pages by body stride/8. Inline-link pages have
// their own width heads and share the same list of spare blocks.
// The descriptor of a block lives at +48 of its first page. Reserve
// the same prefix in each page so the read path needs no division.
#[repr(C)]
struct StringPage {
    next: *mut Self,
    prev: *mut Self,
    free: *mut u8,
    used: u16,
    issued: u16,
    capacity: u16,
    pad: u16,
    block: *mut u8,
    reciprocal: u32,
    reserved: u32,
}

#[repr(C)]
struct StringBlock {
    next: *mut Self,
    prev: *mut Self,
    empty: u16,
    cold: u16,
}

const _: () = assert!(core::mem::size_of::<StringPage>() == 48);
const _: () = assert!(core::mem::size_of::<StringBlock>() == 24);
const _: () = assert!(core::mem::offset_of!(StringPage, reciprocal) == 40);

unsafe fn push_page(head: *mut *mut StringPage, p: *mut StringPage) {
    (*p).prev = ptr::null_mut();
    (*p).next = *head;
    if !(*head).is_null() {
        (**head).prev = p;
    }
    *head = p;
}
unsafe fn pop_page(head: *mut *mut StringPage, p: *mut StringPage) {
    let (prev, next) = ((*p).prev, (*p).next);
    if prev.is_null() {
        *head = next;
    } else {
        (*prev).next = next;
    }
    if !next.is_null() {
        (*next).prev = prev;
    }
}
unsafe fn push_block(head: *mut *mut StringBlock, p: *mut StringBlock) {
    (*p).prev = ptr::null_mut();
    (*p).next = *head;
    if !(*head).is_null() {
        (**head).prev = p;
    }
    *head = p;
}
unsafe fn pop_block(head: *mut *mut StringBlock, p: *mut StringBlock) {
    let (prev, next) = ((*p).prev, (*p).next);
    if prev.is_null() {
        *head = next;
    } else {
        (*prev).next = next;
    }
    if !next.is_null() {
        (*next).prev = prev;
    }
}

// 64 KiB reserve blocks can serve both exact string pages and ordinary
// small-object slabs. A live span excludes *all* its pages from the block
// mask, regardless of its freelist length. The first page retains the
// same 72-byte prefix as a StringPage, including the owner at +48.
// No page map, extra pointers or refcount writes on individual allocations.
#[repr(C)]
pub struct SpanChunk {
    next: *mut Self,
    encoded: u32,
    slots: u32,
}
const _: () = assert!(core::mem::size_of::<SpanChunk>() == 16);
const SPAN: u32 = 0xc000_0000; // reserve | shared; low 16 bits = chunk size

#[inline]
unsafe fn new_block(head: *mut *mut StringBlock, base: *mut u8, cold: bool) -> *mut StringBlock {
    let b = base.add(48).cast::<StringBlock>();
    (*b).empty = u16::MAX;
    (*b).cold = if cold { !1u16 } else { 0 };
    push_block(head, b);
    b
}

#[inline]
unsafe fn claim_pages(head: *mut *mut StringBlock, b: *mut StringBlock, mask: u16) {
    (*b).empty &= !mask;
    (*b).cold &= !mask;
    if (*b).empty == 0 {
        pop_block(head, b);
    }
}

#[inline]
unsafe fn free_pages(head: *mut *mut StringBlock, base: *mut u8, mask: u16) -> *mut u8 {
    let b = base.add(48).cast::<StringBlock>();
    if (*b).empty == 0 {
        push_block(head, b);
    }
    (*b).empty |= mask;
    if (*b).empty == u16::MAX {
        pop_block(head, b);
        return base;
    }
    ptr::null_mut()
}

// Fit a whole number of objects into a short contiguous extent. Price
// the actual page-zero prefix, the slab header and the unusable tail.
// Prefer smaller commitments when density is within ~1% per extra page.
#[inline]
fn span_width(step: usize, limit: usize, prefix: usize, goal: usize) -> usize {
    let mut best = 1;
    let mut cost = usize::MAX;
    for n in goal.min(limit).max(1)..=limit {
        let waste = prefix + 16 + (4096 * n - prefix - 16) % step.max(1);
        let score = waste / n.max(1) + 48 * n;
        if score < cost {
            cost = score;
            best = n;
        }
    }
    best
}

/// # Safety
/// The VM has exhausted a single class. heads is its exclusive string
/// page directory. A non-null fresh pointer denotes a dedicated, unused,
/// page-aligned 64 KiB mapping supplied only on a miss. cold means the
/// caller has no more warm whole blocks (fresh, if given, is cold).
/// The caller may
/// write the returned slab up to encoded & 65535 bytes. Its address
/// remains stable until the empty span is explicitly returned.
#[no_mangle]
pub unsafe extern "C" fn camp_span_take(
    heads: *mut *mut u8,
    width: u32,
    depth: u32,
    fresh: *mut u8,
    cold: u32,
) -> *mut SpanChunk {
    let step = width as usize;
    if !(16..=1600).contains(&step) || step & 7 != 0 {
        return ptr::null_mut();
    }
    let blocks = heads.cast::<*mut StringBlock>();
    let goal = match depth {
        0..=1 => 1,
        2..=7 => 2,
        _ => 4,
    };
    let max = goal * 2;
    let mut chosen = ptr::null_mut::<StringBlock>();
    let (mut first, mut len) = (0, 0);
    if !fresh.is_null() {
        chosen = new_block(blocks, fresh, cold != 0);
        len = max;
    } else {
        // A bounded search on refill only. Reuse resident holes before
        // incurring a fault. A short leftover is useful even for a large
        // width and permits another class to keep using the same block.
        let mut b = *blocks;
        let mut score = 0;
        'search: for _ in 0..8 {
            if b.is_null() {
                break;
            }
            // A single free run may be cold in the middle only. Work
            // on hot sub-runs separately, so a reclaimed first page
            // never hides usable resident pages further along the run.
            let hot = (*b).empty & !(*b).cold;
            let mut bits = if hot != 0 {
                hot
            } else if cold != 0 {
                (*b).empty
            } else {
                0
            };
            while bits != 0 {
                let at = bits.trailing_zeros() as usize;
                let run = (bits >> at).trailing_ones() as usize;
                let mask = (((1u32 << run) - 1) << at) as u16;
                bits &= !mask;
                let cap = run;
                let rank = cap.min(max) + if hot != 0 { max } else { 0 };
                if rank > score {
                    (chosen, first, len, score) = (b, at, cap.min(max), rank);
                    if rank == max * 2 {
                        break 'search;
                    }
                }
            }
            b = (*b).next;
        }
    }
    if chosen.is_null() {
        return ptr::null_mut();
    }
    let prefix = if first == 0 { 72 } else { 0 };
    let pages = span_width(step, len, prefix, goal);
    let mask = (((1u32 << pages) - 1) << first) as u16;
    claim_pages(blocks, chosen, mask);
    let base = chosen.cast::<u8>().sub(48);
    let p = base.add(first * 4096 + prefix).cast::<SpanChunk>();
    let slots = (pages * 4096 - prefix - 16) / step;
    p.write(SpanChunk {
        next: ptr::null_mut(),
        encoded: SPAN
            | (((pages - 1) as u32) << 20)
            | ((first as u32) << 16)
            | (16 + slots * step) as u32,
        slots: slots as u32,
    });
    p
}

/// # Safety
/// p is a fully detached chunk created by camp_span_take in this VM.
/// No free list, parked run, live object or bump pointer refers to it.
/// Only the last release can return the underlying block to the VM.
#[no_mangle]
pub unsafe extern "C" fn camp_span_drop(heads: *mut *mut u8, p: *mut SpanChunk) -> *mut u8 {
    let meta = (*p).encoded;
    let first = ((meta >> 16) & 15) as usize;
    let pages = 1 + ((meta >> 20) & 15);
    let mask = (((1u32 << pages) - 1) << first) as u16;
    let base = p
        .cast::<u8>()
        .sub(first * 4096 + if first == 0 { 72 } else { 0 });
    free_pages(heads.cast(), base, mask)
}

/// # Safety
/// heads is a VM-private block list. directory is the matching non-full
/// list for the exact allocation size (including its link). The body
/// starts on an 8-byte boundary for either layout. Supply a fresh 4 KiB
/// aligned, disjoint 64 KiB block only on an empty-directory miss.
#[no_mangle]
pub unsafe extern "C" fn camp_page_take(
    heads: *mut *mut u8,
    directory: *mut *mut u8,
    bytes: usize,
    fresh: *mut u8,
) -> *mut u8 {
    if !(32..=256).contains(&bytes) || bytes & 3 != 0 {
        return ptr::null_mut();
    }
    // A 4 mod 8 request can put the link directly behind the string.
    // Other sizes keep a separate tail vector, so no body is misaligned.
    let step = (bytes - 4) & !7usize;
    let bin = directory.cast::<*mut StringPage>();
    let mut p = *bin;
    if p.is_null() {
        let blocks = heads.cast::<*mut StringBlock>();
        let mut b = *blocks;
        if b.is_null() {
            if fresh.is_null() {
                return ptr::null_mut();
            }
            b = new_block(blocks, fresh, false);
        }
        let base = b.cast::<u8>().sub(48);
        // Reuse a resident page before taking a fault on a cold one.
        let hot = (*b).empty & !(*b).cold;
        let bit = (if hot == 0 { (*b).empty } else { hot }).trailing_zeros() as usize;
        claim_pages(blocks, b, 1u16 << bit);
        p = base.add(bit * 4096).cast();
        (*p).block = base;
        (*p).free = ptr::null_mut();
        (*p).used = 0;
        (*p).issued = 0;
        (*p).capacity = ((4096 - 72) / (bytes - 4)) as u16;
        // For a multiple of step below 4096, the rounding error of
        // ceil(65536/step) is <1/16 of one slot after the shift.
        (*p).reciprocal = ((65535 / step) + 1) as u32;
        push_page(bin, p);
    }
    let mut slot = (*p).free;
    if slot.is_null() {
        slot = p.cast::<u8>().add(72 + (*p).issued as usize * step);
        (*p).issued += 1;
    } else {
        (*p).free = slot.cast::<*mut u8>().read();
    }
    (*p).used += 1;
    if (*p).used == (*p).capacity {
        pop_page(bin, p);
    }
    slot
}

/// # Safety
/// slot was obtained from camp_page_take with this directory and
/// and block list, and is no longer reachable by any GC chain or weak cache.
/// Return the block to the common allocator only on the final free.
#[no_mangle]
pub unsafe extern "C" fn camp_page_drop(
    heads: *mut *mut u8,
    directory: *mut *mut u8,
    slot: *mut u8,
) -> *mut u8 {
    let p = slot.sub(slot as usize & 4095).cast::<StringPage>();
    let bin = directory.cast::<*mut StringPage>();
    if (*p).used == (*p).capacity {
        push_page(bin, p);
    }
    (*p).used -= 1;
    if (*p).used != 0 {
        slot.cast::<*mut u8>().write((*p).free);
        (*p).free = slot;
        return ptr::null_mut();
    }
    pop_page(bin, p);
    let base = (*p).block;
    free_pages(
        heads.cast(),
        base,
        1u16 << ((p as usize - base as usize) >> 12),
    )
}

/// Strings and slabs can both consume single-page holes. Retain a small
/// pool of short runs instead of discarding them and immediately warming
/// whole blocks elsewhere. Exclude page zero (the owner descriptor).
/// Return unused advice budget and the credit in 64 KiB units.
///
/// # Safety
/// The VM owns the page directory and no mutator can run until return.
/// The block free mask is updated only after detaching the last body.
#[no_mangle]
pub unsafe extern "C" fn camp_page_trim(heads: *mut *mut u8, mut budget: u32) -> u64 {
    let mut b = *heads.cast::<*mut StringBlock>();
    let mut steps = 0;
    let mut kept = 0;
    while !b.is_null() && budget > 0 && steps < 256 {
        let mut free = (*b).empty & !(*b).cold & !1u16;
        while free != 0 && budget > 0 {
            let first = free.trailing_zeros();
            let len = (free >> first).trailing_ones();
            let bits = (((1u32 << len) - 1) << first) as u16;
            free &= !bits;
            if len <= 2 && kept + len <= 32 {
                kept += len;
                continue;
            }
            let ptr = b.cast::<u8>().sub(48).add(first as usize * 4096);
            if camp_discard_pages(ptr, len as usize * 4096) == 0 {
                (*b).cold |= bits;
            }
            budget -= 1;
        }
        steps += 1;
        b = (*b).next;
    }
    u64::from(budget) | (u64::from(kept / 16) << 32)
}

/// Plan physical storage from the VM's actual size classes. A regular
/// 8k+4 allocation already wins when losing one word changes class (4).
/// If rounding would swallow that word, also consider an exact page (8).
/// For 8k, prefer a side-link page (16) over a spare regular slot only
/// when the gain survives headers and the unusable end of each page.
///
/// # Safety
/// out and bins are disjoint arrays of last+1 bytes. bins is the VM
/// map of eight-byte units to best-fit class IDs, ordered by request.
#[no_mangle]
pub unsafe extern "C" fn camp_string_bins(out: *mut u8, bins: *const u8, last: u32) {
    ptr::write_bytes(out, 0, last as usize + 1);
    for i in 3..last as usize {
        let smaller = *bins.add(i) != *bins.add(i + 1);
        let mut flags = if smaller { 4 } else { 0 };
        // For 4..79 byte strings ending on an 8-byte boundary, put
        // the chain ID in the recomputable intern-hash word. All ten
        // widths shrink to existing ordinary slab classes (24..96).
        // No second directory/page, no per-string allocator call.
        // Above the short-string page range a whole-word payload may
        // reuse its recomputable intern-hash word for the chain link.
        // Require a smaller physical block, not just a smaller GC charge.
        if (4..=13).contains(&i) || (i >= 33 && *bins.add(i-1) != *bins.add(i)) {
            flags |= 32;
        }
        if (4..=32).contains(&i) {
            let mut end = i;
            while end < last as usize && *bins.add(end + 1) == *bins.add(i) {
                end += 1;
            }
            let slot = end * 8;
            // Require a real margin even on full pages; the final open
            // page per class cannot always be filled by a small mod.
            if !smaller && i < 32 && (4024 / (i * 8)) * slot >= 4160 {
                flags |= 8;
            }
            if (4024 / (i * 8 - 4)) * slot >= 4256 {
                flags |= 16;
            }
        }
        *out.add(i) = flags;
    }
}

/// Compile the VM's capacity classes to an exact best-fit table once.
/// Existing class numbers, including the eleven in generated assembly,
/// must never be reordered. All subsequent allocations are one byte load.
///
/// # Safety
/// caps contains count (1..=56) immutable capacities up to 56 and
/// includes 56. out has 57 writable bytes and does not overlap caps.
#[no_mangle]
pub unsafe extern "C" fn camp_value_bins(out: *mut u8, caps: *const u8, count: u32) {
    let mut by_size = [u8::MAX; 57];
    for index in 0..count as usize {
        let slots = *caps.add(index) as usize;
        if slots < by_size.len() {
            by_size[slots] = index as u8;
        }
    }
    let mut best = 0;
    for size in (1..=56).rev() {
        if by_size[size] != u8::MAX {
            best = by_size[size];
        }
        *out.add(size) = best;
    }
    *out = 0;
}

/// Choose the inline value capacity for a repeated constant record. A Lua
/// hash node costs 24 bytes and a value slot 8. Charge each new prefix a
/// conservative admission cost before placing it in the VM's shared pool.
/// Fingerprints are hints: the VM validates all keys by identity on *every*
/// transition, and executes each original instruction in order.
///
/// # Safety
/// history is null for an observed constructor or points to the VM's exclusive zero-initialized 512-word sketch. ids
/// contains n length/ID pairs for static data, or n live interned key
/// addresses for one fixed constructor. Neither is retained.
#[no_mangle]
pub unsafe extern "C" fn camp_record_layout(
    history: *mut u64,
    ids: *const usize,
    n: u32,
    hbits: u32,
) -> u32 {
    // An explicit one-field constructor has one logical slot, but the
    // ordinary GC64 representation allocates two physical nodes.
    let single = hbits == 0 && n == 1;
    if !single && (!(1..=6).contains(&hbits) || !(2..=56).contains(&n)) {
        return 0;
    }
    let nodes = if single { 2 } else { 1u32 << hbits };
    if !single && (n > nodes || n <= nodes / 2) {
        return 0;
    }
    // Match the VM's 2/4/6/8/12/16 classes and eight-slot steps thereafter.
    let cap = if n > 16 {
        (n + 7) & !7
    } else if n > 8 {
        (n + 3) & !3
    } else {
        (n + 1) & !1
    };
    let mut h = 0x9e37_79b9_7f4a_7c15u64 ^ n as u64;
    for i in 0..n as usize {
        let key = *ids.add(i);
        for j in 0..i {
            if *ids.add(j) == key {
                return 0;
            }
        }
        h = (h ^ key as u64)
            .rotate_left(21)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    if history.is_null() {
        return cap;
    }
    h ^= h >> 31;
    let cell = history.add((h & 511) as usize);
    let tag = h & !255;
    let old = *cell;
    let freq = if old & !255 == tag {
        (old as u8).saturating_add(1)
    } else {
        1
    };
    *cell = tag | freq as u64;
    if (freq as u32) * (24 * nodes - 8 * cap) >= 224 * n {
        // A data-only constructor uses the smallest fitting native bin.
        n
    } else {
        0
    }
}

/// StarveJIT uses (lo + hi) % hmask for nonzero numeric keys. Fold two
/// chunks for 12..31-bit masks instead of a runtime integer divide. After
/// two folds the sum is strictly below twice the modulus for this range.
#[inline(always)]
fn guid_bucket(bits: u64, mask: u32, shift: u32) -> usize {
    let h = (bits as u32).wrapping_add((bits >> 32) as u32);
    if shift >= 12 {
        let a = (h & mask) + h.wrapping_shr(shift);
        let b = (a & mask) + a.wrapping_shr(shift);
        if b >= mask {
            (b - mask) as usize
        } else {
            b as usize
        }
    } else {
        (h % (mask | 1)) as usize
    }
}

#[inline(always)]
unsafe fn resolve_guid(mut node: *const u64, bits: u64) -> u64 {
    loop {
        let raw = *node.add(1);
        if raw == bits || (bits == 0 && raw == 1u64 << 63) {
            return *node;
        }
        node = *node.add(2) as *const u64;
        if node.is_null() {
            return u64::MAX;
        }
    }
}

/// Compare an API name against an interned Lua string. Common component
/// keys use one or two exact-width loads, with no read past the last byte.
/// Neither the C string's address nor its contents are assumed stable.
///
/// # Safety
/// a and b each point to n readable bytes; no alignment is required.
#[no_mangle]
pub unsafe extern "C" fn camp_same_name(a: *const u8, b: *const u8, n: usize) -> u32 {
    macro_rules! ends {
        ($t:ty) => {{
            let off = n - core::mem::size_of::<$t>();
            let lo = a.cast::<$t>().read_unaligned() ^ b.cast::<$t>().read_unaligned();
            let hi =
                a.add(off).cast::<$t>().read_unaligned() ^ b.add(off).cast::<$t>().read_unaligned();
            lo | hi == 0
        }};
    }
    let equal = match n {
        0 => true,
        1 => *a == *b,
        2..=3 => ends!(u16),
        4..=7 => ends!(u32),
        8..=16 => ends!(u64),
        _ => core::slice::from_raw_parts(a, n) == core::slice::from_raw_parts(b, n),
    };
    equal as u32
}

/// A single VM uses a small array of numeric hints for repeated component,
/// event and property queries on one entity. Never keep a GC pointer or
/// reuse the value of a field. A live numeric key in the current hash is
/// the only proof of a hit. Deletion, rehash, replacement and ID reuse
/// therefore need no invalidation walk.
///
/// # Safety
/// hints is a zero-initialized 16-word VM-local array. nodes contains
/// mask+1 live 24-byte GC64 nodes. 4095 <= mask < 2^27. id is nonzero. No VM calls
/// or reallocation are allowed during this lookup.
#[no_mangle]
pub unsafe extern "C" fn camp_entity_node(
    hints: *mut u64,
    nodes: *const u64,
    mask: u32,
    id: u32,
) -> *const u64 {
    let cell = hints.add((id & 15) as usize);
    let old = cell.read();
    let bits = (id as f64).to_bits();
    let bytes = old as u32;
    if (old >> 32) as u32 == id && bytes <= 24 * mask {
        // Only aligned offsets produced below can enter this directory.
        let cached = nodes.cast::<u8>().add(bytes as usize).cast::<u64>();
        if cached.add(1).read() == bits {
            return cached;
        }
    }
    let shift = 32 - mask.leading_zeros();
    let mut node = nodes.add(3 * guid_bucket(bits, mask, shift));
    loop {
        if node.add(1).read() == bits {
            let offset = (node as usize).wrapping_sub(nodes as usize);
            cell.write(((id as u64) << 32) | offset as u64);
            return node;
        }
        node = node.add(2).read() as *const u64;
        if node.is_null() {
            return ptr::null();
        }
    }
}

/// Batch raw numeric lookups for the engine's entity query bridge. Start
/// independent bucket fetches before chasing collisions. Preserve duplicates,
/// the original request order and nil holes. No table address escapes.
///
/// # Safety
/// The VM provides a stable GC64 source for the duration of this call,
/// hmask = 2^k-1 (4 <= k <= 31), asize live array entries, and hash
/// nodes of three u64 words (value, key, next). dst is a new array of
/// n values. ids has n readable u32 entries. No Lua or GC re-entry.
#[no_mangle]
pub unsafe extern "C" fn camp_gather_entities(
    dst: *mut u64,
    ids: *const u32,
    n: u32,
    array: *const u64,
    asize: u32,
    nodes: *const u64,
    mask: u32,
) {
    let shift = mask.count_ones();
    let end = n as usize;
    let mut first = 0usize;
    // A GUID map often retains an array after the low IDs have been
    // removed. Four independent lookups must still overlap in that case.
    // The unsigned subtract excludes ID zero (Lua 5.1 hash, including -0).
    let dense = asize.saturating_sub(1);
    while first + 4 <= end {
        let prepare = |i: usize| {
            let id = ids.add(first + i).read();
            if id.wrapping_sub(1) < dense {
                let addr = array.add(id as usize);
                _mm_prefetch(addr.cast(), _MM_HINT_T0);
                return (addr, u64::MAX);
            }
            let bits = (id as f64).to_bits();
            let node = nodes.add(3 * guid_bucket(bits, mask, shift));
            _mm_prefetch(node.cast(), _MM_HINT_T0);
            (node, bits)
        };
        // No unsigned integer converted to a double can have nil bits.
        let read = |(p, bits): (*const u64, u64)| {
            if bits == u64::MAX {
                *p
            } else {
                resolve_guid(p, bits)
            }
        };
        let a = prepare(0);
        let b = prepare(1);
        let c = prepare(2);
        let d = prepare(3);
        dst.add(first).write(read(a));
        dst.add(first + 1).write(read(b));
        dst.add(first + 2).write(read(c));
        dst.add(first + 3).write(read(d));
        first += 4;
    }
    for i in first..end {
        let id = *ids.add(i);
        let value = if id != 0 && id < asize {
            *array.add(id as usize)
        } else {
            let bits = (id as f64).to_bits();
            resolve_guid(nodes.add(3 * guid_bucket(bits, mask, shift)), bits)
        };
        dst.add(i).write(value);
    }
}

/// Decide whether a Lua constructor or a growing record deserves a shared
/// layout at its next real resize. Extend a trained layout only after
/// seeing the particular (parent, field) edge repeatedly. The sketch
/// never owns keys. Even a hash collision cannot alias fields: the VM
/// validates every interned pointer in the descriptor trie.
///
/// # Safety
/// history is a VM-private 4608-word array. ids contains n integers in
/// insertion order (or a parent id and key hash for a continuation).
#[no_mangle]
pub unsafe extern "C" fn camp_growth_plan(history: *mut u64, ids: *const usize, n: u32) -> u32 {
    let (cap, threshold) = match n {
        1 => (2, 64), // empty table, first recurring field
        2 => (1, 4),  // continuation of an existing layout
        3 => (4, 24),
        5 => (6, 14),
        9 => (12, 10),
        17 => (24, 9),
        33 => (40, 10),
        _ => return 0,
    };
    let mut h = 0x517c_c1b7_2722_0a95u64 ^ n as u64;
    for i in 0..n as usize {
        h = (h ^ (*ids.add(i) as u64))
            .rotate_left(27)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    h ^= h >> 29;
    // A stream of one-off field names must not evict warmed chains.
    let (bank, mask) = match n {
        1 => (0, 511),
        2 => (512, 1023),
        3 => (1536, 511),
        5 => (2048, 1023),
        9 => (3072, 511),
        17 => (3584, 511),
        _ => (4096, 511),
    };
    let cell = history.add(bank + (h as usize & mask));
    let tag = h & !255;
    let old = *cell;
    let freq = if old & !255 == tag {
        (old as u8).saturating_add(1)
    } else {
        1
    };
    // A hot prefix or edge stays readable without dirtying its cache
    // line on every new instance. Hash collisions still replace it.
    if (old & !255) != tag || (old as u8) < threshold {
        *cell = tag | freq as u64;
    }
    if freq < threshold {
        return 0;
    }
    // A complete 5..33-field record can bypass all prefix transitions.
    // Keep its directory set independent from the training bank. The low
    // byte is the capacity, high bits select four adjacent 16-bit IDs.
    if n >= 5 {
        cap | (((h >> 21) as u32 & 1023) << 10)
    } else {
        cap
    }
}

/// Compare the complete ordered list of interned pointers. Neither a
/// hash nor equal key counts can establish that dense slots correspond.
///
/// # Safety
/// Each pointer addresses n initialized GCstr pointers in this VM. The
/// keys stay live for this call. Never compare any bytes of their bodies.
#[no_mangle]
pub unsafe extern "C" fn camp_same_keys(a: *const usize, b: *const usize, n: usize) -> u32 {
    // Reject unrelated layouts sharing the directory set before scanning.
    if n == 0 || *a != *b || *a.add(n - 1) != *b.add(n - 1) {
        return 0;
    }
    let mut diff = 0;
    for i in 1..n - 1 {
        diff |= *a.add(i) ^ *b.add(i);
    }
    (diff == 0) as u32
}

/// Before a shared layout grows, a deleted slot forces a dictionary
/// conversion. Compare both halves of each GC64 nil, never just the tag.
/// # Safety
/// slots contains n initialized GC64 TValues. No padding is required.
#[no_mangle]
pub unsafe extern "C" fn camp_has_hole(slots: *const u64, n: u32) -> u32 {
    let mut i = 0;
    let end = n as usize;
    let nil = _mm_set1_epi32(-1);
    while i + 4 <= end {
        let a = _mm_cmpeq_epi32(_mm_loadu_si128(slots.add(i).cast()), nil);
        let b = _mm_cmpeq_epi32(_mm_loadu_si128(slots.add(i + 2).cast()), nil);
        // Two adjacent true i32 lanes correspond to one nil TValue.
        let bits = _mm_movemask_epi8(_mm_packs_epi32(a, b));
        if bits & (bits >> 2) & 0x1111 != 0 {
            return 1;
        }
        i += 4;
    }
    while i < end {
        if *slots.add(i) == u64::MAX {
            return 1;
        }
        i += 1;
    }
    0
}

/// Convert a full Node[] to value-only storage in Lua's rehash order.
/// The new key's value and all spare slots begin as nil. This runs before
/// publication and performs no callbacks or allocations.
///
/// # Safety
/// nodes has old live 24-byte nodes, all with a TValue at offset zero.
/// dst is a separate allocation of cap slots where old < cap.
#[no_mangle]
pub unsafe extern "C" fn camp_pack_growth(dst: *mut u64, nodes: *const u64, old: u32, cap: u32) {
    let n = old as usize;
    for i in 0..n {
        dst.add(i).write(nodes.add(3 * (n - 1 - i)).read());
    }
    ptr::write_bytes(dst.add(n), 0xff, cap as usize - n);
}

/// Select the components whose live table/class still needs an exact
/// field check. A class answer is usable only inside the loader's current
/// scan. Nothing from this function survives a call into Lua.
///
/// # Safety
/// The VM owns n (1..=32) initialized GC64 values at stride 1 or 3 words.
/// Non-null caches are paired arrays of mask+1 entries. states==1 implies
/// the corresponding class pointer was valid for this no-callback scan.
#[no_mangle]
pub unsafe extern "C" fn camp_component_candidates(
    slots: *const u64,
    n: u32,
    stride: usize,
    bit: u32,
    classes: *const usize,
    states: *const u8,
    mask: u32,
) -> u32 {
    const PTR: u64 = (1u64 << 47) - 1;
    const TAB: u64 = !11u64 << 47;
    if n > 32 {
        return u32::MAX;
    }
    // Stream four live entries at a time. Do not allocate/write a 32-slot
    // scratch array, build a second mask or chase its set bits. Safe-class
    // hints are still valid only during this caller-owned, non-Lua scan.
    let classify = |value: u64| -> u32 {
        if value == u64::MAX {
            return 0;
        }
        if value & !PTR != TAB {
            return 1;
        }
        let t = (value & PTR) as *const u8;
        if t.add(60).cast::<u32>().read() & bit != 0 {
            return 1;
        }
        let mt = t.add(32).cast::<usize>().read();
        if mt == 0 {
            return 0;
        }
        if classes.is_null() || states.is_null() {
            return 1;
        }
        let k = ((mt >> 4) ^ (mt >> 12)) & mask as usize;
        (*states.add(k) != 1 || *classes.add(k) != mt) as u32
    };
    let mut check = 0u32;
    let mut i = 0;
    while i + 4 <= n {
        let p = slots.add(i as usize * stride);
        let (a, b, c, d) = (*p, *p.add(stride), *p.add(stride * 2), *p.add(stride * 3));
        if a & b & c & d != u64::MAX {
            let group = classify(a) | (classify(b) << 1) | (classify(c) << 2) | (classify(d) << 3);
            check |= group << i;
        }
        i += 4;
    }
    while i < n {
        check |= classify(*slots.add(i as usize * stride)) << i;
        i += 1;
    }
    check
}

// Each shared hash image has one word per physical bucket. Low 47 bits
// identify a live interned string or the opaque payload of a dead key.
// Bit 47 distinguishes tombstones. Bits 48..54 hold the successor plus
// one. An empty slot is zero. No address of a source node survives packing.
const SNAP_PTR: u64 = (1u64 << 47) - 1;
const SNAP_DEAD: u64 = 1u64 << 47;
const SNAP_STR: u64 = ((!4u32) as u64) << 47;

/// Build a layout signature and a lossless restoration map. An ordinary
/// live string is the only kind of key admitted. Dead keys are never
/// dereferenced or rooted. A signature is only a filter, never equality.
///
/// # Safety
/// nodes is a complete VM-owned array of n GC64 Nodes (three u64 words).
/// image has n writable words. hist has 4096 VM-local words. No aliases.
#[no_mangle]
pub unsafe extern "C" fn camp_snapshot_plan(
    nodes: *const u64,
    n: usize,
    top: usize,
    image: *mut u64,
    hist: *mut u64,
) -> u32 {
    if !(2..=64).contains(&n) || !n.is_power_of_two() || top > n {
        return 0;
    }
    let mut sig = 0x517c_c1b7_2722_0a95u64 ^ ((top as u64) << 16) ^ n as u64;
    let mut count = 0usize;
    for i in 0..n {
        let src = nodes.add(3 * i);
        let key = *src.add(1);
        let next = *src.add(2);
        let link = if next != 0 {
            let delta = next.wrapping_sub(nodes as u64);
            if delta >= (24 * n) as u64 || delta % 24 != 0 {
                return 0;
            }
            (delta / 24 + 1) << 48
        } else {
            0
        };
        let code = if *src == u64::MAX {
            if key == u64::MAX {
                if link != 0 {
                    return 0;
                }
                0
            } else if key & !SNAP_PTR == !SNAP_PTR {
                SNAP_DEAD | (key & SNAP_PTR)
            } else {
                return 0;
            }
        } else {
            if key & !SNAP_PTR != SNAP_STR || key & SNAP_PTR == 0 {
                return 0;
            }
            count += 1;
            key & SNAP_PTR
        } | link;
        *image.add(i) = code;
        sig = (sig ^ code)
            .rotate_left(23)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    if count == 0 || count > 56 {
        return 0;
    }
    sig ^= sig >> 30;
    let cell = hist.add(sig as usize & 4095);
    let tag = sig & !255;
    let old = *cell;
    let hits = if (old & !255) == tag {
        (old as u8).saturating_add(1)
    } else {
        1
    };
    // Pay for the shared keys, dictionary, restoration map and probation
    // directory before keeping a layout. One-off objects stay untouched.
    let cost = 256 + n * 9 + count * 12;
    let benefit = 24 * n - 8 * count;
    if old & !255 != tag || (old as u8 as usize) * benefit < cost {
        *cell = tag | hits as u64;
    }
    if (hits as usize) * benefit < cost {
        return 0;
    }
    (((sig >> 27) as u32 & 1023) << 10) | count as u32
}

/// Keep a deletion anchor as an opaque payload, never as a live string.
/// A sparse appendix of eight-byte entries suffices. Bits 56..62 are
/// the original bucket, 48..55 the collision successor plus one. All
/// live keys retain the ordinary native pointer layout used by the JIT.
///
/// # Safety
/// nodes contains buckets complete GC64 nodes, live string IDs at offset
/// 12. The caller owns the 128-word staging image. No Lua/GC reentry.
#[no_mangle]
pub unsafe extern "C" fn camp_private_plan(
    nodes: *const u64,
    buckets: usize,
    top: usize,
    prefix: usize,
    spare: usize,
    image: *mut u64,
) -> u64 {
    if !matches!(buckets, 16 | 32 | 64 | 128) || top > buckets || prefix != 120 {
        return 0;
    }
    let mut n = 0usize;
    let mut dead = 0usize;
    let mut successors = 0usize;
    for i in 0..buckets {
        let p = nodes.add(3 * i);
        let key = *p.add(1);
        let next = *p.add(2);
        let mut word = if *p == u64::MAX {
            if key == u64::MAX {
                if next != 0 {
                    return 0;
                }
                *image.add(i) = 0;
                continue;
            }
            if key & !SNAP_PTR != !SNAP_PTR {
                return 0;
            }
            dead += 1;
            (key & SNAP_PTR) | SNAP_DEAD | ((i as u64) << 56)
        } else {
            if key & !SNAP_PTR != SNAP_STR || key & SNAP_PTR == 0 || n >= 56 {
                return 0;
            }
            n += 1;
            successors += (next != 0) as usize;
            key & SNAP_PTR
        };
        if next != 0 {
            let offset = next.wrapping_sub(nodes as u64);
            if offset >= (24 * buckets) as u64 || offset % 24 != 0 {
                return 0;
            }
            word |= (offset / 24 + 1) << 48;
        }
        *image.add(i) = word;
    }
    if n == 0 {
        return 0;
    }
    let mut hash = (2 * n).next_power_of_two();
    // Simulate the actual insertion order. Reduce power-of-two rounding
    // only for a <=2/3-full index with no long successful probe.
    let small = ((3 * n + 1) / 2).next_power_of_two();
    if small < hash {
        let mut occupied = 0u64;
        let mut fits = true;
        for i in 0..buckets {
            let w = *image.add(i);
            if w == 0 || w & SNAP_DEAD != 0 {
                continue;
            }
            let sid = ((w & SNAP_PTR) as *const u8).add(12).cast::<u32>().read();
            let mut j = (sid as usize) & (small - 1);
            let mut probes = 1;
            while occupied & (1u64 << j) != 0 && probes < 6 {
                probes += 1;
                j = (j + 1) & (small - 1);
            }
            if occupied & (1u64 << j) != 0 {
                fits = false;
                break;
            }
            occupied |= 1u64 << j;
        }
        if fits {
            hash = small
        }
    }
    // No duplicated first eight keys. Spare storage is a former
    // embedded array that has already been detached by a resize.
    // The high byte and the hash/order map never own Lua references.
    let keys = n.max(8) * 8;
    let tail_hash = if hash <= 32 { 0 } else { hash };
    // Only restoration and next(t,deleted) need the original chains.
    // Use (physical bucket, successor+1) for sparse chains, otherwise
    // keep direct links by rank. No bytes for an unchained live map.
    // The 32-byte inline directory has an unused suffix when the hash
    // is small or entirely external. Never touch live dictionary bytes.
    let links = (2 * successors).min(n);
    let history = links + dead * 8;
    let room = if hash <= 32 { 32 - hash } else { 32 };
    let tail = if history <= room { 0 } else { history };
    let meta = (prefix + keys + buckets + n + tail + tail_hash + 7) & !7;
    let row = n * 8;
    let directory = meta - prefix - keys;
    let bytes = meta + row;
    // Bits 0, 1 and 2 select the value row, iteration order (with any
    // external history) and optional lookup index. These three areas
    // have independent pointers. Keep keys at their required JIT offset.
    // Put the value row first, then take the largest fitting directory
    // or both. No allocator metadata is stored in an unused Lua slot.
    let (storage, external) = if spare >= bytes {
        (0, 0)
    } else {
        let mut flags = usize::from(spare >= row);
        let mut saved = flags * row;
        let room = spare - saved;
        let order = directory - tail_hash;
        if room >= directory {
            flags |= 2 | if tail_hash > 0 { 4 } else { 0 };
            saved += directory;
        } else if room >= order && (room < tail_hash || order >= tail_hash) {
            flags |= 2;
            saved += order;
        } else if tail_hash != 0 && room >= tail_hash {
            flags |= 4;
            saved += tail_hash;
        }
        (flags, bytes - saved)
    };
    if external + 64 > 24 * buckets || external > 1600 || bytes > 2040 {
        return 0;
    }
    // Byte 4 fits in the previously reserved descriptor byte. Bit 7
    // selects the external tail. Lower bits hold 0..56 live link bytes.
    let layout = links | if tail > 0 { 128 } else { 0 };
    ((storage as u64) << 40) | ((layout as u64) << 32) | ((dead as u64) << 24) | ((bytes as u64 / 8) << 16)
        | ((hash as u64) << 8) | n as u64
}

/// # Safety
/// The caller just validated this image, owns all output memory and
/// has allotted buckets+n order bytes and a separate history span
/// of link_bytes plus eight bytes per retired key, inline or external.
#[no_mangle]
pub unsafe extern "C" fn camp_private_pack(
    nodes: *const u64,
    image: *const u64,
    buckets: usize,
    n: usize,
    order: *mut u8,
    keys: *mut u64,
    values: *mut u64,
    history: *mut u8,
    link_bytes: u32,
) -> u32 {
    let span = camp_snapshot_order(image, order, buckets, n);
    let mut gap = history.add(link_bytes as usize);
    let mut next_link = history;
    for i in 0..buckets {
        let w = image.add(i).read();
        if w & SNAP_DEAD != 0 {
            gap.cast::<u64>().write_unaligned(w);
            gap = gap.add(8);
        }
    }
    for rank in 0..n {
        let i = *order.add(buckets + rank) as usize;
        let word = *image.add(i);
        *keys.add(rank) = word & SNAP_PTR;
        *values.add(rank) = *nodes.add(3 * i);
        let link = (word >> 48) as u8;
        if link_bytes as usize == n {
            *history.add(rank) = link;
        } else if link != 0 {
            *next_link = i as u8;
            *next_link.add(1) = link;
            next_link = next_link.add(2);
        }
    }
    span
}

/// Restore exact positions and collision successors on structural
/// writes. Nothing is rehashed and iteration order never depends on
/// the Rust allocator or the address of the compact directory.
///
/// # Safety
/// order, history, keys and both counts refer to the same packed layout. The
/// caller supplies buckets disjoint, writable GC64 nodes.
#[no_mangle]
pub unsafe extern "C" fn camp_private_restore(
    dst: *mut u64,
    buckets: usize,
    n: usize,
    order: *const u8,
    keys: *const u64,
    history: *const u8,
    link_bytes: u32,
    dead: u32,
) {
    for i in 0..buckets {
        let p = dst.add(3 * i);
        let slot = *order.add(i) as usize;
        if slot >= n {
            *p = u64::MAX;
            *p.add(1) = u64::MAX;
            *p.add(2) = 0;
        } else {
            let link = if link_bytes as usize == n {
                *history.add(slot) as usize
            } else { 0 };
            *p = slot as u64;
            *p.add(1) = *keys.add(slot) | SNAP_STR;
            *p.add(2) = if link == 0 {
                0
            } else {
                dst.add(3 * (link - 1)) as u64
            };
        }
    }
    if (link_bytes as usize) < n {
        for i in (0..link_bytes as usize).step_by(2) {
            let bucket = *history.add(i) as usize;
            let successor = *history.add(i+1) as usize - 1;
            *dst.add(bucket * 3 + 2) = dst.add(successor * 3) as u64;
        }
    }
    let mut gap = history.add(link_bytes as usize);
    for _ in 0..dead {
        let word = gap.cast::<u64>().read_unaligned();
        let i = (word >> 56) as usize;
        let link = ((word >> 48) & 255) as usize;
        let p = dst.add(3 * i);
        p.add(1).write(!SNAP_PTR | (word & SNAP_PTR));
        p.add(2).write(if link == 0 {
            0
        } else {
            dst.add(3 * (link - 1)) as u64
        });
        gap = gap.add(8);
    }
}

/// Retired identities are meaningful only for next(t, deleted). Follow
/// exactly the old bucket chain. Never dereference an anchor or turn it
/// into a GC root. All other lookups still go through the live index.
///
/// # Safety
/// order and history are the verified directory, keys contains n live
/// pointers, and start is an original physical bucket.
#[no_mangle]
pub unsafe extern "C" fn camp_private_next(
    order: *const u8,
    history: *const u8,
    keys: *const u64,
    buckets: usize,
    n: usize,
    mut start: usize,
    key: u64,
    link_bytes: u32,
    dead: u32,
) -> u32 {
    for _ in 0..buckets {
        if start >= buckets {
            break;
        }
        let rank = *order.add(start) as usize;
        let link = if rank < n {
            if key & !SNAP_PTR == SNAP_STR && *keys.add(rank) == (key & SNAP_PTR) {
                return start as u32 + 1;
            }
            if link_bytes as usize == n {
                *history.add(rank) as usize
            } else {
                let mut next = 0;
                // Pairs are emitted in increasing physical order.
                for i in (0..link_bytes as usize).step_by(2) {
                    let bucket = *history.add(i) as usize;
                    if bucket == start { next = *history.add(i+1) as usize; }
                    if bucket >= start { break; }
                }
                next
            }
        } else {
            let mut gap = history.add(link_bytes as usize);
            let mut next = 0;
            for _ in 0..dead {
                let word = gap.cast::<u64>().read_unaligned();
                let orig = (word >> 56) as usize;
                if orig == start {
                    if (word & SNAP_PTR) == (key & SNAP_PTR) {
                        return start as u32 + 1;
                    }
                    next = ((word >> 48) & 255) as usize;
                    break;
                }
                if orig > start {
                    break;
                }
                gap = gap.add(8);
            }
            next
        };
        if link == 0 {
            break;
        }
        start = link - 1;
    }
    u32::MAX
}

/// Record physical iteration positions, including all holes, separately
/// from the per-instance dense values. Never consult a dead payload.
///
/// # Safety
/// image is a validated n-word layout. order has n+live writable bytes.
#[no_mangle]
pub unsafe extern "C" fn camp_snapshot_order(
    image: *const u64,
    order: *mut u8,
    n: usize,
    live: usize,
) -> u32 {
    let mut k = live;
    let mut next = n;
    let mut span = 0;
    for i in (0..n).rev() {
        let word = *image.add(i);
        if word & SNAP_DEAD == 0 && word & SNAP_PTR != 0 {
            k -= 1;
            *order.add(n + k) = i as u8;
            *order.add(i) = k as u8;
            if next == n {
                span = i + 1;
            }
            next = i;
        } else {
            *order.add(i) = 64 + next as u8;
        }
    }
    span as u32
}

/// Copy live values only, in physical order. No references to backing
/// nodes are kept. In particular two rows never share mutable storage.
///
/// # Safety
/// ranks holds live physical positions for this exact, verified layout.
/// nodes and dst are disjoint, with cap >= live.
#[no_mangle]
pub unsafe extern "C" fn camp_snapshot_pack(
    nodes: *const u64,
    ranks: *const u8,
    dst: *mut u64,
    live: usize,
    cap: usize,
) {
    for i in 0..live {
        *dst.add(i) = *nodes.add(*ranks.add(i) as usize * 3);
    }
    ptr::write_bytes(dst.add(live), 0xff, cap - live);
}

/// Rebuild the actual Lua hash topology on a structural edit. The VM
/// replaces the temporary value indices with the current private values.
///
/// # Safety
/// image was validated for n buckets. dst is n uninitialized GC64 nodes.
#[no_mangle]
pub unsafe extern "C" fn camp_snapshot_restore(image: *const u64, dst: *mut u64, n: usize) {
    let mut slot = 0;
    for i in 0..n {
        let word = *image.add(i);
        let p = dst.add(3 * i);
        let key = word & SNAP_PTR;
        if word & SNAP_DEAD != 0 {
            *p = u64::MAX;
            *p.add(1) = key | !SNAP_PTR;
        } else if key == 0 {
            *p = u64::MAX;
            *p.add(1) = u64::MAX;
        } else {
            *p = slot;
            slot += 1;
            *p.add(1) = key | SNAP_STR;
        }
        let next = (word >> 48) as usize;
        *p.add(2) = if next == 0 {
            0
        } else {
            dst.add(3 * (next - 1)) as u64
        };
    }
}

/// Finish a successful field, method or global lookup. EDI holds a
/// packed operand whose low byte is the destination. Return the same
/// tagged value in RAX to the next instruction. No pointer is retained,
/// and stack observers always see a materialized result. The register
/// source is chosen at compile time, not by inspecting Lua values.
///
/// # Safety
/// out has 16 writable bytes. The GC64 dispatcher checks the register
/// convention. Only RAX, EDI and flags are clobbered on this return path.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_lookup_result(out: *mut u8, src: u32) -> u32 {
    let index = [0x40, 0x0f, 0xb6, 0xff]; // movzx edi,dil
    ptr::copy_nonoverlapping(index.as_ptr(), out, 4);
    let mut n = 4;
    match src {
        0 => (), // value already in rax
        5 | 6 | 10 | 11 => {
            // mov rax,rbp/rsi/r10/r11
            let b = [
                if src >= 8 { 0x4c } else { 0x48 },
                0x89,
                0xc0 | ((src as u8 & 7) << 3),
            ];
            ptr::copy_nonoverlapping(b.as_ptr(), out.add(n), 3);
            n += 3;
        }
        255 => {
            let b = [0x48, 0x83, 0xc8, 0xff]; // nil
            ptr::copy_nonoverlapping(b.as_ptr(), out.add(n), 4);
            n += 4;
        }
        _ => return 0,
    }
    let store = [0x48, 0x89, 0x04, 0xfb]; // mov [rbx+rdi*8],rax
    ptr::copy_nonoverlapping(store.as_ptr(), out.add(n), 4);
    (n + 4) as u32
}

/// Extend a shaped method inline cache after the normal ID comparison.
/// A private layout owns its descriptor. A trainable offset is safe only
/// if both the slot range and the *current* key are checked. No address
/// from a previous call becomes a constant in the generated code.
/// RCX = live table, EAX = masked tag, RDX = key, R10D = byte offset.
/// An ID hit keeps ZF. All other exits set ZF only for the exact live key.
/// Clobbers EAX, R11 and flags. Read/write barriers stay in the caller.
///
/// # Safety
/// out is a writable 48-byte compiler staging area.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_shape_guard(out: *mut u8) -> u32 {
    let mut code = [
        0x74u8, 0, // je done (same immutable ID)
        0x85, 0xc0, // test eax,eax
        0x79, 0, // jns miss (ordinary hash)
        0x41, 0xf6, 0xc2, 0x07, // test r10b,7
        0x75, 0, // jne miss (unaligned)
        0x4c, 0x8b, 0x59, 0x28, // mov r11,[rcx+node]
        0x41, 0x0f, 0xb6, 0x43, 0x60, // movzx eax,byte [r11+nkeys]
        0xc1, 0xe0, 0x03, // shl eax,3
        0x41, 0x39, 0xc2, // cmp r10d,eax
        0x73, 0, // jae miss
        0x4b, 0x39, 0x54, 0x13, 0x78, // cmp [r11+r10+vector],rdx
        0xeb, 0, // jmp done
        0x83, 0xc8, 0x01, // miss: or eax,1
    ];
    let end = code.len();
    let miss = end - 3;
    for (pos, dest) in [(1, end), (5, miss), (11, miss), (28, miss), (35, end)] {
        code[pos] = (dest - pos - 1) as u8;
    }
    core::ptr::copy_nonoverlapping(code.as_ptr(), out, end);
    end as u32
}

/// One shared x86-64 field probe per JIT arena. The site supplies the
/// original constant (rdx), IC (r8) and checked table (r11). Preserve rax,
/// rcx, rdx, r8 and r11; use r9 and r10 only. ZF=1 returns the live slot
/// in r10. No callback, allocation, retained pointer or field value here.
///
/// # Safety
/// out is a writable 128-byte compiler staging buffer. The VM checks all
/// referenced struct offsets when building the emitter.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_slot(out: *mut u8, string_tag: u64) -> u32 {
    let mut b = [0u8; 128];
    let mut n = 0usize;
    macro_rules! put {
        ($($x:expr),+ $(,)?) => {{
            let bytes = [$($x),+];
            b[n..n+bytes.len()].copy_from_slice(&bytes);
            n += bytes.len();
        }};
    }
    put!(0x45, 0x8b, 0x08, 0x45, 0x8b, 0x50, 4); // r9d=hint, r10d=byte offset
    put!(0x45, 0x85, 0xc9, 0x78, 0); // js shape
    let shaped = n;
    put!(0x74, 0); // zero is an untrained site
    let cold = n;
    put!(0x45, 0x3b, 0x4b, 52, 0x75, 0); // cmp r9d,[r11+hmask]
    let resized = n;
    put!(0x4d, 0x03, 0x53, 40, 0x49, 0xb9); // add r10,[r11+node]; movabs r9,tag
    b[n..n + 8].copy_from_slice(&string_tag.to_le_bytes());
    n += 8;
    put!(0x49, 0x09, 0xd1, 0x4d, 0x3b, 0x4a, 8, 0xc3); // or r9,rdx; cmp r9,[r10+8]; ret
    let dense = n;
    put!(0x45, 0x33, 0x4b, 56, 0x41, 0xf7, 0xc1, 0xff, 0xff, 0, 0x80, 0x74, 0);
    let same = n;
    // Sign mismatch means an ordinary table. Never interpret it as a
    // shape. A different shape can still use the same first eight slots,
    // but only after a full live key identity check.
    put!(0x78, 0);
    let ordinary = n;
    // The cached offset belongs to some shaped table. For long private
    // and polymorphic rows, look up this table's live key after a real
    // length check, even when the shape ID cannot be retained by an IC.
    put!(0x4d, 0x8b, 0x4b, 40); // mov r9,[r11+node]
    put!(0x41, 0x83, 0xfa, 56, 0x77, 0);
    let outside = n;
    put!(0x4b, 0x39, 0x54, 0x11, 120, 0x75, 0);
    let changed = n;
    let hit = n;
    // mov r9,[r11+array]; lea r10,[r9+r10]. Neither instruction
    // overwrites ZF from the exact layout/identity comparison.
    put!(0x4d, 0x8b, 0x4b, 16, 0x4f, 0x8d, 0x14, 0x11);
    let ret = n;
    put!(0xc3);
    let wide = n;
    put!(0x41, 0xc1, 0xea, 3); // shr r10d,3 (offset from an aligned TValue)
    put!(0x45, 0x3a, 0x51, 96, 0x73, 0); // cmp r10b,[r9+nkeys]; jae miss
    let short = n;
    put!(0x41, 0xc1, 0xe2, 3); // restore byte offset
    put!(0x4b, 0x39, 0x54, 0x11, 120, 0x74, 0); // cmp [r9+r10+keys],rdx; je hit
    let match_key = n;
    let empty = n;
    put!(0x41, 0x83, 0xc9, 1, 0xc3); // or r9d,1; ret with ZF clear
    for (from, to) in [
        (shaped, dense),
        (cold, empty),
        (resized, ret),
        (same, hit),
        (ordinary, ret),
        (outside, wide),
        (short, empty),
        (match_key, hit),
        (changed, ret),
    ] {
        b[from - 1] = (to as isize - from as isize) as u8;
    }
    ptr::copy_nonoverlapping(b.as_ptr(), out, n);
    n as u32
}

/// Lower a colon call (entity updates, recursive tree visits and mod
/// callbacks) into the register convention of the shared method cache.
/// The original MOV has already published self in its Lua register. On
/// straight-line entry reuse that exact value. On any jump target reload
/// the live receiver. The prototype keeps the interned key alive; only its
/// immutable hash, never the function or class, is embedded here.
///
/// # Safety
/// out is a 32-byte staging area, not executable memory.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_method(
    out: *mut u8,
    packed: u32,
    key: u32,
    sid: u32,
    forward: u32,
) -> u32 {
    let recv = ((packed >> 8) & 255) as i32 * 8;
    let off = -8 * (1 + (key & 255) as i32);
    let mut p = out;
    macro_rules! put {
        ($s:expr) => {{
            let a = $s;
            ptr::copy_nonoverlapping(a.as_ptr(), p, a.len());
            p = p.add(a.len());
        }};
    }
    if forward != 0 {
        put!([0x48, 0x89, 0xc1]); // mov rcx,rax
    } else if recv < 128 {
        put!([0x48, 0x8b, 0x4b, recv as u8]);
    } else {
        put!([0x48, 0x8b, 0x8b]);
        put!(recv.to_le_bytes());
    }
    // rdx = KBASE[-1-key], eax = sid, edi = bytecode operands.
    if off >= -128 {
        put!([0x48, 0x8b, 0x55, off as u8]);
    } else {
        put!([0x48, 0x8b, 0x95]);
        put!(off.to_le_bytes());
    }
    put!([0xb8]);
    put!(sid.to_le_bytes());
    put!([0xbf]);
    put!(packed.to_le_bytes());
    p.offset_from(out) as u32
}

/// Decode the callee once, retaining both the pointer (r9) and the type
/// tag (r11) across every guard up to the direct call. The C, builtin,
/// vararg and __call dispatchers can consume this pair without another
/// stack load. No call, allocation or stack move occurs between them.
///
/// # Safety
/// out is a 32-byte writable staging buffer. slot is a Lua register.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_callee(out: *mut u8, slot: u32, forward: u32) -> u32 {
    let off = (slot & 255) * 8;
    let n = if forward != 0 {
        ptr::copy_nonoverlapping([0x49, 0x89, 0xc1].as_ptr(), out, 3); // mov r9,rax
        3
    } else if off < 128 {
        ptr::copy_nonoverlapping([0x4c, 0x8b, 0x4b, off as u8].as_ptr(), out, 4);
        4
    } else {
        ptr::copy_nonoverlapping([0x4c, 0x8b, 0x8b].as_ptr(), out, 3);
        ptr::copy_nonoverlapping(off.to_le_bytes().as_ptr(), out.add(3), 4);
        7
    };
    let split = [
        0x4d, 0x89, 0xcb, // mov r11,r9
        0x49, 0xc1, 0xe1, 17, // shl r9,17
        0x49, 0xc1, 0xfb, 47, // sar r11,47
        0x49, 0xc1, 0xe9, 17, // shr r9,17
    ];
    ptr::copy_nonoverlapping(split.as_ptr(), out.add(n), split.len());
    (n + split.len()) as u32
}

/// Emit the two most common fixed-argument Lua call shapes. Reload the
/// caller from the live callee base, even when the VM stack was relocated.
/// Restore L->base before touching the old frame. RCX is an offset from
/// the callee, never a pointer to be retained across stack growth.
///
/// # Safety
/// The VM checks the hook, callable, entry tier and frame first. out is a
/// 64-byte writable staging area. BASE=RBX, L=R15. eax counts results+1.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_fixed_call(
    out: *mut u8,
    delta: u32,
    nargs: u32,
    base_offset: u32,
    results: u32,
) -> u32 {
    if !(16..=2056).contains(&delta) || base_offset > 127 || !matches!(results, 1 | 2) {
        return 0;
    }
    // A callback after a large local tuple may be above slot 13.
    // Encode the full positive frame distance instead of falling back
    // to the generic result-copy routine or truncating an imm8.
    if delta >= 128 {
        let [d0, d1, d2, d3] = delta.to_le_bytes();
        let [s0, s1, s2, s3] = (delta - 16).to_le_bytes();
        let [a0, a1, a2, a3] = nargs.to_le_bytes();
        let b = base_offset as u8;
        let prefix = [
            0x48, 0x81, 0xc3, d0, d1, d2, d3, 0x49, 0x89, 0x5f, b, 0xba, a0, a1, a2, a3, 0xff,
            0xd0, 0x48, 0x81, 0xeb, d0, d1, d2, d3, 0x49, 0x89, 0x5f, b,
        ];
        ptr::copy_nonoverlapping(prefix.as_ptr(), out, prefix.len());
        if results == 1 {
            return prefix.len() as u32;
        }
        let first = [
            0x83, 0xf8, 1, 0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff, 0x76,
            8, // skip the entire load when no value was returned
            0x48, 0x8b, 0x84, 0x0b, d0, d1, d2, d3, 0x48, 0x89, 0x83, s0, s1, s2, s3,
        ];
        ptr::copy_nonoverlapping(first.as_ptr(), out.add(prefix.len()), first.len());
        return (prefix.len() + first.len()) as u32;
    }
    let d = delta as u8;
    let b = base_offset as u8;
    let a = nargs.to_le_bytes();
    let call = [
        0x48, 0x83, 0xc3, d, // add rbx,delta
        0x49, 0x89, 0x5f, b, // mov [r15+base],rbx
        0xba, a[0], a[1], a[2], a[3], 0xff, 0xd0, // mov edx,nargs1; call rax
        0x48, 0x83, 0xeb, d, // sub rbx,delta
        0x49, 0x89, 0x5f, b,
    ];
    ptr::copy_nonoverlapping(call.as_ptr(), out, call.len());
    if results == 1 {
        return call.len() as u32;
    }
    // Do not issue a speculative memory operand (cmov) when there was
    // no return value. RCX may be meaningless in that case.
    let first = [
        0x83,
        0xf8,
        1, // cmp eax,1
        0x48,
        0xc7,
        0xc0,
        0xff,
        0xff,
        0xff,
        0xff, // mov rax,-1 (leaves flags intact)
        0x76,
        5, // jbe store
        0x48,
        0x8b,
        0x44,
        0x0b,
        d, // mov rax,[rbx+rcx+delta]
        0x48,
        0x89,
        0x43,
        d - 16, // store: mov [rbx+delta-16],rax
    ];
    ptr::copy_nonoverlapping(first.as_ptr(), out.add(call.len()), first.len());
    (call.len() + first.len()) as u32
}

/// Plain conditional jumps need only the top sixteen bits of a GC64
/// value. False and nil are the two tags starting with 0xffff. A copied
/// operand or a live forwarded register still takes the full VM path.
///
/// # Safety
/// out is writable for 8 bytes. The VM enforces a fixed GC64 tag layout,
/// a materialized Lua slot and RBX = BASE.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_truth(out: *mut u8, slot: u32) -> u32 {
    let offset = (slot & 255) * 8 + 6;
    // cmp word [rbx+disp], -1
    out.write(0x66);
    out.add(1).write(0x83);
    if offset <= 127 {
        out.add(2).write(0x7b);
        out.add(3).write(offset as u8);
        out.add(4).write(0xff);
        5
    } else {
        out.add(2).write(0xbb);
        out.add(3).cast::<u32>().write_unaligned(offset);
        out.add(7).write(0xff);
        8
    }
}

/// Emit only the compare for a GC64 double guard, leaving the branch and
/// original slow path to the VM. A tag starts at bit 47. An unsigned
/// comparison of the high dword against (LJ_TISNUM << 15) gives exactly
/// the same condition as the old signed shift + unsigned 32-bit compare.
/// No floating-point operation runs on a tagged non-number. RAX retains a
/// forwarded value. Scratch r9 is volatile and no Lua references survive.
///
/// # Safety
/// out is a 16-byte compiler staging area. The caller proves RBX is BASE
/// and that a forwarded RAX still holds the exact live slot.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_number(out: *mut u8, slot: u32, forward: u32, tag: u32) -> u32 {
    if slot > 255 || tag != !13u32 {
        return 0;
    }
    if forward != 0 {
        // mov r9,rax; sar r9,47; cmp r9d,sign_extended_tag
        let b = [
            0x49, 0x89, 0xc1, 0x49, 0xc1, 0xf9, 47, 0x41, 0x83, 0xf9, tag as u8,
        ];
        ptr::copy_nonoverlapping(b.as_ptr(), out, b.len());
        return b.len() as u32;
    }
    let disp = slot * 8 + 4;
    out.write(0x81);
    let n = if disp < 128 {
        out.add(1).write(0x7b);
        out.add(2).write(disp as u8);
        3
    } else {
        out.add(1).write(0xbb);
        out.add(2).cast::<u32>().write_unaligned(disp);
        6
    };
    out.add(n).cast::<u32>().write_unaligned(tag << 15);
    n as u32 + 4
}

/// Emit the guarded numeric part of an in-place update in the VM's SysV
/// x64 register convention. RBX = BASE, RBP = KBASE, R10 = live Node*.
/// The VM has already checked the receiver, key, types and all store guards.
/// Emit short displacements where possible. Preserve the result in its Lua
/// register (it may still be read) as well as in the object's value slot.
///
/// # Safety
/// out is a writable, non-executable 40-byte compiler staging buffer.
#[no_mangle]
pub unsafe extern "C" fn camp_emit_update(
    out: *mut u8,
    kind: u32,
    dst: u32,
    receiver: u32,
    rhs: u32,
    reread: u32,
) -> u32 {
    if (dst | receiver | rhs) > 255 || dst == receiver || kind >= 8 || (kind >= 4 && dst == rhs) {
        return 0;
    }
    let op = match kind % 4 {
        0 => 0x58,
        1 => 0x5c,
        2 => 0x59,
        _ => 0x5e,
    };
    let mut p = out;
    macro_rules! bytes {
        ($($b:expr),+) => {{ $(p.write($b); p = p.add(1);)+ }};
    }
    // The type guard retained the exact original double in rax. No
    // second dependent load from the entity slot. movq xmm0,rax
    bytes!(0x66, 0x48, 0x0f, 0x6e, 0xc0);
    // addsd/subsd/mulsd/divsd xmm0,[rbp|rbx+rhs*8]
    let base = if kind < 4 { 5 } else { 3 };
    bytes!(0xf2, 0x0f, op);
    if rhs < 16 {
        bytes!(0x40 | base, (rhs * 8) as u8);
    } else {
        bytes!(0x80 | base, (rhs * 8) as u8, (rhs >> 5) as u8, 0, 0);
    }
    // movsd [rbx+dst*8],xmm0
    bytes!(0xf2, 0x0f, 0x11);
    if dst < 16 {
        bytes!(0x43, (dst * 8) as u8);
    } else {
        bytes!(0x83, (dst * 8) as u8, (dst >> 5) as u8, 0, 0);
    }
    // A following unbranched load sees exactly this double. On the cold
    // path the VM instead repeats the actual read (including __index).
    if reread < 256 && reread != dst {
        bytes!(0xf2, 0x0f, 0x11);
        if reread < 16 {
            bytes!(0x43, (reread * 8) as u8);
        } else {
            bytes!(0x83, (reread * 8) as u8, (reread >> 5) as u8, 0, 0);
        }
    }
    // movsd [r10],xmm0
    bytes!(0xf2, 0x41, 0x0f, 0x11, 0x02);
    p.offset_from(out) as u32
}

/// Order only detached reserve blocks for batched Linux page release.
/// Pointer identity survives the sort. No block or VM data is read here.
///
/// # Safety
/// The caller supplies n distinct pointers in an exclusive stack buffer
/// (at most 512). The blocks have already been unlinked from their bins.
#[no_mangle]
pub unsafe extern "C" fn camp_sort_blocks(blocks: *mut *mut u8, n: u32) {
    let len = n as usize;
    // Small fixed scratch, no allocator or standard-library sort in GC.
    let mut gap = 1;
    while gap * 3 + 1 < len {
        gap = gap * 3 + 1;
    }
    while gap > 0 {
        for i in gap..len {
            let p = *blocks.add(i);
            let mut j = i;
            while j >= gap && (*blocks.add(j - gap) as usize) > p as usize {
                *blocks.add(j) = *blocks.add(j - gap);
                j -= gap;
            }
            *blocks.add(j) = p;
        }
        gap /= 3;
    }

    // Discard the largest contiguous runs first under the VM's fixed
    // syscall quota. Rearrange whole runs by size, never merge across a
    // gap. Kept on stack, outside the VM, during explicit collection.
    if len > 32 && len <= 512 {
        let mut pending = [ptr::null_mut::<u8>(); 512];
        let mut counts = [0usize; 17];
        let mut widths = [0u8; 512];
        let mut start = 0;
        while start < len {
            let mut end = start + 1;
            while end < len
                && end - start < 16
                && *blocks.add(end) as usize == *blocks.add(end - 1) as usize + 65536
            {
                end += 1;
            }
            let width = end - start;
            counts[width.min(16)] += width;
            widths[start] = width as u8;
            start = end;
        }
        let mut cursor = 0;
        for count in counts.iter_mut().rev() {
            let slots = *count;
            *count = cursor;
            cursor += slots;
        }
        start = 0;
        while start < len {
            let width = widths[start] as usize;
            let pos = &mut counts[width.min(16)];
            ptr::copy_nonoverlapping(blocks.add(start), pending.as_mut_ptr().add(*pos), width);
            *pos += width;
            start += width;
        }
        ptr::copy_nonoverlapping(pending.as_ptr(), blocks, len);
    }
}

/// Plan method-JIT lookup hints in the compiler's existing PC scratch.
/// Entries are either -1, (receiver << 8) | key, or 0x10000 | global.
/// Only the hint is shared. Generated code always rechecks live values.
///
/// # Safety
/// The VM owns len initialized 32-bit entries (at most 4096). Negative
/// outputs stay invalid branch targets until replaced by code offsets.
#[no_mangle]
pub unsafe extern "C" fn camp_ic_plan(plan: *mut i32, len: u32) -> u32 {
    let mut recent = [[0u32; 2]; 128];
    let mut counts = 0u32;
    for i in 1..len as usize {
        let pc = plan.add(i);
        let id = *pc as u32;
        if id > 0x1ffff {
            continue;
        }
        let pair = &mut recent[(id.wrapping_mul(0x9e3779b1) >> 25) as usize];
        let tag = id << 15;
        let slot = if pair[0] >> 15 == id && pair[0] != 0 {
            pair[0] & 0x7fff
        } else {
            let slot = if pair[1] >> 15 == id && pair[1] != 0 {
                pair[1] & 0x7fff
            } else {
                // Low half counts field hints, high half counts globals.
                let shift = (id >> 16) * 16;
                counts += 1 << shift;
                (counts >> shift) & 0xffff
            };
            pair[1] = pair[0];
            pair[0] = tag | slot;
            slot
        };
        *pc = -1 - slot as i32;
    }
    counts
}

#[repr(C)]
pub struct Range {
    start: usize,
    end: usize,
    chunk: *mut u8,
    seen: u32,
    bump: u8,
    empty: u8,
    reserve: u8,
    parked: u8,
}
const _: () = assert!(core::mem::size_of::<Range>() == 32);

// A disjoint run of entirely free slots. This header occupies the first
// slot, outside the released pages. The VM reuses the span by bumping.
#[repr(C)]
pub struct Run {
    next: *mut Run,
    end: *mut u8,
}
const _: () = assert!(core::mem::size_of::<Run>() == 16);

extern "C" {
    fn camp_discard_pages(start: *mut u8, len: usize) -> i32;
}

/// Reuse physical memory after a full collection. A warm 64 KiB block
/// assigned to an uncommon width may retain a large never-issued tail.
/// Keep the next two pages ready and only return at least four full pages.
/// Do not visit partially freed objects or touch allocator metadata.
///
/// # Safety
/// [start,end) is an unused contiguous suffix of one VM-owned, anonymous
/// reserve block. The VM is quiescent, the suffix contains no list links
/// and a future allocation will initialize every used byte before reading.
#[no_mangle]
pub unsafe extern "C" fn camp_release_tail(start: *mut u8, end: *mut u8) -> u32 {
    let a = start as usize;
    let b = end as usize;
    if a == 0 || b <= a || b - a > 65536 {
        return 0;
    }
    let first = (a + 8192 + 4095) & !4095;
    let last = b & !4095;
    if last < first + 16384 {
        return 0;
    }
    // Count attempts, including a refused memory advice.
    let _ = camp_discard_pages(start.add(first - a), last - first);
    1
}

/// Give back only whole pages inside unused dlmalloc chunks. Include
/// the top and designated victim (not present in the trees). Protect
/// links, boundary tags, the leading page of each interval and at least
/// two 128 KiB growth increments of reusable interiors across the heap.
/// Share the detached-block syscall allowance.
///
/// # Safety
/// The bundled VM allocator is quiescent. The two arrays describe n
/// disjoint, currently free interiors, excluding header and footer.
#[no_mangle]
pub unsafe extern "C" fn camp_free_interiors(
    starts: *const *mut u8,
    sizes: *const usize,
    n: u32,
    budget: u32,
) -> u32 {
    if n == 0 || n > 64 || budget == 0 {
        return 0;
    }
    let mut spans = [(ptr::null_mut::<u8>(), 0usize); 64];
    let mut capacity = 0usize;
    let mut used = 0;
    for i in 0..n as usize {
        let p = *starts.add(i);
        let skip = (p as usize).wrapping_neg() & 4095;
        let len = (*sizes.add(i)).saturating_sub(skip) & !4095usize;
        if len < 24576 {
            continue;
        }
        capacity = capacity.saturating_add(len);
        let mut insert = (p.add(skip), len);
        for dest in spans.iter_mut().take(used + 1) {
            if insert.1 > dest.1 {
                core::mem::swap(dest, &mut insert);
            }
        }
        used += 1;
    }
    let mut cold = capacity.saturating_sub(256 * 1024);
    let mut calls = budget;
    for &(p, len) in spans.iter().take(used) {
        // When the top is large, return contiguous ranges from its end.
        // No individual advice exceeds 1 MiB and no two ranges overlap.
        let mut end = len;
        while cold >= 16384 && end >= 20480 && calls != 0 {
            let release = cold.min(end - 4096).min(1024 * 1024);
            end -= release;
            calls -= 1;
            if camp_discard_pages(p.add(end), release) != 0 {
                return budget - calls;
            }
            cold -= release;
        }
        if calls == 0 || cold < 16384 {
            break;
        }
    }
    budget - calls
}

// Find the longest contiguous free run in a chunk, skipping zero words
// and joining one-runs across word boundaries. The last word is padded
// with zeros. No access to slot contents or to adjacent chunks.
#[inline]
unsafe fn longest_run(bitmap: *const u64, stride: usize) -> (usize, usize) {
    let (mut best, mut len, mut carry) = (0, 0, 0);
    for i in 0..stride {
        let mut word = *bitmap.add(i);
        let mut off = 0;
        if word & 1 == 0 {
            carry = 0;
        }
        while word != 0 {
            let zeros = word.trailing_zeros() as usize;
            off += zeros;
            word >>= zeros;
            let ones = word.trailing_ones() as usize;
            let count = carry + ones;
            off += ones;
            if count > len {
                best = i * 64 + off - count;
                len = count;
            }
            if off == 64 {
                carry = count;
                break;
            }
            carry = 0;
            word >>= ones;
        }
    }
    (best, len)
}

// Bit range [start, end) clipped to word j, including unaligned edges.
#[inline(always)]
fn span_mask(start: usize, end: usize, j: usize) -> u64 {
    let lo = start.saturating_sub(j * 64);
    let hi = ((j + 1) * 64).saturating_sub(end);
    (u64::MAX << lo) & (u64::MAX >> hi)
}

// Protect every live slot, both boundary pages and the intrusive header.
// Only dedicated, page-aligned Linux reserve chunks are eligible.
#[inline]
unsafe fn park(
    r: &Range,
    bits: *mut u64,
    slot: usize,
    step: usize,
    runs: *mut *mut Run,
    count: usize,
) -> usize {
    if count * step < 4096 {
        return 0;
    }
    let offset = r.start - r.chunk as usize + slot * step;
    let end = offset + count * step;
    let lo = (offset + core::mem::size_of::<Run>() + 4095) & !4095;
    let hi = end & !4095;
    if lo + 4096 > hi || hi > 65536 {
        return 0;
    }
    // No failure exits from camp_relink after the first page is dropped.
    // Rebuild solely from scratch bits, never from the old intrusive links.
    if camp_discard_pages(r.chunk.add(lo), hi - lo) != 0 {
        return 0;
    }
    let run = r.chunk.add(offset).cast::<Run>();
    ptr::write(
        run,
        Run {
            next: *runs,
            end: r.chunk.add(end),
        },
    );
    *runs = run;
    for j in (slot >> 6)..=((slot + count - 1) >> 6) {
        *bits.add(j) &= !span_mask(slot, slot + count, j);
    }
    count
}

// One bit per free slot. Verify every range and the entire free list
// before writing a single link. The caller can always use upstream trim
// when scratch is unavailable or a list is only partially indexed.
#[inline(always)]
unsafe fn owner(ranges: *mut Range, n: usize, cached: usize, addr: usize) -> usize {
    let prev = &*ranges.add(cached);
    if addr >= prev.start && addr < prev.end {
        return cached;
    }
    // Both directions occur after an allocation burst: callers free
    // freshly issued slots in reverse, and the previous GC leaves runs
    // in forward order. Skip binary search at either adjacent boundary.
    if addr < prev.start && cached != 0 {
        let left = &*ranges.add(cached - 1);
        if addr >= left.start && addr < left.end {
            return cached - 1;
        }
    }
    if addr >= prev.end && cached + 1 < n {
        let next = &*ranges.add(cached + 1);
        if addr >= next.start && addr < next.end {
            return cached + 1;
        }
    }
    let (mut lo, mut hi) = if addr < prev.start {
        (0, cached)
    } else {
        (cached + 1, n)
    };
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if (*ranges.add(mid)).start <= addr {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo > 0 && addr < (*ranges.add(lo - 1)).end {
        lo - 1
    } else {
        n
    }
}

/// # Safety
/// C supplies all sorted, non-overlapping chunks of one size class, an
/// exclusively owned, disjoint hot and cold lists and n*stride writable
/// u64 words. The VM is stopped at a collection point while they change.
/// On failure, only temporary scratch is modified.
#[no_mangle]
pub unsafe extern "C" fn camp_relink(
    ranges: *mut Range,
    count: u32,
    size: u32,
    bits: *mut u64,
    words: usize,
    head: *mut *mut u8,
    free: *mut u32,
    runs: *mut *mut Run,
    parked_slots: *mut u32,
    allowance: *mut u32,
    bump_at: usize,
    bump_end: usize,
) -> i32 {
    let n = count as usize;
    let step = size as usize;
    if n == 0 || !(16..=1600).contains(&step) || step % 8 != 0 || bits.is_null() {
        return 0;
    }
    let stride = (65536 / step + 63) / 64;
    if words < n * stride {
        return 0;
    }
    let mut end = 0;
    for i in 0..n {
        let r = &mut *ranges.add(i);
        if r.start < end
            || r.start != r.chunk as usize + 16
            || r.start & 7 != 0
            || r.end <= r.start
            || r.end - r.start > 65536
            || (r.end - r.start) % step != 0
        {
            return 0;
        }
        r.parked = 0;
        r.seen = 0;
        end = r.end;
    }
    ptr::write_bytes(bits, 0, n * stride);
    // Use one reciprocal per class, rather than a variable divide per
    // slot. For a valid distance <65536 the quotient error is <1/65536,
    // strictly below the smallest non-zero fractional part (1/1600).
    // The multiply-back check also rejects any non-aligned pointer.
    let reciprocal = ((1usize << 32) + step - 1) / step;
    let mut p = *head;
    let mut hint = 0;
    let mut previous = 0usize;
    let mut sorted = true;
    for _ in 0..*free {
        if p.is_null() {
            return 0;
        }
        let addr = p as usize;
        hint = owner(ranges, n, hint, addr);
        if hint == n {
            return 0;
        }
        let range = &*ranges.add(hint);
        // A free list must not alias the active bump interval, including
        // one that was reactivated from a formerly parked span.
        if range.bump != 0 && addr >= bump_at && addr < bump_end {
            return 0;
        }
        let dist = addr - range.start;
        let slot = (dist * reciprocal) >> 32;
        if slot * step != dist {
            return 0;
        }
        let word = bits.add(hint * stride + (slot >> 6));
        let mask = 1u64 << (slot & 63);
        if *word & mask != 0 {
            return 0;
        }
        *word |= mask;
        (*ranges.add(hint)).seen += 1;
        sorted &= addr > previous;
        previous = addr;
        p = ptr::read(p.cast::<*mut u8>());
    }
    if !p.is_null() {
        return 0;
    }

    // Include parked intervals temporarily to catch overlaps with both
    // hot slots and other parked intervals without reading returned pages.
    let mut cold = *runs;
    let mut checked = 0usize;
    while !cold.is_null() {
        let start = cold as usize;
        let i = owner(ranges, n, 0, start);
        if i == n {
            return 0;
        }
        let r = &mut *ranges.add(i);
        if r.parked >= 4 || r.reserve != 1 || (start - r.start) % step != 0 {
            return 0;
        }
        let end = (*cold).end as usize;
        if end <= start || end > r.end || (end - start) % step != 0 {
            return 0;
        }
        let first = (start - r.start) / step;
        let amount = (end - start) / step;
        for j in (first >> 6)..=((first + amount - 1) >> 6) {
            let word = bits.add(i * stride + j);
            let mask = span_mask(first, first + amount, j);
            if *word & mask != 0 {
                return 0;
            }
            *word |= mask;
        }
        r.parked += 1;
        r.seen += amount as u32;
        checked += amount;
        cold = (*cold).next;
    }
    if checked != *parked_slots as usize {
        return 0;
    }

    // Both shared spans and entire reserve blocks can be reused. A current bump
    // may have a never-issued suffix. Prove the entire prefix is free
    // using the already validated bitmap. Never inspect slot contents
    // in the unissued suffix or any previously returned pages.
    let mut empty_count = 0;
    let mut largest = 0;
    let mut keep = 0;
    for i in 0..n {
        let r = &mut *ranges.add(i);
        let total = r.seen;
        let mut empty = r.bump == 0 && total as usize * step == r.end - r.start;
        if r.reserve != 0
            && r.bump != 0
            && bump_end == r.end
            && r.start + total as usize * step == bump_at
        {
            let prefix = total as usize;
            empty = (0..(prefix + 63) / 64)
                .all(|j| *bits.add(i * stride + j) == span_mask(0, prefix, j));
        }
        r.empty = u8::from(empty);
        if empty {
            empty_count += 1;
            if r.reserve != 2 && total >= largest {
                largest = total;
                keep = i;
            }
        }
    }
    if empty_count == n && largest > 0 {
        (*ranges.add(keep)).empty = 0;
        empty_count -= 1;
    }
    // Base the hot reserve on surviving chunks, not on pre-GC peaks.
    // Keep two full blocks for heavily used small allocations, half a
    // block in sparse classes. This includes no previously parked slots.
    let occupied = n - empty_count;
    let warm = if occupied <= 4 {
        16384
    } else if occupied <= 16 {
        32768
    } else if occupied <= 64 || step >= 192 {
        65536
    } else {
        131072
    };
    // Small holes are worthwhile only in sparse classes; do not pay
    // page faults on busy bins or crowd out larger candidates.
    let min_pages = if occupied <= 16 { 1 } else { 2 };
    let floor = 4096 * min_pages;
    // An ordered hot list with no reclaimable chunk and no remaining
    // page allowance is already the desired output.
    if sorted && empty_count == 0 && (*allowance == 0 || (*free as usize) * step < warm + floor) {
        return 1;
    }

    // Unlink descriptors before the VM relinquishes an entire chunk.
    let mut link = runs;
    while !(*link).is_null() {
        let item = *link;
        let i = owner(ranges, n, 0, item as usize);
        if (*ranges.add(i)).empty != 0 {
            *link = (*item).next;
            *parked_slots -= (((*item).end as usize - item as usize) / step) as u32;
        } else {
            let r = &mut *ranges.add(i);
            let first = (item as usize - r.start) / step;
            let last = ((*item).end as usize - r.start) / step;
            r.seen -= (last - first) as u32;
            for j in (first >> 6)..=((last - 1) >> 6) {
                *bits.add(i * stride + j) &= !span_mask(first, last, j);
            }
            link = ptr::addr_of_mut!((*item).next);
        }
    }

    // Preserve a hot runway per size class. Small bursts should reuse
    // prefaulted slots before touching a returned page.
    let mut available = 0usize;
    for i in 0..n {
        let r = &*ranges.add(i);
        if r.empty == 0 {
            available += r.seen as usize;
        }
    }
    let mut spare = available.saturating_sub((warm + step - 1) / step);
    // Spend the existing syscall quota on useful pages, not on whichever
    // small holes happen to be at the highest addresses. Consider one
    // interval per chunk per pass. Additional spans use leftover budget.
    let mut budget = (*allowance).min(16) as usize;
    let mut changed = empty_count != 0;
    #[derive(Copy, Clone, Default)]
    struct Candidate {
        pages: usize,
        chunk: usize,
        start: usize,
        count: usize,
    }
    for _ in 0..4 {
        if !(1..=16).contains(&budget) || spare * step < floor {
            break;
        }
        let mut selected = [Candidate::default(); 16];
        // Cap the insertion cursor locally. This object is linked without
        // Rust's panic runtime, even for bounds checks.
        let last = (budget - 1).min(selected.len() - 1);
        let mut used = 0;
        for i in (0..n).rev() {
            let r = &*ranges.add(i);
            if r.empty != 0
                || r.parked >= 4
                // Only the checked bitmap supplies the candidate. The
                // unissued suffix is disjoint and is never part of it.
                || r.reserve != 1
                || r.chunk as usize & 4095 != 0
                || r.seen as usize * step < floor
            {
                continue;
            }
            let (start, count) = longest_run(bits.add(i * stride), stride);
            let count = count.min(spare);
            let offset = r.start - r.chunk as usize + start * step;
            let first = (offset + core::mem::size_of::<Run>() + 4095) / 4096;
            let pages = ((offset + count * step) / 4096).saturating_sub(first);
            if pages < min_pages || (used == budget && selected[last].pages >= pages) {
                continue;
            }
            let mut j = used.min(last);
            while j > 0 && selected[j - 1].pages < pages {
                selected[j] = selected[j - 1];
                j -= 1;
            }
            selected[j] = Candidate {
                pages,
                chunk: i,
                start,
                count,
            };
            used = (used + 1).min(budget);
            if used == budget && selected[last].pages == 15 {
                break;
            }
        }
        if used == 0 {
            break;
        }
        for choice in selected.iter().take(used) {
            if spare * step < floor {
                break;
            }
            let r = &mut *ranges.add(choice.chunk);
            let amount = park(
                r,
                bits.add(choice.chunk * stride),
                choice.start,
                step,
                runs,
                spare.min(choice.count),
            );
            budget -= 1;
            *allowance -= 1;
            if amount == 0 {
                continue;
            }
            changed = true;
            *parked_slots += amount as u32;
            r.seen -= amount as u32;
            r.parked += 1;
            spare -= amount;
        }
    }
    if sorted && !changed {
        return 1;
    }
    // Fill mostly occupied chunks before sparse ones. Do not move a live
    // object. Preserve address order within each group and avoid another
    // walk over the bitmap. Keep the previous fast exit for ordered lists.
    let mut out = ptr::null_mut::<u8>();
    let mut sparse = ptr::null_mut::<u8>();
    let mut tail = ptr::null_mut::<u8>();
    let mut remain = 0u32;
    for i in (0..n).rev() {
        let r = &*ranges.add(i);
        if r.empty != 0 || r.seen == 0 {
            continue;
        }
        remain += r.seen;
        let thin_chunk = r.parked != 0 || r.seen as usize * step * 2 >= r.end - r.start;
        let used_words = (((r.end - r.start) * reciprocal >> 32) + 63) >> 6;
        for j in (0..used_words).rev() {
            let mut mask = *bits.add(i * stride + j);
            if mask == 0 {
                continue;
            }
            // A 64-slot word covers 2-8 KiB for common Lua objects. Fill
            // small holes ahead of mostly free bands in the same slab.
            // No page-directory traffic on the allocation path.
            let low_density = thin_chunk || (step <= 128 && mask.count_ones() >= 48);
            let head = if low_density { &mut sparse } else { &mut out };
            while mask != 0 {
                let b = 63 - mask.leading_zeros() as usize;
                mask ^= 1u64 << b;
                let address = r.start + (j * 64 + b) * step;
                // Derive each pointer from its owning allocation.
                let slot = r.chunk.add(address - r.chunk as usize);
                if !low_density && head.is_null() {
                    tail = slot;
                }
                ptr::write(slot.cast::<*mut u8>(), *head);
                *head = slot;
            }
        }
    }
    if tail.is_null() {
        out = sparse;
    } else if !sparse.is_null() {
        ptr::write(tail.cast::<*mut u8>(), sparse);
    }
    *head = out;
    *free = remain;
    1
}

// In StarveJIT GC64 a collectable TValue has a signed tag in [-13,-5].
/// Scan a dense record without a type branch per scalar field. Preserve
/// nil retirement by returning a sentinel on major GC. Bit 63 cannot
/// be a legitimate slot, since these layouts contain at most 56 fields.
/// The caller applies ordinary marking in ascending slot order.
///
/// # Safety
/// values points to n initialized, contiguous GC64 values, n <= 56.
#[no_mangle]
pub unsafe extern "C" fn camp_record_bits(values: *const u64, n: u32, retire: u32) -> u64 {
    let mut mask = 0u64;
    let mut holes = _mm_setzero_si128();
    let mut i = 0;
    while i + 4 <= n {
        let p = values.add(i as usize);
        let lo = _mm_loadu_si128(p.cast());
        let hi = _mm_loadu_si128(p.add(2).cast());
        let pair = _mm_castps_si128(_mm_shuffle_ps::<0xdd>(
            _mm_castsi128_ps(lo),
            _mm_castsi128_ps(hi),
        ));
        let tags = _mm_srai_epi32::<15>(pair);
        let refs = _mm_and_si128(
            _mm_cmpgt_epi32(tags, _mm_set1_epi32(-14)),
            _mm_cmpgt_epi32(_mm_set1_epi32(-4), tags),
        );
        mask |= (_mm_movemask_ps(_mm_castsi128_ps(refs)) as u64) << i;
        holes = _mm_or_si128(holes, _mm_cmpeq_epi32(tags, _mm_set1_epi32(-1)));
        i += 4;
    }
    if retire != 0 && _mm_movemask_epi8(holes) != 0 {
        return u64::MAX;
    }
    while i < n {
        let v = *values.add(i as usize);
        if retire != 0 && v == u64::MAX {
            return u64::MAX;
        }
        let tag = (v as i64) >> 47;
        mask |= (u64::from((-13..=-5).contains(&tag))) << i;
        i += 1;
    }
    mask
}
