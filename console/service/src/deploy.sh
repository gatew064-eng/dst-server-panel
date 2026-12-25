#!/bin/bash
# Executed over the user's interactive SSH connection. No plaintext passwords
# or operator keys are passed on the command line or sent through the HTTP server.
set -euo pipefail
umask 077
mode=$1
token=$2
digest=$3
version=$4
address=$5
[[ "$token" =~ ^[0-9a-f]{24}$ && "$digest" =~ ^[0-9a-f]{64}$ && "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 2
upload="$HOME/.campfire-$token.tar.gz"
cleanup() {
    if [[ "$mode" != open && -f "$upload" && ! -L "$upload" ]]; then rm -f -- "$upload"; fi
}
trap cleanup EXIT
fail() { printf '营火 · %s\n' "$*" >&2; exit 1; }
[[ $(uname -sm) == "Linux x86_64" ]] || fail '需要 Ubuntu x86-64 主机。'
(( UID != 0 )) || fail '请使用普通 SSH 账号，首次准备依赖时按提示使用 sudo。'
data="${CAMPFIRE_DATA:-${XDG_DATA_HOME:-$HOME/.local/share}/campfire-v1}"
base="$HOME/.local/opt/campfire"
dest="$base/$version-${digest:0:16}"
export CAMPFIRE_DATA="$data"
[[ "$data" != *" "* && "$data" != *:* ]] || fail '数据路径不能含空格或冒号。'
if ! command -v curl >/dev/null || [[ ! -e /lib/ld-linux.so.2 || ! -e /etc/ssl/certs/ca-certificates.crt ]] ||
   [[ ! -f /lib32/libgcc_s.so.1 && ! -f /usr/lib32/libgcc_s.so.1 && ! -f /lib/i386-linux-gnu/libgcc_s.so.1 ]]; then
    [[ "$mode" != open ]] || fail '运行库未就绪，请去掉 --open-only 后重试。'
    printf '准备 curl、系统证书和 SteamCMD 的 32 位运行库。\n'
    command -v sudo >/dev/null && command -v apt-get >/dev/null || fail '缺少 sudo 或 apt-get，请先按部署说明准备依赖。'
    sudo apt-get update
    sudo apt-get install -y ca-certificates curl libc6-i386 lib32gcc-s1 lib32stdc++6
fi
identify() {
    curl -q -fsS --noproxy '*' --max-time 2 http://127.0.0.1:17370/identity 2>/dev/null || true
}
online=$(identify)
if [[ -n "$online" ]]; then
    [[ -f "$data/instance.id" && "$online" == "$(cat "$data/instance.id")" ]] || fail '远端端口 17370 正被其他服务使用。'
    printf '当前管理台已在运行，直接连接。升级请先正常退出旧管理台。\n'
else
    mkdir -p -- "$base" "$data"
    if [[ ! -d "$dest" ]];then
        [[ "$mode" != open ]] || fail '远端没有当前版本，请去掉 --open-only 后首次部署。'
        if [[ "$mode" == url ]]; then
            [[ "$address" == https://* && ! -e "$upload" && ! -L "$upload" ]] || fail '下载参数不合法。'
            printf '正在通过 HTTPS 下载 Ubuntu 运行包…\n'
            curl -q --proto '=https' --proto-redir '=https' -fsSL --max-time 150 --max-filesize 33554432 -o "$upload" -- "$address"
        fi
        [[ -f "$upload" && ! -L "$upload" ]] || fail '没有找到上传包。'
        [[ $(sha256sum < "$upload" | cut -d' ' -f1) == "$digest" ]] || fail 'SHA-256 不匹配，已拒绝安装。'
        dir=$(mktemp -d "$base/.incoming.XXXXXXXX")
        tar --no-same-owner -xzf "$upload" -C "$dir"
        (cd "$dir/Campfire-$version" && sha256sum --status -c SHA256SUMS) || fail '运行包内文件校验失败。'
        mv -T -- "$dir/Campfire-$version" "$dest"
        rmdir -- "$dir"
    fi
    [[ -x "$dest/bin/dst-console" && -x "$dest/start.sh" && ! -L "$dest" ]] || fail '远端安装目录不完整。'
    (cd "$dest" && sha256sum --status -c SHA256SUMS) || fail '已安装版本校验不通过，请核对版本文件。'
    echo "启动 Campfire $version…"
    cd "$dest"
    nohup setsid ./start.sh --no-open </dev/null >>"$data/launcher.log" 2>&1 &
    for i in {1..60};do
        online=$(identify)
        [[ -n "$online" ]] && break
        sleep 0.25
    done
    [[ -n "$online" && -f "$data/instance.id" && "$online" == "$(cat "$data/instance.id")" ]] || fail "启动失败，请查看 $data/launcher.log"
fi
cleanup
trap - EXIT
printf '面板已就绪。保持当前窗口打开，断开隧道不会主动停止房间。\n'
printf '首次登录可输入 k 回车，在此终端查看所有者密钥。请勿分享。输入 q 断开。\n'
while IFS= read -r op; do
    case "$op" in
      k) cat -- "$data/owner.key"; printf '\n' ;;
      q) break ;;
    esac
done
