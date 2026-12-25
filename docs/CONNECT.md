# 在 Ubuntu 上部署营火

## 安装

适用于使用 systemd 的 Ubuntu x86-64 主机。普通用户需有 sudo 权限。进入云厂商网页终端或 SSH 后执行。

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
4. 更新专服或引擎时如遇下载错误，请分别确认云主机可以访问 Steam 或 GitHub。安装器不会绕过 TLS 校验，也不会使用未知镜像。

[返回首页](../README.md) · [面板操作](OPERATIONS.md)
