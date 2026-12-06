#!/usr/bin/env python3
"""COS PUT（支持临时凭证）：重传对象并写 Content-Disposition 文件名。

用法：cos_put_with_name.py <bucket_host> <key> <filepath> [region=ap-shanghai]
凭证读 ~/.tccli/exomind-sh.credential（永久/STS 皆可，STS 自动带 x-cos-security-token）。
"""
import hashlib
import hmac
import json
import sys
import time
import urllib.parse

import requests

CRED_PATH = '/Users/tangcheng/.tccli/exomind-sh.credential'


def sign_put(bucket_host: str, key: str, token: str) -> str:
    now = int(time.time())
    key_time = f'{now};{now + 600}'
    sign_key = hmac.new(SKEY.encode(), key_time.encode(), hashlib.sha1).hexdigest()
    # 空头列表：头不参与签名（实测临时凭证下 host 入签名反而 SignatureDoesNotMatch）
    http_string = f'put\n/{key}\n\n\n'
    string_to_sign = f'sha1\n{key_time}\n{hashlib.sha1(http_string.encode()).hexdigest()}\n'
    signature = hmac.new(sign_key.encode(), string_to_sign.encode(), hashlib.sha1).hexdigest()
    q = {
        'q-sign-algorithm': 'sha1',
        'q-ak': SID,
        'q-sign-time': key_time,
        'q-key-time': key_time,
        'q-header-list': '',
        'q-url-param-list': '',
        'q-signature': signature,
    }
    qs = urllib.parse.urlencode(q)
    if token:
        qs += '&x-cos-security-token=' + urllib.parse.quote(token)
    return f'https://{bucket_host}/{urllib.parse.quote(key)}?{qs}'


def main() -> int:
    bucket_host, key, filepath = sys.argv[1], sys.argv[2], sys.argv[3]
    filename = key.split('/')[-1]
    disposition = f'attachment; filename="{filename}"'
    headers = {'Host': bucket_host, 'Content-Disposition': disposition}
    if TOKEN:
        headers['x-cos-security-token'] = TOKEN
    url = sign_put(bucket_host, key, TOKEN)
    with open(filepath, 'rb') as f:
        r = requests.put(url, data=f, headers=headers, timeout=1800)
    if r.status_code in (200, 206):
        print(f'✓ {key}')
        return 0
    print(f'✗ {key} → {r.status_code} {r.text[:200]}')
    return 1


if __name__ == '__main__':
    cred = json.load(open(CRED_PATH))
    SID, SKEY, TOKEN = cred['secretId'], cred['secretKey'], cred.get('token', '')
    sys.exit(main())
