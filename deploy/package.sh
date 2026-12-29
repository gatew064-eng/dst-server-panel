#!/usr/bin/env bash
# Assemble an Ubuntu release from a previously built x86_64 executable.
set -euo pipefail
export LC_ALL=C
cd -- "$(dirname -- "$0")/.."
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' console/Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && -x bin/dst-console ]]
[[ $(bin/dst-console --version) == "Campfire $version "* ]]
(( $(stat -c %s bin/dst-console) <= 32 * 1024 * 1024 )) || {
    echo '面板程序超出旧版更新器的 32 MiB 限制' >&2
    exit 1
}
dir="Campfire-$version"
file="$dir-Ubuntu-x86_64.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p out "$tmp/$dir"/{bin,deploy,docs,licenses}
install -m 0755 bin/dst-console "$tmp/$dir/bin/"
install -m 0755 start.sh "$tmp/$dir/"
install -m 0644 README.md LICENSE THIRD_PARTY.md "$tmp/$dir/"
install -m 0755 deploy/{campfire,setup.sh,network.sh} "$tmp/$dir/deploy/"
install -m 0644 deploy/campfire.service "$tmp/$dir/deploy/"
install -m 0644 licenses/*.txt "$tmp/$dir/licenses/"
install -m 0644 docs/*.{md,json,csv,png,webp} "$tmp/$dir/docs/"
(cd "$tmp/$dir" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum >SHA256SUMS)
(( $(find "$tmp/$dir" -type f -printf '%s\n' | awk '{s+=$1} END {printf "%d",s}') <= 56 * 1024 * 1024 )) || {
    echo '解压文件总量超出旧版更新器的 56 MiB 限制' >&2
    exit 1
}
tar -C "$tmp" --format=ustar --owner=0 --group=0 --numeric-owner --sort=name -czf "out/$file" "$dir"
(cd out && sha256sum "$file" >"$file.sha256")
sha=$(cut -c1-64 "out/$file.sha256")
bytes=$(stat -c %s "out/$file")
(( bytes <= 32 * 1024 * 1024 )) || {
    echo '运行包超出旧版更新器的 32 MiB 限制' >&2
    exit 1
}
sed -E -e "s/^# campfire-release-v1 .*/# campfire-release-v1 $version $bytes $sha/" -e "s/^(    local version=)'[^']+' sha='[[:xdigit:]]{64}' bytes='[[:digit:]]+'/\\1'$version' sha='$sha' bytes='$bytes'/" install.sh >out/install.sh
grep -Fq "sha='$sha' bytes='$bytes'" out/install.sh
grep -Fxq "# campfire-release-v1 $version $bytes $sha" out/install.sh
chmod 0755 out/install.sh
(cd out && sha256sum install.sh >install.sh.sha256)
printf '%s\n' "out/$file" "out/$file.sha256" "out/install.sh" "out/install.sh.sha256"
