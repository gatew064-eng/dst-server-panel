#!/bin/sh
# Campfire 1.3 — foreground service, with data outside the release tree.
set -eu
here=$(CDPATH= cd -P -- "$(dirname -- "$0")" && pwd)
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) ;;
    *) echo '此包适用于 Ubuntu / Linux x86_64。' >&2; exit 1 ;;
esac
if [ "$(id -u)" = 0 ]; then
    echo '请使用拥有游戏目录权限的普通账号运行。' >&2
    exit 1
fi
# Package setup is explicitly requested at the terminal only. No HTTP
# request can ask for root privileges or run the system package manager.
if [ "${1:-}" = "--prepare" ]; then
    shift
    if ! command -v apt-get >/dev/null || ! command -v sudo >/dev/null; then
        echo '请由管理员先安装 ca-certificates curl libc6-i386 lib32gcc-s1 lib32stdc++6。' >&2
        exit 1
    fi
    sudo apt-get update
    sudo apt-get install -y ca-certificates curl libc6-i386 lib32gcc-s1 lib32stdc++6
fi
umask 077
data=${CAMPFIRE_DATA:-"${XDG_DATA_HOME:-$HOME/.local/share}/campfire-v1"}
game=${DST_DIR:-}
case "${1:-}" in
    ""|-*) ;;
    *) game=$1; shift;;
esac
if [ -n "$game" ]; then
    set -- --game "$game" "$@"
fi
exec "$here/bin/dst-console" --data "$data" "$@"
