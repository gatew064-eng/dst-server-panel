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

GitHub 首页或 Release 无法访问时，下面这条命令从 jsDelivr 获取固定版本的安装脚本，优先通过 gh-proxy.com 下载 v1.4.1 运行包。也可以把最后的地址换成 `https://ghproxy.net` 或你的 HTTPS 镜像前缀。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v1.4.1/install.sh | bash -s -- --mirror https://gh-proxy.com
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

使用 v1.4.1 终端安装器升级后可以直接使用表中的命令。设置由服务器管理员维护，面板无需重启。安装时若只允许使用 GitHub，应从 GitHub 获取安装器并选择 `--mirror direct`。这项设置不控制你在命令开头用 curl 选择的脚本地址。

- **适用范围**　营火面板和 StarveJIT 的公开发行包。引擎已内置，正常启服无需再次从 GitHub 下载。检查新的 StarveJIT 版本和获取其兼容性资料仍需访问上游。专服和创意工坊走 Steam，系统依赖走 Ubuntu 软件源。
- **来源和校验**　加速服务可以看到请求方 IP 和公开文件路径。面板不会把管理员密钥、Klei 令牌或世界文件发给镜像。运行包须与版本信息中的长度和 SHA-256 一致。校验无法替代对脚本或版本信息来源的信任。网络条件和 CDN 缓存可能影响可用性。
- **离线传包**　如已从同一次正式发行取得 `install.sh` 与运行包，可在文件所在目录执行 `bash install.sh --archive ./Campfire-1.4.1-Ubuntu-x86_64.tar.gz`。系统依赖和游戏内容仍需另外准备。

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

安装器复制证书和私钥，检查证书中的主机与密钥是否匹配。更新证书或变更地址前请先保存、停止所有房间并运行 `sudo campfire stop`，再执行带有新参数的安装命令。已复制的证书不会随原文件自动更新。自签名证书即将到期时，停服后重新安装会在剩余不足一天时重新生成证书，指纹会改变。

## 登录与管理

在自己的浏览器打开终端显示的 `https://公网地址:端口/`，粘贴管理员密钥。默认管理端口是 TCP 17371。地址中不含密钥，勿将管理员密钥或含凭据的截图发送给他人。

| 命令 | 功能 |
| --- | --- |
| `sudo campfire status` | 查看状态、浏览器地址、端口和证书指纹 |
| `sudo campfire address` | 再次显示浏览器地址及证书信息 |
| `sudo campfire key` | 读取管理员密钥 |
| `sudo campfire logs` | 显示最近的管理服务日志 |
| `sudo campfire version` | 显示面板、内置引擎版本和适配的游戏构建 |
| `sudo campfire stop` | 请求关闭服务及正在运行的游戏分片 |
| `sudo campfire start` | 启动管理服务 |
| `sudo campfire restart` | 重启服务。建议先手动停服并备份 |

面板由 systemd 管理，使用独立的非登录账号 `campfire`，随系统启动。开机自启只针对面板。想离开页面时用「退出登录」。点击「关闭管理服务」后需要在服务器重新启动服务。

## 更新与迁移

v1.4.0 起可在「更新中心 → 营火管理面板」检查并安装正式版。v1.3.0 用户需要先停服并在终端升级一次。详见[面板自更新和自动恢复](UPDATES.md)。

- 同一版本、地址和端口重复安装不会重置密钥或重启正常运行的面板。通过终端升级、切换地址或更新证书需停服后再安装。未传入地址和端口时沿用原配置。
- 终端安装的基础程序在 `/opt/campfire/current`，网页更新的程序在 `/var/lib/campfire/panel-updates`，证书和地址在 `/etc/campfire`，房间、密钥、备份和专服在 `/var/lib/campfire/data`。完整迁移前请先停服备份这两处数据与配置，妥善保护私钥和令牌。
- 旧版手动运行的数据一般在 `~/.local/share/campfire-v1`。全新云端服务不会自动接管旧目录。可在旧面板导出私有部署包，在新面板导入房间，并检查令牌、工坊和存档。私有部署包可能含联网凭据。
- 保留本机回环模式时，可解压 Linux 运行包，用普通用户执行 `./start.sh`，默认监听 `127.0.0.1:17370`。仅此模式使用旧用户的数据目录。请勿对同一份数据同时运行多个服务。

## 排查打不开的问题

1. 运行 `sudo campfire status`。状态应为 `active`。若未启动，检查 `sudo campfire logs`。
2. 确认浏览器使用打印的完整 HTTPS 地址。主机、端口、来源不匹配时应用会拒绝请求。检查是否有其他程序占用端口。
3. 检查云安全组、主机防火墙和 NAT 入站规则。游戏 UDP 端口与面板 TCP 端口用途不同。
4. 更新专服或引擎时如遇下载错误，请分别确认云主机可以访问 Steam 或 GitHub。若 SteamCMD 返回 8，面板会对可重试的情况等待 3 秒再试一次。仍未完成时可在「更新中心」选择「继续安装」。

[返回首页](../README.md) · [面板操作](OPERATIONS.md)
