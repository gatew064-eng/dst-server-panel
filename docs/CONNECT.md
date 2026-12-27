# 在 Ubuntu 上部署营火

## 安装

适用于以 systemd 启动的 Ubuntu x86-64 主机。Ubuntu 24.04.3 LTS 已完成本地虚拟机验证，22.04 LTS 按依赖判断可用，未做实机验证。ARM64 和普通容器不适用。普通用户需有 sudo 权限。进入云厂商网页终端或 SSH 后执行。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

如果基础镜像没有 curl，请先用系统包管理器安装 `curl` 和 `ca-certificates`。默认从 [GitHub 最新正式版](https://github.com/gatew064-eng/dst-server-panel/releases/latest) 取得脚本。脚本固定版本和 SHA-256，下载对应版本的 Linux 运行包。安装包通过校验后才会解压。下载脚本与包来自同一发布方，校验只能检查包与脚本是否一致。如需先审阅脚本，可以运行以下命令。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh -o install.sh
less install.sh
bash install.sh
```

安装只部署面板和运行依赖。首次在面板「更新中心」安装游戏时才使用 SteamCMD。管理器不修改云安全组和防火墙。若云主机没有公网入口，请先确认有可用的公网地址或转发规则。

## 镜像与下载线路

GitHub 首页或 Release 无法访问时，下面这条命令从 jsDelivr 获取固定版本的安装脚本，优先通过 gh-proxy.com 下载 v2.5.1 运行包。也可以把最后的地址换成 `https://ghproxy.net` 或你的 HTTPS 镜像前缀。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.5.1/install.sh | bash -s -- --mirror https://gh-proxy.com
```

自定义镜像应接受「前缀 + 斜杠 + 完整 GitHub 下载 URL」的请求，支持带路径和端口的 HTTPS 前缀。请勿填写账号、令牌、查询参数、片段或文件名。指定前缀后会优先尝试它，失败仍会尝试原站和其他内置线路。安装器会保存显式传入的 `--mirror` 设置。

| 终端命令 | 下次下载使用的线路 |
| --- | --- |
| `sudo campfire mirror` | 查看当前设置 |
| `sudo campfire mirror auto` | 默认先尝试 GitHub，再依次尝试 gh-proxy.com 和 ghproxy.net |
| `sudo campfire mirror direct` | 只使用 GitHub，禁用公共加速及备用 CDN |
| `sudo campfire mirror https://gh-proxy.com` | 首选这条公共加速线路 |
| `sudo campfire mirror https://mirror.example.com/github` | 首选自己的镜像，请将示例地址替换为实际前缀 |

从 v1.4.0 **网页更新**只替换面板程序，原来的终端工具可能还没有 `mirror` 子命令。自动换源已生效。如需调整，可将 `auto`、`direct` 或可信 HTTPS 前缀单独写入 `/etc/campfire/mirror`。例如以下命令会将首选线路设置为 ghproxy.net。

```bash
printf '%s\n' 'https://ghproxy.net' | sudo tee /etc/campfire/mirror >/dev/null
```

使用 v1.4.1 及以上终端安装器升级后可以直接使用表中的命令。设置由服务器管理员维护，面板无需重启。安装时若只允许使用 GitHub，应从 GitHub 获取安装器并选择 `--mirror direct`。这项设置不控制你在命令开头用 curl 选择的脚本地址。

- **适用范围**　营火面板和 StarveJIT 的公开发行包。引擎已内置，正常启服无需再次从 GitHub 下载。检查新的 StarveJIT 版本和获取其兼容性资料仍需访问上游。专服和创意工坊走 Steam，系统依赖走 Ubuntu 软件源。
- **来源和校验**　加速服务可以看到请求方 IP 和公开文件路径。面板不会把管理员密钥、Klei 令牌或世界文件发给镜像。运行包须与版本信息中的长度和 SHA-256 一致。校验无法替代对脚本或版本信息来源的信任。网络条件和 CDN 缓存可能影响可用性。
- **离线传包**　如已从同一次正式发行取得 `install.sh` 与运行包，可在文件所在目录执行 `bash install.sh --archive ./Campfire-2.5.1-Ubuntu-x86_64.tar.gz`。系统依赖和游戏内容仍需另外准备。

## 指定访问地址与证书

首次安装优先读取路由的公网 IPv4。若只有私网地址，安装器通过 HTTPS 依次尝试 api.ipify.org 和 ipv4.icanhazip.com 查询出口 IPv4。出口与入口不一致或不希望查询时，请显式传入 `--host`。指定域名时请提前将 A 记录指向服务器。端口支持 1024 至 65535。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash -s -- --host panel.example.com --port 17371
```

把示例域名换成自己的 IPv4 或域名，不要带协议、端口或路径。仅在云服务商的安全组和已有防火墙放行对应 TCP 端口，建议把来源限制为管理员公网 IP。NAT 场景请保持外部和内部端口一致。

默认生成一张有效期为 365 天的本机自签名证书。浏览器会提示证书未获信任。请在可信服务器终端运行 `sudo campfire address`，逐一核对浏览器证书的 SHA-256 指纹后再登录。不要关闭浏览器证书校验或在未核对时输入密钥。已有受信任证书时，可直接指定证书链和未加密 PEM 私钥。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash -s -- --host panel.example.com --cert /path/fullchain.pem --key /path/privkey.pem
```

安装器复制证书和私钥，检查证书中的主机与密钥是否匹配。使用安装器变更地址或证书前请先保存、停止所有房间并运行 `sudo campfire stop`，再执行带有新参数的安装命令。已复制的证书不会随原文件自动更新。自签名证书即将到期时，停服后重新安装会在剩余不足一天时重新生成证书，指纹会改变。

## 公网证书

**仍可使用原来的 `https://公网IP:17371/` 地址。** 浏览器提示未受信任的常见原因是面板首次安装时生成了自签名证书。证书过期、访问地址与证书不匹配或系统时钟错误也会触发警告。请通过可信的远程终端核对 `sudo campfire address`，不要关闭浏览器证书检查。

使用 v1.4.2 或更新的终端安装器后，按以下步骤申请公开受信证书。此操作在服务器终端由管理员发起，网页没有 root 权限。

1. 确认面板配置使用你的固定公网 IPv4 或已解析至这台主机的域名。公开签发会在证书透明度日志中公开该地址。域名有多条 A / AAAA 记录时，确保验证请求都能到达正确的主机。
2. 为 [Let’s Encrypt 的 HTTP-01 验证](https://letsencrypt.org/docs/challenge-types/#http-01-challenge)保留公网 TCP `80` 入站，主机防火墙和云安全组都要允许验证请求。管理端口 `17371` 仍建议只允许管理员公网 IP。命令不会改安全组、停止现有网站或把管理面板切到明文 HTTP。
3. 运行下面的命令。若没有合适版本的 Certbot，会提示安装官方 Snap 包。首次使用时按 Certbot 提示处理账户和服务条款。请确认你能继续维护续期所需的端口和地址。

```bash
sudo campfire https
```

工具用 Certbot 的 standalone 模式申请证书，检查证书链、地址、有效期及私钥配对，再让面板重新加载。对运行中的面板会核对实际提供的证书和本机 HTTPS 响应，失败时恢复旧证书。成功后关闭原标签页并重新打开面板。

[公网 IP 证书有效期约六天](https://letsencrypt.org/2026/03/11/shorter-certs-certbot/)。自动续期依赖 Certbot 自带的续期任务和可达的 TCP 80。营火通过[部署钩子](https://eff-certbot.readthedocs.io/en/stable/using.html#renewing-certificates)在续期成功后重新载入证书。请用 `sudo campfire doctor` 查看有效期和常见续期定时器状态。未检测到定时器时，请检查现有 Certbot 续期配置，避免短期证书到期。

若公网 TCP 80 被占用、受限，或已有其他证书签发工具，可直接导入覆盖面板地址的完整证书链和对应的无口令 PEM 私钥。

```bash
sudo campfire https import /path/to/fullchain.pem /path/to/privkey.pem
```

外部证书由原签发工具续期，续期后再次运行导入命令。若使用域名证书，请用证书所覆盖的域名打开面板。请勿发送私钥或面板密钥。

## 登录与管理

在自己的浏览器打开终端显示的 `https://公网地址:端口/`，粘贴管理员密钥。默认管理端口是 TCP 17371。地址中不含密钥，勿将管理员密钥或含凭据的截图发送给他人。

| 命令 | 功能 |
| --- | --- |
| `sudo campfire status` | 查看状态、浏览器地址、端口和证书指纹 |
| `sudo campfire address` | 再次显示浏览器地址及证书信息 |
| `sudo campfire key` | 读取管理员密钥 |
| `sudo campfire logs` | 显示最近的管理服务日志 |
| `sudo campfire doctor` | 只读检查主机启动时间、服务、端口、证书、本机 HTTPS 及 UFW 提示 |
| `sudo campfire repair` | 重新启用开机自启，启动已停止的管理服务，保留正常运行的进程 |
| `sudo campfire https` | 通过 Certbot 申请公网证书并注册续期部署钩子 |
| `sudo campfire version` | 显示面板、内置引擎版本和适配的游戏构建 |
| `sudo campfire stop` | 请求关闭服务及正在运行的游戏分片 |
| `sudo campfire start` | 启动管理服务 |
| `sudo campfire restart` | 重启服务。建议先手动停服并备份 |

面板由 systemd 管理，使用独立的非登录账号 `campfire`，随系统启动。开机自启只针对面板。想离开页面时用「退出登录」。点击「关闭管理服务」后需要在服务器重新启动服务。

## 更新与迁移

v1.4.0 起可在「更新中心 → 营火管理面板」检查并安装正式版。v1.3.0 用户需要先停服并在终端升级一次。详见[面板自更新和自动恢复](UPDATES.md)。

**已安装托管版的用户**　先保存世界、备份并停止所有房间，完成或取消维护任务，再运行下面的命令。它会先校验运行包，再检查当前面板状态并部署程序、终端工具和 systemd 服务。仅网页更新后还没有新版终端工具时，也可使用这个命令。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.5.1/install.sh | bash -s -- --mirror https://gh-proxy.com --upgrade
```

- 同一程序和服务配置无需重复重启。升级沿用原地址、端口、数据目录和管理员密钥。`--upgrade` 不能搭配 `--host`、`--port`、`--cert`、`--key`。
- 终端安装的基础程序在 `/opt/campfire/current`，网页更新的程序在 `/var/lib/campfire/panel-updates`，证书和地址在 `/etc/campfire`，房间、密钥、备份和专服在 `/var/lib/campfire/data`。完整迁移前请先停服备份这两处数据与配置，妥善保护私钥和令牌。
- 旧版手动运行的数据一般在 `~/.local/share/campfire-v1`。全新云端服务不会自动接管旧目录。可在旧面板导出私有部署包，在新面板导入房间，并检查令牌、工坊和存档。私有部署包可能含联网凭据。
- 保留本机回环模式时，可解压 Linux 运行包，用普通用户执行 `./start.sh`，默认监听 `127.0.0.1:17370`。仅此模式使用旧用户的数据目录。请勿对同一份数据同时运行多个服务。

## 断开远程终端后无法访问

托管版由系统级 systemd 启动，在所有 IPv4 网卡的指定端口提供 HTTPS。正常访问公网地址时，可关闭 SSH、Workbench 或远程桌面。手动执行 `./start.sh` 启动的前台程序、仅监听回环地址的本地服务和 SSH 端口转发有不同的生命周期。

在远程终端运行一次 `sudo campfire doctor`，关闭 Workbench 后用自己的电脑访问原地址，再登录 ECS 运行同一命令对比。诊断不会读取管理员密钥。本地探测特意不提供登录凭据，返回 **401** 表明受保护的 HTTPS 接口工作正常。

| 观察结果 | 下一步 |
| --- | --- |
| 主机启动时间改变 | 检查 ECS 实例事件、重启、定时关机或停机记录。 |
| 主机未重启，服务未启用或未运行 | 执行 `sudo campfire repair`。如仍异常，查看 `sudo campfire logs`。 |
| 服务启动时间或 PID 变化 | 检查升级、手动停服、内存不足和服务日志。自动恢复只针对面板，游戏房间需要另行启动。 |
| 本机 401 正常、端口监听在 `0.0.0.0:17371`，公网超时 | 检查实例的公网 IP 或 EIP、ECS 安全组入方向、云防火墙、UFW 和管理电脑的公网出口是否变化。TCP 17371 的来源应填管理电脑当前公网 IPv4 加 `/32`，不要填服务器自己的 IP。 |
| 浏览器返回 403 或证书错误 | 使用 `sudo campfire address` 显示的完整地址，确认协议、端口、访问主机名和证书一致。 |

本机检查不经过公网。阿里云用户可以继续使用[安全组规则检测](https://help.aliyun.com/zh/ecs/user-guide/safety-set-of-rules-to-detect)和[业务端口排查指引](https://help.aliyun.com/zh/ecs/troubleshoot-the-issue-that-an-instance-can-be-pinged-but-the-required-port-cannot)。

## 排查打不开的问题

1. 运行 `sudo campfire status`。状态应为 `active`。若未启动，检查 `sudo campfire logs`。
2. 确认浏览器使用打印的完整 HTTPS 地址。主机、端口、来源不匹配时应用会拒绝请求。检查是否有其他程序占用端口。
3. 检查云安全组、主机防火墙和 NAT 入站规则。游戏 UDP 端口与面板 TCP 端口用途不同。
4. 更新专服或引擎时如遇下载错误，请分别确认云主机可以访问 Steam 或 GitHub。若 SteamCMD 返回 8，面板会对可重试的情况等待 3 秒再试一次。仍未完成时可在「更新中心」选择「继续安装」。

[返回首页](../README.md) · [面板操作](OPERATIONS.md)
