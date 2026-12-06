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

curl -sI --max-time 15 "https://liteinvoke-download-1255579731.cos.ap-shanghai.myqcloud.com/update.json" | head -1
echo "✅ update.json 已更新（${TAG}）"
