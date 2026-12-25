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
host='' port='' cert='' key='' mirror='' upgrade=0
while (( $# )); do
    case "$1" in
        --upgrade) upgrade=1; shift ;;
        --host) host=${2:?缺少公网 IPv4 或域名}; shift 2 ;;
        --mirror) mirror=${2:?缺少镜像前缀}; shift 2 ;;
        --port) port=${2:?缺少端口}; shift 2 ;;
        --cert) cert=${2:?缺少证书路径}; shift 2 ;;
        --key) key=${2:?缺少私钥路径}; shift 2 ;;
        *) fail "未知参数 $1。支持 --host 地址 --port 端口 --cert 证书 --key 私钥 --mirror HTTPS前缀 --upgrade。" ;;
    esac
done
[[ ( -z $cert && -z $key ) || ( -f $cert && -f $key ) ]] || fail '请同时提供可读的证书与私钥文件。'
command -v flock >/dev/null || fail '请先用 apt 安装 util-linux。'
exec 9>/run/campfire-install.lock
flock -n 9 || fail '已有安装过程正在运行。'
(cd "$src" && sha256sum -c --status SHA256SUMS) || fail '发行包内部校验未通过。'
if ((upgrade)) && [[ ! -f $conf/managed ]];then fail '未检测到已托管面板。首次安装请移除 --upgrade。';fi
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
if ((upgrade)) && [[ -n $host || -n $port || -n $cert ]];then fail '--upgrade 沿用原配置。更换地址、证书或端口请单独操作。';fi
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
    result=$(curl --disable --noproxy '*' --connect-to "$host:$port:127.0.0.1:$port" \
        --cacert "$conf/panel.crt" --max-time 3 -s -o /dev/null -w '%{http_code}' \
        "https://$host:$port/api/state" || true)
    [[ $result == 401 && -s $home/data/owner.key ]]
}
install_tools() {
    install -d -m 0755 /usr/local/lib/campfire
    install -m 0755 "$src/deploy/network.sh" /usr/local/lib/campfire/network.sh
    install -m 0755 "$src/deploy/campfire" "$cli"
    if [[ -n $mirror ]];then "$cli" mirror "$mirror";fi
}
# A web upgrade leaves the root-owned CLI untouched. Refresh it in place
# when the running program is byte-identical, even if the base slot is old.
live=0
if systemctl is-active --quiet campfire.service; then
    pid=$(systemctl show -p MainPID --value campfire.service)
    if [[ $host == "$oldhost" && $port == "$oldport" && -z $cert && $pid =~ ^[1-9][0-9]*$ ]] &&
        cmp -s "$src/bin/dst-console" "/proc/$pid/exe" &&
        { (( ! upgrade )) || cmp -s "$src/deploy/campfire.service" "$unit"; } && healthy; then
        install_tools
        systemctl enable campfire.service
        echo '当前版本已运行，已刷新管理工具并启用自启，保留所有运行中的房间。'
        "$cli" address
        exit 0
    fi
    ((upgrade)) || fail '现有面板正在运行，请先保存并停止房间，使用 --upgrade 升级。'
    live=1
fi
if (( ! live )) && (printf '' >/dev/tcp/127.0.0.1/"$port") 2>/dev/null; then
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
# Stop a running service only after validating the downloaded files. Never
# take an administrator key from argv or send it over an external connection.
if ((live)); then
    key_value=$("$cli" key) || fail '无法读取原有管理密钥，未停止服务。'
    info=$(printf 'X-Camp-Key: %s\n' "$key_value" | curl --disable --noproxy '*' --fail --silent --max-time 6 \
        --connect-to "$host:$port:127.0.0.1:$port" --cacert "$conf/panel.crt" \
        --header @- "https://$host:$port/api/state") || fail '不能确认旧版状态，未停止服务。'
    unset key_value
    [[ $info == *'"active":[]'* && $info == *'"busy":false'* && $info != *'"busy":true'* ]] \
        || fail '请先保存并停止全部房间，等待下载结束或取消安装后再升级。'
    unset info
    [[ $pid == "$(systemctl show -p MainPID --value campfire.service)" ]] || fail '管理服务已变化，请稍后重试。'
    systemctl stop campfire.service
fi
ln -sfn "$release" "$root/current.new"
mv -Tf "$root/current.new" "$root/current"
install -m 0644 "$tmp/panel.crt" "$conf/panel.crt"
install -m 0640 -o root -g campfire "$tmp/panel.key" "$conf/panel.key"
if [[ $mode == self ]]; then touch "$conf/self-signed"; else rm -f -- "$conf/self-signed"; fi
printf 'CAMPFIRE_HOST=%s\nCAMPFIRE_PORT=%s\n' "$host" "$port" >"$tmp/panel.env"
install -m 0644 "$tmp/panel.env" "$conf/panel.env"
install_tools
if [[ -n $cert || $oldhost != "$host" ]];then rm -f -- "$conf/acme-lineage";fi
install -m 0644 "$src/deploy/campfire.service" "$unit"
systemctl daemon-reload
systemctl reset-failed campfire.service 2>/dev/null || true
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
        echo '关闭 SSH 或 Workbench 后无需保持登录。异常时可执行 sudo campfire doctor。'
        echo '登录后在「更新中心」安装或继续下载游戏专服。'
        exit 0
    fi
    sleep 0.5
done
fail '未通过本机 HTTPS 就绪检查。请运行 sudo campfire logs 查看日志。'
