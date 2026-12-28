#!/usr/bin/env bash
# Build an independent Linux VM and its matching local probe. Never write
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
    install -m 0755 "$work/libcamp_resources.so" "$out/"
    (cd -- "$out" && sha256sum libcamp_resources.so)
fi
install -m 0755 "$work/probe" "$work/libstarvejit.so" "$out/"
install -m 0644 "$here/workload.lua" "$here/mod-data.lua" "$out/"
(cd -- "$out" && sha256sum libstarvejit.so)
