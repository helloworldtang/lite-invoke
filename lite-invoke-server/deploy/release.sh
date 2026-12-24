#!/usr/bin/env bash
# LiteInvoke Sync 日常发版：zigbuild → 单条 SSH 连接完成全部远端动作 → 重启自检
# 用法：仓根执行 bash lite-invoke-server/deploy/release.sh（或 cd lite-invoke-server && bash deploy/release.sh）
#       SSHPASS / LITEINVOKE_ECS 可由 deploy/.env.local 提供，或命令行直接 export
# 说明：①本机 OpenSSH mux 复用报 "hostname contains invalid characters"（直连正常），
#        故不复用 ControlMaster；
#      ②运行中的二进制不能原地覆写（ETXTBSY），先传 .new 再原子 mv；
#      ③远端服务器 OpenSSH 9.8+ 默认 PerSourcePenalties：同源连发多条连接会按惩罚拒认证
#        （2026-12-24 v0.3.0 发版实测：第一条连接成功、后续全部 denied），
#        故全部远端动作合并进单条连接（binary 经 stdin + bash -s），失败按指数退避重试。
set -e
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."

# 环境变量来源：deploy/.env.local（*.local 已 gitignore 不入库），或命令行直接 export
# 路径必须锚定脚本自身位置：上面已 cd 到仓内，再按相对 $0 找会在仓根调用时落空
ENV_FILE="$SCRIPT_DIR/.env.local"
if [ -f "$ENV_FILE" ]; then set -a; . "$ENV_FILE"; set +a; fi

ECS="${LITEINVOKE_ECS:?请设置 LITEINVOKE_ECS（deploy/.env.local 或环境变量）}"
export SSHPASS="${SSHPASS:?请设置 SSHPASS（deploy/.env.local 或环境变量）}"
SSH="sshpass -e ssh -o StrictHostKeyChecking=no"
TARGET=x86_64-unknown-linux-musl

echo "▶ 编译 musl 静态二进制..."
cargo zigbuild --release --target "$TARGET"
BIN="target/$TARGET/release/liteinvoke-sync"
LOCAL_MD5=$(md5sum "$BIN" | awk '{print $1}')

# 远端动作合并为单条连接的命令串：清残留 → 备份 → stdin 落 .new → 防空 → md5 闸门 → chmod → 原子 mv → 重启 → 自检
# 注意：stdin 必须专用于传 binary——脚本走远端命令串，不能同时用 <<< here-string（会覆盖管道，
# 把脚本文本当成 sync.new 写下去；2026-12-25 v0.3.0 实测）。
remote_cmd="rm -f /opt/liteinvoke/sync.new; cp -f /opt/liteinvoke/sync /opt/liteinvoke/sync.bak; cat > /opt/liteinvoke/sync.new && chmod +x /opt/liteinvoke/sync.new && test -s /opt/liteinvoke/sync.new || { echo '❌ .new 为空，中止'; exit 1; }; echo '$LOCAL_MD5  /opt/liteinvoke/sync.new' | md5sum -c - || { echo '❌ md5 闸门不过，中止'; exit 1; }; systemctl reset-failed liteinvoke-sync-rs 2>/dev/null || true; mv -f /opt/liteinvoke/sync.new /opt/liteinvoke/sync && systemctl restart liteinvoke-sync-rs && sleep 1 && curl -s http://127.0.0.1:8400/v1/config"

echo "▶ 单连接发版（备份→传输→md5 闸门→原子替换→重启自检）..."
for attempt in 1 2 3 4; do
  if cat "$BIN" | $SSH "$ECS" "$remote_cmd"; then
    echo
    echo "✅ 发版完成（第 $attempt 次尝试）。公网验证：curl https://liteinvoke.ai-as.cc/v1/config"
    exit 0
  fi
  echo "⚠️ 第 $attempt 次尝试失败（PerSourcePenalties 或传输中断），退避后重试..."
  sleep $((attempt * 45))
done
echo "❌ 重试耗尽。服务器侧可能有惩罚分未衰减，稍等几分钟再跑本脚本（幂等）。"
exit 1
