#!/usr/bin/env bash
# Assemble an Ubuntu release from a previously built x86_64 executable.
set -euo pipefail
export LC_ALL=C
cd -- "$(dirname -- "$0")/.."
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' console/Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && -x bin/dst-console ]]
[[ $(bin/dst-console --version) == "Campfire $version "* ]]
grep -Fq "/$version-" deploy/setup.sh || {
    echo '请核对 deploy/setup.sh 与 Cargo.toml 的版本。' >&2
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
install -m 0755 deploy/{campfire,setup.sh} "$tmp/$dir/deploy/"
install -m 0644 deploy/campfire.service "$tmp/$dir/deploy/"
install -m 0644 licenses/*.txt "$tmp/$dir/licenses/"
install -m 0644 docs/*.{md,json,png} "$tmp/$dir/docs/"
(cd "$tmp/$dir" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum >SHA256SUMS)
tar -C "$tmp" --owner=0 --group=0 --numeric-owner --sort=name -czf "out/$file" "$dir"
(cd out && sha256sum "$file" >"$file.sha256")
sha=$(cut -c1-64 "out/$file.sha256")
sed -E "s/^(    local version=)'[^']+' sha='[[:xdigit:]]{64}'/\\1'$version' sha='$sha'/" install.sh >out/install.sh
grep -Fq "sha='$sha'" out/install.sh
chmod 0755 out/install.sh
(cd out && sha256sum install.sh >install.sh.sha256)
printf '%s\n' "out/$file" "out/$file.sha256" "out/install.sh" "out/install.sh.sha256"
