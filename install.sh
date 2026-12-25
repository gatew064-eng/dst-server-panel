#!/usr/bin/env bash
# Campfire for Ubuntu x86_64. SHA-256 is pinned to this exact tagged release.
# The last line starts the installer. An interrupted download cannot run a partial function.
set -euo pipefail
install_campfire() (
    set -euo pipefail
    export PATH=/usr/sbin:/usr/bin:/sbin:/bin
    umask 077
    local version='1.3.0' sha='64af31e18e82d152851e3e44f108ad54e918d415a7af75ec20ddcdddee8c73fa'
    local repo='gatew064-eng/dst-server-panel'
    local file="Campfire-$version-Ubuntu-x86_64.tar.gz"
    local url="https://github.com/$repo/releases/download/v$version/$file"
    if [[ $(uname -sm) != "Linux x86_64" || ! -e /etc/os-release ]]; then
        echo '需要 Ubuntu x86-64 云服务器。' >&2
        exit 1
    fi
    if [[ ! -d /run/systemd/system ]] || ! command -v systemctl >/dev/null; then
        echo '需要已启动 systemd 的 Ubuntu 主机。普通 Docker 容器不支持此安装方式。' >&2
        exit 1
    fi
    for cmd in curl tar gzip sha256sum; do
        command -v "$cmd" >/dev/null || { echo "缺少 $cmd，请先用 apt 安装。" >&2; exit 1; }
    done
    local tmp
    tmp=$(mktemp -d /tmp/campfire.XXXXXXXX)
    trap 'rm -rf -- "$tmp"' EXIT
    echo "营火 Campfire $version · 下载 Ubuntu x86-64 程序"
    if [[ ${1:-} == --archive ]]; then
        cp -- "${2:?缺少本地安装包路径}" "$tmp/$file"
        shift 2
    else
        curl --disable --fail --silent --show-error --location --retry 2 \
             --proto '=https' --proto-redir '=https' --connect-timeout 12 --max-time 180 \
             --output "$tmp/$file" "$url"
    fi
    (cd "$tmp" && printf '%s  %s\n' "$sha" "$file" | sha256sum --check --status) || {
        echo '安装包 SHA-256 错误，未解压或更改现有服务。' >&2
        exit 1
    }
    echo '安装包校验通过'
    tar -xzf "$tmp/$file" --no-same-owner -C "$tmp"
    bash "$tmp/Campfire-$version/deploy/setup.sh" "$@"
)
campfire_bootstrap() {
    if (( EUID == 0 )); then
        install_campfire "$@"
    else
        command -v sudo >/dev/null || { echo '请用 root 或具有 sudo 权限的用户安装。' >&2; return 1; }
        # sudo prompts on the controlling terminal, never via the download stream.
        { declare -f install_campfire; printf '%s\n' 'install_campfire "$@"'; } | sudo bash -s -- "$@"
    fi
}
campfire_bootstrap "$@"
