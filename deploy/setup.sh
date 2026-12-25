#!/usr/bin/env bash
# Invoked from a checked Ubuntu release by install.sh, or manually after verification.
set -euo pipefail
umask 077
export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C
fail() { printf '营火安装失败 · %s\n' "$*" >&2; exit 1; }
[[ $EUID == 0 ]] || fail '请使用 sudo。'
[[ $(uname -sm) == "Linux x86_64" && -d /run/systemd/system ]] || fail '需要使用 systemd 的 Ubuntu x86-64 主机。'
src=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
root=/opt/campfire
conf=/etc/campfire
home=/var/lib/campfire
unit=/etc/systemd/system/campfire.service
cli=/usr/local/bin/campfire
host='' port='' cert='' key='' mirror=''
while (( $# )); do
    case "$1" in
        --host) host=${2:?缺少公网 IPv4 或域名}; shift 2 ;;
        --mirror) mirror=${2:?缺少镜像前缀}; shift 2 ;;
        --port) port=${2:?缺少端口}; shift 2 ;;
        --cert) cert=${2:?缺少证书路径}; shift 2 ;;
        --key) key=${2:?缺少私钥路径}; shift 2 ;;
        *) fail "未知参数 $1。支持 --host 地址 --port 端口 --cert 证书 --key 私钥 --mirror HTTPS前缀。" ;;
    esac
done
[[ ( -z $cert && -z $key ) || ( -f $cert && -f $key ) ]] || fail '请同时提供可读的证书与私钥文件。'
command -v flock >/dev/null || fail '请先用 apt 安装 util-linux。'
exec 9>/run/campfire-install.lock
flock -n 9 || fail '已有安装过程正在运行。'
(cd "$src" && sha256sum -c --status SHA256SUMS) || fail '发行包内部校验未通过。'
if [[ ! -f $conf/managed ]]; then
    for f in "$conf" "$root" "$unit" "$cli" "$home"; do
        [[ ! -e $f && ! -L $f ]] || fail "检测到已有路径 $f，请先检查并备份。"
    done
    if getent passwd campfire >/dev/null || getent group campfire >/dev/null; then
        fail '已有同名账号或用户组，未接管。'
    fi
fi
oldhost='' oldport=''
if [[ -s $conf/panel.env ]]; then
    oldhost=$(sed -n 's/^CAMPFIRE_HOST=//p' "$conf/panel.env")
    oldport=$(sed -n 's/^CAMPFIRE_PORT=//p' "$conf/panel.env")
