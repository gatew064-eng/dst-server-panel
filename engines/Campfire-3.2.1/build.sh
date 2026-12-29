#!/usr/bin/env bash
# Build the Linux runtime, paired loader, native resource library and probe. Never write
# into an engine install, a game directory or a running panel.
set -euo pipefail
export LC_ALL=C STARVEJIT_REPORTS=0
here=$(cd -- "$(dirname -- "$0")" && pwd)
[[ $(uname -sm) = 'Linux x86_64' ]] || { echo 'Linux x86-64 required' >&2; exit 1; }
mode=${1:-campfire}
case $mode in
    campfire|baseline) engine=$here ;;
    *) echo 'usage: build.sh [campfire|baseline] [new-output-dir]' >&2; exit 2 ;;
esac
if [[ $mode = campfire ]]; then DENSE_INDEX=${DENSE_INDEX:-1}; else DENSE_INDEX=${DENSE_INDEX:-0}; fi
case $DENSE_INDEX in 0|1) ;; *) echo 'DENSE_INDEX must be 0 or 1' >&2; exit 2 ;; esac
if [[ ${CHECK_DENSE:-0} = 1 && ${DENSE_INDEX:-0} != 1 ]]; then
    echo 'CHECK_DENSE=1 requires DENSE_INDEX=1' >&2
    exit 2
fi
if [[ ${DENSE_INDEX:-0} = 1 && $mode != campfire ]]; then
    echo 'DENSE_INDEX=1 is available in campfire mode only' >&2
    exit 2
