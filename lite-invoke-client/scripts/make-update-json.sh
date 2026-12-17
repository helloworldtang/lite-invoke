#!/usr/bin/env bash
# 生成并上传 update.json（自动更新清单）到 COS：
# 从 GitHub Release 取 tauri-action 产出的 latest.json，把资产 URL 从 GitHub 换成 COS 直链后上传。
# 用法：bash scripts/make-update-json.sh vX.Y.Z   （需 gh 登录 + tccli exomind-sh profile）
set -euo pipefail
TAG="${1:?用法: make-update-json.sh vX.Y.Z}"
PROXY="${PROXY:-http://127.0.0.1:7897}"

export https_proxy="$PROXY"
gh release download "$TAG" --repo helloworldtang/lite-invoke --pattern 'latest.json' --output /tmp/latest.json --clobber
unset https_proxy

sed "s|https://github.com/helloworldtang/lite-invoke/releases/download/$TAG/|https://liteinvoke-download-1255579731.cos.ap-shanghai.myqcloud.com/|g" \
  /tmp/latest.json > /tmp/update.json

tccli cos upload --bucket liteinvoke-download-1255579731 \
  --local_path /tmp/update.json --cos_key update.json \
  --region ap-shanghai --profile exomind-sh

# 清单验签：每个平台的 URL 拉下来用 app 内置公钥真签真验——
# 12-17 事故：v0.2.4/0.2.5 只传了 7 个安装包，mac 的 .app.tar.gz 没传，COS 还是旧对象，
# 清单签名对不上，用户端「signature verification failed」。清单和文件分别看都对，合起来验才暴露。
if ! python3 "$(dirname "$0")/verify_update_manifest.py" \
    "https://liteinvoke-download-1255579731.cos.ap-shanghai.myqcloud.com/update.json"; then
  echo "❌ update.json 验签失败：COS 上的对象与清单签名不一致（安装包/更新包没传全？），用户端会更新失败" >&2
  exit 1
fi
echo "✅ update.json 已更新并通过验签（${TAG}）"