fi
host=${host:-$oldhost}
port=${port:-${oldport:-17371}}
[[ $port =~ ^[1-9][0-9]{3,4}$ ]] && (( port >= 1024 && port <= 65535 )) || fail '端口范围为 1024 到 65535。'
valid_ip() {
    local octet
    [[ $1 =~ ^[0-9]{1,3}(\.[0-9]{1,3}){3}$ ]] || return 1
    for octet in ${1//./ }; do
        [[ $octet = 0 || $octet != 0* ]] && ((10#$octet <= 255)) || return 1
    done
    [[ $1 != 0.* && ${1%%.*} -lt 224 ]]
}
public_ip() {
    valid_ip "$1" || return 1
    case $1 in
        127.*|10.*|192.168.*|169.254.*|172.1[6-9].*|172.2[0-9].*|172.3[01].*) return 1 ;;
        100.*) local rest=${1#*.}; (( ${rest%%.*} < 64 || ${rest%%.*} > 127 )) || return 1 ;;
    esac
    return 0
}
valid_dns() {
    local label
    [[ ${#1} -le 253 && $1 =~ ^[a-z0-9.-]+$ && $1 =~ [a-z] && $1 != .* && $1 != *. && $1 != *..* ]] || return 1
    for label in ${1//./ }; do
        [[ ${#label} -le 63 && $label != -* && $label != *- ]] || return 1
    done
}
if [[ -z $host ]]; then
    # Only query public IP services when the selected route has a private address.
    local_ip=$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<NF;i++) if($i=="src"){print $(i+1);exit}}' || true)
    if public_ip "$local_ip"; then host=$local_ip; else
        for url in https://api.ipify.org https://ipv4.icanhazip.com; do
            ip=$(curl --disable -4fsS --proto '=https' --max-time 5 --max-filesize 128 "$url" 2>/dev/null || true)
            if public_ip "$ip"; then host=$ip; break; fi
        done
    fi
    [[ -n $host ]] || fail '未获得公网 IPv4，请在安装命令末尾将 bash 改为 bash -s -- --host 实际公网IP或域名。'
fi
host=${host,,}
if valid_ip "$host"; then
    san="IP:$host"; check=-checkip
elif valid_dns "$host"; then
    san="DNS:$host"; check=-checkhost
else
    fail '地址需要是 IPv4 或 ASCII 域名，请去掉协议、端口和路径。'
fi

# Validate HTTPS locally even on hosts without NAT hairpin routing.
healthy() {
    local result
    result=$(curl --disable --noproxy '*' --resolve "$host:$port:127.0.0.1" \
        --cacert "$conf/panel.crt" --max-time 3 -s -o /dev/null -w '%{http_code}' \
        "https://$host:$port/api/state" || true)
    [[ $result == 401 && -s $home/data/owner.key ]]
}
if systemctl is-active --quiet campfire.service; then
    if [[ $host == "$oldhost" && $port == "$oldport" && -z $cert ]] &&
        cmp -s "$src/bin/dst-console" "$root/current/bin/dst-console" && healthy; then
        echo '当前版本已经运行，原有房间、密钥和服务保持不变。'
        if [[ -n $mirror ]];then "$cli" mirror "$mirror";fi
        "$cli" address
        exit 0
    fi
    fail '现有面板正在运行。请先保存并停服，再运行 sudo campfire stop 后重新安装。'
fi
if (printf '' >/dev/tcp/127.0.0.1/"$port") 2>/dev/null; then
    fail "TCP $port 已被占用。可在安装命令末尾使用 bash -s -- --port 其他端口。"
fi
missing=()
command -v openssl >/dev/null || missing+=(openssl)
command -v setpriv >/dev/null || missing+=(util-linux)
command -v useradd >/dev/null || missing+=(passwd)
[[ -s /etc/ssl/certs/ca-certificates.crt ]] || missing+=(ca-certificates)
[[ -e /lib/ld-linux.so.2 ]] || missing+=(libc6-i386)
[[ -e /usr/lib32/libgcc_s.so.1 || -e /lib32/libgcc_s.so.1 ]] || missing+=(lib32gcc-s1)
[[ -e /usr/lib32/libstdc++.so.6 || -e /lib32/libstdc++.so.6 ]] || missing+=(lib32stdc++6)
if (( ${#missing[@]} )); then
    echo "安装所需系统组件：${missing[*]}"
    export DEBIAN_FRONTEND=noninteractive
    apt-get update
    apt-get install -y --no-install-recommends "${missing[@]}"
fi

tmp=$(mktemp -d /tmp/campfire-setup.XXXXXXXX)
trap 'rm -rf -- "$tmp"' EXIT
mode=external
if [[ -n $cert ]]; then
    cp -- "$cert" "$tmp/panel.crt"
    cp -- "$key" "$tmp/panel.key"
elif [[ $host == "$oldhost" && -f $conf/panel.crt && -f $conf/panel.key ]] &&
    openssl x509 -in "$conf/panel.crt" -noout -checkend 86400 >/dev/null; then
    cp "$conf"/panel.{crt,key} "$tmp/"
    if [[ -f $conf/self-signed ]]; then mode=self; fi
else
    if [[ -e $conf/panel.crt && ! -f $conf/self-signed ]]; then
        fail '请提供对应新地址的有效 --cert 和 --key，不会用自签名证书覆盖已有证书。'
    fi
    mode=self
    openssl req -x509 -newkey rsa:2048 -sha256 -nodes -days 365 \
        -subj '/CN=Campfire' -addext "subjectAltName=$san" \
        -addext 'basicConstraints=critical,CA:FALSE' -addext 'extendedKeyUsage=serverAuth' \
        -keyout "$tmp/panel.key" -out "$tmp/panel.crt" 2>"$tmp/openssl.log" || fail '生成本机证书失败。'
fi
openssl x509 -in "$tmp/panel.crt" -noout -checkend 0 >/dev/null || fail '证书错误或已到期。'
openssl x509 -in "$tmp/panel.crt" -noout "$check" "$host" | grep -q 'does match' || fail '证书未覆盖指定 IP 或域名。'
openssl x509 -in "$tmp/panel.crt" -pubkey -noout >"$tmp/pub.crt"
openssl pkey -in "$tmp/panel.key" -passin pass: -pubout >"$tmp/pub.key" || fail '请提供无口令的 PEM 私钥。'
cmp -s "$tmp/pub.crt" "$tmp/pub.key" || fail '证书与私钥不匹配。'

install -d -m 0755 "$root" "$root/releases" "$conf" /usr/local/bin
install -m 0644 /dev/null "$conf/managed"
if ! getent passwd campfire >/dev/null; then
    useradd --system --user-group --home-dir "$home" --no-create-home --shell /usr/sbin/nologin campfire
fi
[[ $(id -u campfire) != 0 && $(id -gn campfire) == campfire ]] || fail '服务账号异常。'
install -d -m 0700 -o campfire -g campfire "$home"
digest=$(sha256sum "$src/bin/dst-console" | cut -c1-16)
version=$(basename "$src")
version=${version#Campfire-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail '发行目录命名错误。'
release="$root/releases/$version-$digest"
install -d -m 0755 "$release" "$release/bin" "$release/licenses"
install -m 0755 "$src/bin/dst-console" "$release/bin/dst-console.new"
mv -fT "$release/bin/dst-console.new" "$release/bin/dst-console"
install -m 0644 "$src"/licenses/*.txt "$release/licenses/"
install -m 0644 "$src"/{LICENSE,THIRD_PARTY.md} "$release/"
ln -sfn "$release" "$root/current.new"
mv -Tf "$root/current.new" "$root/current"
install -m 0644 "$tmp/panel.crt" "$conf/panel.crt"
install -m 0640 -o root -g campfire "$tmp/panel.key" "$conf/panel.key"
if [[ $mode == self ]]; then touch "$conf/self-signed"; else rm -f -- "$conf/self-signed"; fi
printf 'CAMPFIRE_HOST=%s\nCAMPFIRE_PORT=%s\n' "$host" "$port" >"$tmp/panel.env"
install -m 0644 "$tmp/panel.env" "$conf/panel.env"
install -m 0755 "$src/deploy/campfire" "$cli"
if [[ -n $mirror ]];then "$cli" mirror "$mirror";fi
install -m 0644 "$src/deploy/campfire.service" "$unit"
systemctl daemon-reload
systemctl enable --now campfire.service
for ((i=0; i<30; i++)); do
    if systemctl is-active --quiet campfire.service && healthy; then
        echo
        echo '营火面板已启动 · 已启用开机自启'
        "$cli" address
        if [[ -t 1 && -z $oldhost ]]; then
            printf '首次登录密钥  '
            "$cli" key
        fi
        echo '请在云安全组和已启用的主机防火墙中允许上面的 TCP 端口。若使用 NAT，请核对公网地址与端口映射。'
        echo '关闭 SSH 后服务会继续运行。登录后在「更新中心」安装游戏专服。'
        exit 0
    fi
    sleep 0.5
done
fail '未通过本机 HTTPS 就绪检查。请运行 sudo campfire logs 查看日志。'
