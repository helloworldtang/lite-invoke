#!/usr/bin/env bash
# liteinvoke.ai-as.cc 证书签发（certbot webroot）+ 启用 443 server 块
# 前置：DNS 已解析到本机、nginx 80 server 块已含 webroot location、/var/www/acme 已建
# 续期：certbot timer 自动；续期后 nginx 自动重载（webroot 模式无需 reload，证书路径不变）
set -e
F=/etc/nginx/conf.d/liteinvoke.conf
mkdir -p /var/www/acme
pkill -9 certbot 2>/dev/null || true
rm -f /var/lib/letsencrypt/.certbot.lock

certbot certonly --webroot -w /var/www/acme -d liteinvoke.ai-as.cc \
  --non-interactive --agree-tos --register-unsafely-without-email

cat > "$F" <<'CONF'
server {
    listen 80;
    server_name liteinvoke.ai-as.cc;
    location /.well-known/acme-challenge/ { root /var/www/acme; }
    location / { proxy_pass http://127.0.0.1:8400; }
}
server {
    listen 443 ssl;
    server_name liteinvoke.ai-as.cc;
    ssl_certificate /etc/letsencrypt/live/liteinvoke.ai-as.cc/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/liteinvoke.ai-as.cc/privkey.pem;
    location / { proxy_pass http://127.0.0.1:8400; }
}
CONF
nginx -t && systemctl reload nginx && echo "✅ 证书已装 + nginx 已重载（443 上线）"
