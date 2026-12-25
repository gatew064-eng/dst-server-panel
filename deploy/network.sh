#!/usr/bin/env bash
# Root-only host operations. Nothing in this file is exposed through the HTTP API.
set -euo pipefail
umask 077
export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C
conf=/etc/campfire
unit=campfire.service
fail() { printf '营火 · %s\n' "$*" >&2; exit 1; }
[[ $EUID == 0 && -f $conf/managed ]] || fail '请在已托管的服务器上使用 sudo campfire。'
host=$(sed -n 's/^CAMPFIRE_HOST=//p' "$conf/panel.env")
port=$(sed -n 's/^CAMPFIRE_PORT=//p' "$conf/panel.env")
[[ $host =~ ^[A-Za-z0-9][A-Za-z0-9.-]*$ && $port =~ ^[1-9][0-9]{3,4}$ ]] || fail '面板地址配置异常。'
ip=0
if [[ $host =~ ^([0-9]+\.){3}[0-9]+$ ]]; then ip=1; fi
name=campfire-$(printf '%s' "$host" | sha256sum |cut -c1-16)
lineage=/etc/letsencrypt/live/$name
probe() {
    # A 401 on this owner-only API proves that TLS, Host and the access gate
    # are running. Never read, export or print an administrator key here.
    local code
    code=$(curl --disable --noproxy '*' -sS --proto '=https' --max-time 4 \
        --connect-to "$host:$port:127.0.0.1:$port" --cacert "$conf/panel.crt" \
        -o /dev/null -w '%{http_code}' "https://$host:$port/api/state") || return 1
    [[ $code == 401 ]]
}
doctor() {
    local state enabled pid uptime last active_since count fp listen
    state=$(systemctl is-active "$unit" || true)
    enabled=$(systemctl is-enabled "$unit" || true)
    pid=$(systemctl show -p MainPID --value "$unit")
    count=$(systemctl show -p NRestarts --value "$unit")
    active_since=$(systemctl show -p ActiveEnterTimestamp --value "$unit")
    uptime=$(uptime -s 2>/dev/null || awk '{print int($1) " s ago"}' /proc/uptime)
    printf '公网入口      https://%s:%s/\n主机启动      %s\n后台服务      %s · %s · PID %s\n服务启动      %s\n自动重启      %s 次\n' \
        "$host" "$port" "$uptime" "$state" "$enabled" "$pid" "$active_since" "$count"
    if [[ -s $conf/panel.crt ]]; then
        openssl x509 -in "$conf/panel.crt" -noout -issuer -enddate -fingerprint -sha256 || true
        if ! openssl x509 -in "$conf/panel.crt" -noout -checkend 0 >/dev/null; then
            echo '证书已到期或损坏，请更新证书。'
        elif [[ -e $conf/self-signed ]]; then
            echo '当前是自签名证书。需要公网信任时可运行 sudo campfire https。'
        elif [[ -e $conf/acme-lineage ]]; then
            renewal_status
        fi
    fi
    if [[ $enabled != enabled || $state != active ]]; then
        echo '后台服务未启用或未运行。需要常驻时请执行 sudo campfire repair。'
    fi
    if command -v ss >/dev/null; then
        listen=$(ss -H -ltn "sport = :$port" 2>/dev/null |awk '{print $4}'|head -4 || true)
        printf '端口监听      %s\n' "${listen:-未监听}"
    fi
    if command -v ufw >/dev/null; then
        local rules
        rules=$(ufw status 2>/dev/null |awk -v p="$port" 'NR==1 || index($0,p"/tcp") || $1==p' |head -8 || true)
        if [[ -n $rules ]];then printf 'UFW           %s\n' "$rules";fi
    fi
    if probe; then
        echo '本机 HTTPS 正常，受保护接口返回 401。此检查不经过公网。'
        printf '若外网仍超时，请核对 ECS 公网 IP 和安全组入方向 TCP %s，来源填管理电脑的公网 IP/32。检查主机防火墙和云防火墙。\n' "$port"
        echo '请在断开远程终端前后各运行一次，对比主机启动时间、服务启动时间和 PID。'
    else
        echo '本机 HTTPS 未通过，请先运行 sudo campfire logs 检查服务与证书。'
        return 1
    fi
}
repair() {
    # No restart of an active panel, no change to firewall rules or saved rooms.
    systemctl daemon-reload
    systemctl enable "$unit"
    if ! systemctl is-active --quiet "$unit"; then
        systemctl reset-failed "$unit" 2>/dev/null || true
        systemctl start "$unit"
    fi
    for n in {1..12};do
        if probe 2>/dev/null;then break;fi
        sleep 0.5
    done
    doctor
}
renewal_status() {
    local timer
    for timer in snap.certbot.renew.timer certbot.timer;do
        if systemctl is-active --quiet "$timer";then
            printf '续期服务      %s 已运行，请保持公网 TCP 80 可用。\n' "$timer"
            return
        fi
    done
    echo '未检测到运行中的 Certbot 续期定时器，请核对现有续期配置。IP 证书有效期约 6 天。' >&2
}
check_reload() {
    local pid
    systemctl is-active --quiet "$unit" || return 0
    pid=$(systemctl show -p MainPID --value "$unit")
    [[ $pid =~ ^[1-9][0-9]*$ ]] && grep -Eq '^SigCgt:[[:space:]]+[[:xdigit:]]*[13579bBdDfF]$' "/proc/$pid/status" \
        || fail '当前面板不能热加载。请先升级并启动营火 v1.4.2 或更高版本。'
}
activate_pair() {
    local src=$1 key=$2 dir check expected actual ok=0 n
    [[ -s $src && -s $key ]] || fail '找不到证书链或私钥。'
    exec 9>/run/campfire-install.lock
    flock -w 8 9 || fail '已有安装或证书部署任务。'
    [[ $(sed -n 's/^CAMPFIRE_HOST=//p' "$conf/panel.env") == "$host" ]] || fail '配置发生变化，请重试。'
    check_reload
    dir=$(mktemp -d "$conf/.tls.XXXXXXXX")
    trap 'rm -rf -- "$tls_tmp"' EXIT
    tls_tmp=$dir
    # Only publish the certificate chain and a matching unencrypted key.
    check=-verify_hostname
    if ((ip));then check=-verify_ip;fi
    install -m 0644 "$src" "$dir/cert"
    if grep -q 'PRIVATE KEY' "$dir/cert";then fail '证书链中不应包含任何私钥。';fi
    openssl verify -purpose sslserver -CAfile /etc/ssl/certs/ca-certificates.crt \
        -untrusted "$dir/cert" "$check" "$host" "$dir/cert" >/dev/null || fail '证书链、有效期或访问地址不匹配。'
    openssl pkey -in "$key" -passin pass: -out "$dir/key" 2>/dev/null || fail '请提供无口令的 PEM 私钥。'
    openssl x509 -in "$dir/cert" -pubkey -noout >"$dir/cert.pub"
    openssl pkey -in "$dir/key" -pubout >"$dir/key.pub"
    cmp -s "$dir/cert.pub" "$dir/key.pub" || fail '证书与私钥不对应。'
    expected=$(openssl x509 -in "$dir/cert" -noout -sha256 -fingerprint)
    if cmp -s "$dir/cert" "$conf/panel.crt" && cmp -s "$dir/key" "$conf/panel.key" && probe 2>/dev/null;then
        echo '当前证书已生效。'
        return
    fi
    chown root:campfire "$dir/key"
    chmod 0640 "$dir/key"
    cp -p "$conf/panel.key" "$dir/old.key"
    cp -p "$conf/panel.crt" "$dir/old.crt"
    mv -Tf "$dir/key" "$conf/panel.key"
    if mv -Tf "$dir/cert" "$conf/panel.crt"; then
        if ! systemctl is-active --quiet "$unit";then
            ok=1
            echo '面板未运行，已保存新证书，下次启动时生效。'
        elif systemctl kill --kill-who=main --signal=HUP "$unit"; then
            for n in {1..12}; do
                sleep 0.25
                actual=$(timeout 4 openssl s_client -connect "127.0.0.1:$port" -servername "$host" </dev/null 2>/dev/null \
                    | openssl x509 -noout -sha256 -fingerprint 2>/dev/null || true)
                if [[ $expected == "$actual" ]] && probe 2>/dev/null;then ok=1;break;fi
            done
        fi
    fi
    if (( ! ok ));then
        mv -Tf "$dir/old.key" "$conf/panel.key"
        mv -Tf "$dir/old.crt" "$conf/panel.crt"
        systemctl kill --kill-who=main --signal=HUP "$unit" >/dev/null 2>&1 || true
        fail '新证书未通过本机验证，原证书已恢复。'
    fi
    rm -f -- "$conf/self-signed"
    openssl x509 -in "$conf/panel.crt" -noout -issuer -enddate -fingerprint -sha256
    printf '使用 https://%s:%s/ 重新打开面板。\n' "$host" "$port"
}
certbot_path() {
    local exe opts
    for exe in /snap/bin/certbot /usr/bin/certbot /opt/certbot/bin/certbot;do
        [[ -x $exe ]] || continue
        if (( ip ));then
            opts=$("$exe" --help all 2>/dev/null) || continue
            [[ $opts == *--ip-address* && $opts == *--preferred-profile* ]] || continue
        fi
        printf '%s\n' "$exe"
        return 0
    done
    return 1
}
get_certificate() {
    local bot answer
    local -a identifiers=(-d "$host")
    if ((ip));then
        case $host in
            0.*|127.*|10.*|192.168.*|172.1[6-9].*|172.2[0-9].*|172.3[01].*|169.254.*)
                fail '请先将面板地址设置为 ECS 的实际公网 IPv4。';;
        esac
        identifiers=(--preferred-profile shortlived --ip-address "$host")
    fi
    check_reload
    if command -v ss >/dev/null && [[ -n $(ss -H -ltn 'sport = :80') ]];then
        fail 'TCP 80 已被占用。请通过已有 Web 服务签发，再用 sudo campfire https import 证书链 私钥 导入。不会停止现有网站。'
    fi
    printf '申请 %s 的公开受信证书，标识将出现在公开证书记录中。\n' "$host"
    echo '需要稳定的公网地址。请为验证和续期保留公网 TCP 80，管理端口仍建议只允许自己的公网 IP。'
    if ! bot=$(certbot_path);then
        command -v snap >/dev/null || fail '需要当前版 Certbot。Ubuntu 可先执行 sudo apt-get update && sudo apt-get install -y snapd，再运行 sudo campfire https。'
        [[ -t 0 ]] || fail '请在交互式终端安装新版 Certbot。'
        if [[ -x /snap/bin/certbot ]];then
            fail '当前 Certbot 不支持 IP 证书。请先运行 sudo snap refresh certbot。'
        fi
        read -r -p '需要新版 Certbot，是否通过 snap install --classic certbot 安装？[y/N] ' answer
        [[ $answer == y || $answer == Y ]] || fail '已取消，原证书保持不变。'
        snap install --classic certbot
        bot=$(certbot_path) || fail '未找到支持当前地址的 Certbot。'
    fi
    # Certbot owns account creation, consent, ACME challenges, private key
    # storage and its own renewal timer. Never accept its terms in a script.
    "$bot" certonly --standalone --preferred-challenges http --keep-until-expiring \
        --cert-name "$name" --deploy-hook '/usr/local/bin/campfire cert-renew' \
        "${identifiers[@]}" || fail '未获得证书，保留现有服务。请检查 80 端口、地址解析、入站规则和 Certbot 输出。'
    activate_pair "$lineage/fullchain.pem" "$lineage/privkey.pem"
    printf '%s\n' "$lineage" >"$conf/acme-lineage"
    renewal_status
}
case ${1:-} in
    doctor) doctor ;;
    repair) repair ;;
    https)
        if [[ ${2:-} == import && $# == 4 ]];then
            activate_pair "$3" "$4"
            rm -f -- "$conf/acme-lineage"
            echo '已切换为外部证书。请让原签发工具在续期后再次执行导入。'
        elif [[ $# == 1 ]];then
            get_certificate
        else
            fail '用法 sudo campfire https 或 sudo campfire https import 完整证书链 无口令私钥'
        fi ;;
    cert-renew)
        # During initial issuance there is no active lineage yet. Do not
        # replace a manually imported certificate on an unrelated renewal.
        if [[ ${RENEWED_LINEAGE:-} == "$lineage" && -s $conf/acme-lineage && $(cat "$conf/acme-lineage") == "$lineage" ]];then
            activate_pair "$lineage/fullchain.pem" "$lineage/privkey.pem"
        fi ;;
    *) fail '请运行 sudo campfire help。' ;;
esac