fi
out=${2:-"$PWD/out-$mode"}
[[ ! -e $out && ! -L $out ]] || { echo 'choose a new output directory' >&2; exit 2; }
work=$(mktemp -d /tmp/campfire-build-XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
base=b238f7c615f1eea7d01355f233d0e7856ce90f18
git -c advice.detachedHead=false clone -q --depth 1 --branch v1.2.12 \
    https://github.com/f1sherb0y/StarveJIT.git "$work/src"
[[ $(git -C "$work/src" rev-parse HEAD) = "$base" ]]
libs=-lgcc_s
if [[ $mode != baseline ]]; then
    git -C "$work/src" apply --check "$engine/engine.patch"
    git -C "$work/src" apply "$engine/engine.patch"
    rustc --edition 2021 --crate-type=lib --crate-name camp_kernel --emit=obj \
        -C relocation-model=pic -C opt-level=3 -C panic=abort -C overflow-checks=no \
        "$engine/kernel.rs" -o "$work/kernel.o"
    libs="$work/kernel.o $libs"
fi
vm=$work/src/vm/src
make -C "$vm" -j"${JOBS:-2}" BUILDMODE=dynamic TARGET_SONAME=libstarvejit.so \
    XCFLAGS="-DSTARVEJIT=1 -fno-strict-aliasing" TARGET_SHLDFLAGS="-Wl,--no-undefined" \
    TARGET_LIBS="$libs -lpthread -ldl" libluajit.so
cp "$vm/libluajit.so" "$work/libstarvejit.so"
cc -O2 -DSTARVEJIT=1 -I"$vm" "$here/probe.c" -L"$work" \
    -Wl,-rpath,'$ORIGIN' -lstarvejit -lm -ldl -o "$work/probe"
if [[ $mode = campfire ]]; then
    # Each compatibility profile is rebuilt from its original sources.
    # Keep the checked VM and its paired spatial kernels together.
    dense_c=()
    dense_rs=()
    if [[ ${DENSE_INDEX:-0} = 1 ]]; then
        dense_c=(-DCAMP_RUST_DENSE=1)
        dense_rs=(--cfg camp_dense_index)
        echo "Grouped index for dense selections, direct small-list kernel." >&2
    fi
    rust_flags=(--edition 2021 --crate-type=lib --crate-name camp_scene --emit=obj
                -C relocation-model=pic -C opt-level=3 -C panic=abort -C overflow-checks=no)
    rustc "${rust_flags[@]}" "${dense_rs[@]}" "$engine/spatial.rs" -o "$work/spatial.o"
    if [[ ${CHECK_QUERY:-0} = 1 || ${CHECK_DENSE:-0} = 1 || ${CHECK_SHORT:-0} = 1 ]]; then
        # Only the upstream synthetic entity fixture is needed, no game.
        common=(-O3 -ffunction-sections -fdata-sections -fno-strict-aliasing
                -ffp-contract=off -DSTARVEJIT=1 -DSTARVEJIT_OPT_UNIT_TEST=1
                "-I$work/src" "-I$vm" "-I$work/src/dst" "-I$work/src/dst/opt"
                "-I$work/src/dst/inject" "-I$work/src/dst/plugins"
                "-I$work/src/dst/telemetry" "-I$work/src/dst/oracle" "$work/src/dst/opt/sj_dst_opt_linux.c"
                -Wl,--gc-sections -Wl,-rpath,'$ORIGIN' "-L$work")
        libs=(-lstarvejit -lm -ldl -lpthread)
    fi
    # Optional, local only. No game assets, server or network session are started.
    if [[ ${CHECK_SHORT:-0} = 1 ]]; then
        cc -DCAMP_RUST_QUERY=1 "${dense_c[@]}" "${common[@]}" "$here/checks/range.c" \
            "$work/spatial.o" "${libs[@]}" -o "$work/range-check"
        cc -O3 -fno-strict-aliasing -ffp-contract=off -DSTARVEJIT=1 -I"$vm" \
            "$here/checks/short.c" -L"$work" -Wl,-rpath,'$ORIGIN' \
            "${libs[@]}" -o "$work/short-check"
        "$work/range-check"
        if [[ -n ${CAMPFIRE_SCRIPT_DIR:-} ]]; then
            "$work/short-check" "$here/checks/ai.lua"
        fi
        "$work/short-check" "$here/checks/gc.lua"
        "$work/short-check" "$here/checks/cursor.lua"
        "$work/short-check" "$here/checks/records.lua"
    fi
    if [[ ${CHECK_QUERY:-0} = 1 ]]; then
        cc "${common[@]}" "$here/query-bench.c" "${libs[@]}" -o "$work/query-reference"
        cc -DCAMP_RUST_QUERY=1 "${dense_c[@]}" "${common[@]}" "$here/query-bench.c" \
            "$work/spatial.o" "${libs[@]}" -o "$work/query-rust"
        (cd "$work" && ./query-reference && ./query-rust && ./query-rust && ./query-reference)
    fi
    if [[ ${CHECK_DENSE:-0} = 1 ]]; then
        rustc "${rust_flags[@]}" "$engine/spatial.rs" -o "$work/control.o"
        cc -DCAMP_RUST_QUERY=1 "${common[@]}" "$here/dense-check.c" \
            "$work/control.o" "${libs[@]}" -o "$work/small"
        cc -DCAMP_RUST_QUERY=1 "${dense_c[@]}" "${common[@]}" "$here/dense-check.c" \
            "$work/spatial.o" "${libs[@]}" -o "$work/grouped"
        cc -DCAMP_RUST_QUERY=1 "${dense_c[@]}" "${common[@]}" "$here/motion-check.c" \
            "$work/spatial.o" "${libs[@]}" -o "$work/motion-check"
        "$work/motion-check"
        for kind in small grouped; do
            echo "$kind"
            "$work/$kind" | tee "$work/$kind.report"
            awk '/^GROUP / {print $2, $3, $5}' "$work/$kind.report" >"$work/$kind.ck"
            [[ $(wc -l <"$work/$kind.ck") -eq 6 ]]
        done
        cmp "$work/small.ck" "$work/grouped.ck"
    fi
    loader="$work/src/build/dst/linux/libstarvejit_dst.so"
    make -C "$work/src/dst" -j"${JOBS:-2}" \
        CFLAGS="-O3 -fPIC -fno-strict-aliasing -ffp-contract=off -DSTARVEJIT=1 -DCAMP_RUST_QUERY=1 ${dense_c[*]} -I$vm" \
        LDFLAGS="-shared -Wl,--no-undefined -Wl,-rpath,'\$\$ORIGIN' $work/spatial.o -L$work -lstarvejit -ldl -lm -lpthread" \
        "$loader"
    cp "$loader" "$work/libstarvejit_dst.so"
    rustc --edition 2021 --crate-type staticlib --crate-name camp_native \
        -C relocation-model=pic -C opt-level=3 -C panic=abort -C codegen-units=1 \
        -C overflow-checks=no "$engine/native/lib.rs" -o "$work/native.a"
    cc -shared -fPIC -s -Wl,-soname,libcamp_resources.so -Wl,--no-undefined \
        -Wl,-z,now -Wl,--gc-sections -Wl,--version-script="$engine/native/exports.map" \
        -Wl,-u,camp_resources_ready -o "$work/libcamp_resources.so" \
        "$work/native.a" -ldl -lpthread
fi
mkdir -- "$out"
if [[ $mode = campfire ]]; then
    install -m 0755 "$work/libstarvejit_dst.so" "$work/libcamp_resources.so" "$out/"
    (cd -- "$out" && sha256sum libstarvejit_dst.so libcamp_resources.so)
fi
install -m 0755 "$work/probe" "$work/libstarvejit.so" "$out/"
install -m 0644 "$here/workload.lua" "$here/mod-data.lua" "$out/"
(cd -- "$out" && sha256sum libstarvejit.so)
