#!/usr/bin/env bash
# LiteInvoke Sync 日常发版：zigbuild → 管道直传 .new → 原子 mv → 重启自检
# 用法：在 lite-invoke-server 目录执行 SSHPASS=<密码> LITEINVOKE_ECS=root@<地址> bash deploy/release.sh
# 说明：①本机 OpenSSH mux 复用报 "hostname contains invalid characters"（直连正常），
#        故不复用 ControlMaster、每条命令直连；
#      ②运行中的二进制不能原地覆写（ETXTBSY），先传 .new 再原子 mv。
set -e
cd "$(dirname "$0")/.."

# 环境变量来源：deploy/.env.local（*.local 已 gitignore 不入库），或命令行直接 export
ENV_FILE="$(dirname "$0")/.env.local"
if [ -f "$ENV_FILE" ]; then set -a; . "$ENV_FILE"; set +a; fi

ECS="${LITEINVOKE_ECS:?请设置 LITEINVOKE_ECS（deploy/.env.local 或环境变量）}"
export SSHPASS="${SSHPASS:?请设置 SSHPASS（deploy/.env.local 或环境变量）}"
SSH="sshpass -e ssh -o StrictHostKeyChecking=no"
TARGET=x86_64-unknown-linux-musl

echo "▶ SSH 可达性检查..."
$SSH "$ECS" 'echo ok' >/dev/null || { echo "❌ SSH 连接失败，检查 SSHPASS/可达性"; exit 1; }

echo "▶ 编译 musl 静态二进制..."
cargo zigbuild --release --target "$TARGET"

echo "▶ 备份旧二进制 + 管道直传 .new..."
$SSH "$ECS" 'cp /opt/liteinvoke/sync /opt/liteinvoke/sync.bak'
cat "target/$TARGET/release/liteinvoke-sync" | $SSH "$ECS" 'cat > /opt/liteinvoke/sync.new && chmod +x /opt/liteinvoke/sync.new'

echo "▶ 原子替换 + 重启服务 + 本机自检..."
$SSH "$ECS" 'test -s /opt/liteinvoke/sync.new || { echo "❌ .new 为空，中止"; exit 1; }; mv /opt/liteinvoke/sync.new /opt/liteinvoke/sync && systemctl restart liteinvoke-sync-rs && sleep 1 && curl -s http://127.0.0.1:8400/v1/config'
echo
echo "✅ 发版完成。公网验证：curl https://liteinvoke.ai-as.cc/v1/config"
