#!/usr/bin/env python3
"""发版清单验签：update.json 里每个平台的 URL，拉下来用 app 内置公钥（tauri.conf.json plugins.updater.pubkey）
真签真验一遍。任何一项失败即退出 1——用户点「检查更新」前先在这里拦住。

起因（2026-12-17）：v0.2.4 / v0.2.5 发版只上传了 7 个安装包，macOS 自动更新用的
LiteInvoke_*.app.tar.gz 没传，COS 上还是上一版的对象，update.json 的签名对不上 →
用户端「更新安装失败：The signature verification failed」。清单和文件分别看都没错，
只有把两者对起来验一遍才暴露。

用法：
  verify_update_manifest.py <update.json 的 URL 或本地路径> [tauri.conf.json 路径]
  依赖：curl（下载）、python 包 cryptography（ed25519 验签）；本地 pip install cryptography
"""
import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile

try:
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
except ImportError:
    sys.exit("需要 python 包 cryptography：pip install cryptography")

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_CONF = os.path.join(HERE, "..", "src-tauri", "tauri.conf.json")


def fetch(url_or_path: str) -> bytes:
    if url_or_path.startswith("http"):
        out = subprocess.run(
            ["curl", "-sS", "--fail", "-L", "--max-time", "300", url_or_path],
            capture_output=True, check=False,
        )
        if out.returncode != 0:
            raise RuntimeError(f"下载失败 {url_or_path}: {out.stderr.decode(errors='replace')[:200]}")
        return out.stdout
    with open(url_or_path, "rb") as f:
        return f.read()


def load_pubkey(conf_path: str) -> Ed25519PublicKey:
    conf = json.load(open(conf_path, encoding="utf-8"))
    pub_text = base64.b64decode(conf["plugins"]["updater"]["pubkey"]).decode()
    pub_line = next(l for l in pub_text.split("\n") if l.startswith("RW"))
    pub = base64.b64decode(pub_line)
    return Ed25519PublicKey.from_public_bytes(pub[10:42])


def verify_one(pubkey: Ed25519PublicKey, data: bytes, sig_b64: str) -> None:
    text = base64.b64decode(sig_b64).decode()
    blob = base64.b64decode(text.strip().split("\n")[1])  # minisign: ED + keyid(8) + sig(64)
    pubkey.verify(blob[10:74], hashlib.blake2b(data, digest_size=64).digest())


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    manifest_src = sys.argv[1]
    conf = sys.argv[2] if len(sys.argv) > 2 else DEFAULT_CONF
    manifest = json.loads(fetch(manifest_src))
    pubkey = load_pubkey(conf)
    print(f"清单版本 {manifest.get('version')}，{len(manifest['platforms'])} 个平台，公钥 {conf}")
    tmp = tempfile.mkdtemp(prefix="li-verify-")
    bad = 0
    for plat, entry in sorted(manifest["platforms"].items()):
        url = entry["url"]
        name = url.rstrip("/").split("/")[-1]
        path = os.path.join(tmp, name)
        try:
            if not os.path.exists(path):
                with open(path, "wb") as f:
                    f.write(fetch(url))
            data = open(path, "rb").read()
            verify_one(pubkey, data, entry["signature"])
            status = "OK"
        except Exception as e:  # noqa: BLE001
            status = f"FAIL {type(e).__name__}: {e}"
            bad += 1
        print(f"  {plat:22s} {name:38s} {os.path.getsize(path) if os.path.exists(path) else 0:>10d} B  {status}")
    print("清单验签全部通过 ✅" if bad == 0 else f"清单验签失败 {bad} 项 ❌")
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
