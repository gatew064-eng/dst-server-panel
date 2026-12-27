#!/usr/bin/env bash
# Campfire for Ubuntu x86_64. SHA-256 is pinned to this exact tagged release.
# campfire-release-v1 2.5.0 10427042 ea3a53db3bd0e986f71e278e403ba2d8b6c2a1f95c8822e49448529109fe1939
# The last line starts the installer. An interrupted download cannot run a partial function.
set -euo pipefail
install_campfire() (
    set -euo pipefail
    export PATH=/usr/sbin:/usr/bin:/sbin:/bin
    umask 077
    local version='2.5.0' sha='ea3a53db3bd0e986f71e278e403ba2d8b6c2a1f95c8822e49448529109fe1939' bytes='10427042'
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
    for cmd in curl tar gzip sha256sum stat; do
        command -v "$cmd" >/dev/null || { echo "缺少 $cmd，请先用 apt 安装。" >&2; exit 1; }
    done
    local tmp
    tmp=$(mktemp -d /tmp/campfire.XXXXXXXX)
    trap 'rm -rf -- "$tmp"' EXIT
    echo "营火 Campfire $version · 下载 Ubuntu x86-64 程序"
    local mirror=auto archive='' option='' prefix='' source='' pass=0
    local -a forwarded=() routes=()
    if [[ -s /etc/campfire/mirror ]]; then mirror=$(cat /etc/campfire/mirror); fi
    while (( $# )); do
        case "$1" in
            --mirror) mirror=${2:?缺少镜像前缀}; option=1; shift 2 ;;
            --upgrade) forwarded+=(--upgrade);shift ;;
            --archive) archive=${2:?缺少本地安装包路径}; shift 2 ;;
            --host|--port|--cert|--key) forwarded+=("$1" "${2:?缺少参数}"); shift 2 ;;
            *) echo "未知安装参数 $1" >&2; exit 2 ;;
        esac
    done
    mirror=${mirror%/}
    if [[ $mirror != auto && $mirror != direct ]]; then
        local re='^https://[a-zA-Z0-9][a-zA-Z0-9.-]*(:[0-9]{1,5})?(/[a-zA-Z0-9.~_-]+)*$'
        [[ $mirror =~ $re && $mirror != *..* && ${#mirror} -le 250 ]] || {
            echo '镜像请填写 auto、direct 或 HTTPS 前缀，不包含账号、查询参数和下载文件名。' >&2
            return 2
        }
    fi
    if [[ $option == 1 ]]; then forwarded+=(--mirror "$mirror"); fi
    if [[ -n $archive ]]; then
        cp -- "$archive" "$tmp/$file"
    else
        if [[ $mirror == https://* ]]; then routes+=("$mirror"); fi
        routes+=(direct)
        if [[ $mirror != direct ]]; then
            for prefix in https://gh-proxy.com https://ghproxy.net; do
                if [[ $prefix != "$mirror" ]]; then routes+=("$prefix"); fi
            done
        fi
        for prefix in "${routes[@]}"; do
            if [[ $prefix == direct ]]; then source=$url;echo '下载线路 · GitHub'
            else source="$prefix/$url";echo "下载线路 · $prefix";fi
            if curl --disable --fail --silent --show-error --location --max-redirs 5 \
                --proto '=https' --proto-redir '=https' --connect-timeout 8 --max-time 160 \
                --speed-limit 512 --speed-time 16 --max-filesize "$bytes" --output "$tmp/$file" -- "$source" &&
               (cd "$tmp" && [[ $(stat -c %s "$file") == "$bytes" ]] && printf '%s  %s\n' "$sha" "$file" | sha256sum --check --status); then
                pass=1;break
            fi
            echo '此线路不可用或内容校验未通过，丢弃本次下载。' >&2
            rm -f -- "$tmp/$file"
        done
        if (( ! pass )); then
            echo '所有可用线路均失败。请检查网络，或用 --mirror 指定自己的 HTTPS 下载前缀。' >&2;exit 1
        fi
    fi
    (cd "$tmp" && [[ $(stat -c %s "$file") == "$bytes" ]] && printf '%s  %s\n' "$sha" "$file" | sha256sum --check --status) || {
        echo '安装包大小或 SHA-256 错误，未解压或更改现有服务。' >&2
        exit 1
    }
    echo '安装包校验通过'
    tar -xzf "$tmp/$file" --no-same-owner -C "$tmp"
    bash "$tmp/Campfire-$version/deploy/setup.sh" "${forwarded[@]}"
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
