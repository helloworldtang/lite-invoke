# LiteInvoke Sync 部署手册（Debian/CentOS 腾讯轻量 + systemd 直跑）

> 服务定位：LiteInvoke 客户端的集合云同步薄后端 + 产品下载页。
> 与 auth 同机部署（互不依赖配置）：auth 走 Docker Compose，本服务走 **musl 静态二进制 + systemd 直跑**。
> 运维通道：SSH（auth 同款 sshpass 模式）或 TAT 远程命令；证书 certbot webroot 签发、certbot timer 自动续期。

## 架构

```
公网（DNS: liteinvoke.ai-as.cc A → <SERVER-IP>，DNSPod tccli 自助添加）
  ↓
[腾讯轻量 lhins-gh3dpbc2 · <SERVER-IP> · 2核2G]
  ├── nginx (host) ── 子域独立 server 块（conf.d/liteinvoke.conf，不碰 auth vhost）
  │     ├── 80  /.well-known/acme-challenge/ → webroot /var/www/acme（证书签发+续期）
  │     ├── 80/443 / → proxy_pass http://127.0.0.1:8400
  │     └── 证书: /etc/letsencrypt/live/liteinvoke.ai-as.cc/（certbot timer 自动续期）
  │
  └── systemd: liteinvoke-sync-rs.service
        └── /opt/liteinvoke/sync（musl 静态二进制 5.6MB，常驻内存 ~3MB）
              └── DATA_DIR=/opt/liteinvoke/data（SQLite sync.db + dl/ 下载文件）

  鉴权链路：请求 Bearer JWT → 本机 JWKS 验签（RS256）
    ← JWKS 拉自 https://auth.ai-as.cc/.well-known/jwks.json（1h 缓存）
    ← token 由 AuthKeystone password grant / device flow 签发（aud=client_d87eba22）
```

**与 auth 的边界**：本服务独立 server 块 + 独立证书（liteinvoke.ai-as.cc 单域，非扩展 auth 的 ai-as.cc 证书）+ 独立 systemd 单元。auth 的 vhost（auth.ai-as.cc server 块）任何情况下不修改。

## 文件清单

| 文件 | 用途 |
|---|---|
| `DEPLOY.md` | 本手册 |
| `liteinvoke.nginx.conf` | nginx server 块（当前线上版本，落到 `/etc/nginx/conf.d/liteinvoke.conf`） |
| `liteinvoke-sync-rs.service` | systemd 单元（落到 `/etc/systemd/system/`） |
| `release.sh` | 日常发版：zigbuild → scp → 重启（auth release.sh 同款 sshpass 模式） |
| `cert-issue.sh` | 证书签发（certbot webroot + 443 server 块启用 + 守卫回滚） |

## 环境要求（盒子一次性）

- nginx、certbot、python3-certbot-nginx（auth 部署时已装，见 auth deploy/DEPLOY.md 第三节）
- DNS：`liteinvoke.ai-as.cc A → <SERVER-IP>`（DNSPod，tccli dnspod CreateRecord）

## 首次部署

```bash
# 1. 本机构建（musl 静态）
cd lite-invoke-server && cargo zigbuild --release --target x86_64-unknown-linux-musl

# 2. 上传二进制 + 服务单元 + nginx 配置（scp；或 COS 公读中转——大文件走 COS）
SSHPASS=<密码> scp target/x86_64-unknown-linux-musl/release/liteinvoke-sync root@<SERVER-IP>:/opt/liteinvoke/sync
scp liteinvoke-sync-rs.service root@<SERVER-IP>:/etc/systemd/system/
scp liteinvoke.nginx.conf root@<SERVER-IP>:/etc/nginx/conf.d/liteinvoke.conf

# 3. 盒子上（SSH）：建目录 + 起服务 + nginx 检查重载
mkdir -p /opt/liteinvoke/data/dl /var/www/acme
systemctl daemon-reload && systemctl enable --now liteinvoke-sync-rs
nginx -t && systemctl reload nginx

# 4. 证书签发（webroot，依赖上面的 80 server 块 + DNS 解析）
certbot certonly --webroot -w /var/www/acme -d liteinvoke.ai-as.cc --non-interactive --agree-tos --register-unsafely-without-email
# 然后启用 443 server 块（cert-issue.sh 自动完成），nginx -t && reload
```

## 日常发版

```bash
cd lite-invoke-server && ./deploy/release.sh
```
流程：zigbuild gnu.2.17 → scp 覆盖 `/opt/liteinvoke/sync` → `systemctl restart liteinvoke-sync-rs` → 本机自检 `/v1/config`。

## 回滚

```bash
# 盒子上保留上一版二进制备份（release.sh 自动存 sync.bak）
cp /opt/liteinvoke/sync.bak /opt/liteinvoke/sync && systemctl restart liteinvoke-sync-rs
```

## 证书续期

- certbot systemd timer 自动续期（`systemctl list-timers | grep certbot` 确认）；
- 续期后 nginx 重载由 certbot 的 deploy hook 处理；手动验证：`certbot renew --dry-run`。

## 验证清单

```bash
curl https://liteinvoke.ai-as.cc/v1/config          # 200 JSON
curl https://liteinvoke.ai-as.cc/                   # 200 下载页（含 macOS dmg 链接）
curl -s https://liteinvoke.ai-as.cc/v1/collections  # 401（未登录）
```

## 已知限制 / 注意

- 响应体/集合包上限 2MB；下载文件放 `/opt/liteinvoke/data/dl/`（URL /dl/<文件名>）。
- 凭证运行态值不入库不导出；集合 payload 只含提取规则（credential_json）。
- nginx <1.25 不支持独立 `http2 on;` 指令，用 `listen 443 ssl` 旧语法。
- TAT 远程命令在本账号无输出回传（COS 角色未配），盲操作需靠公网验证或 SSH。
