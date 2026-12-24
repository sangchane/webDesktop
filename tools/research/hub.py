"""보관함(허브 `/agent/vault`)과 주고받기만 한다. 열쇠는 이 PC 의 파일에 있고 출력하지 않는다."""
import json, os, urllib.error, urllib.request
from pathlib import Path

URL = os.environ.get("VAULT_URL", "https://webdesktop-hub.sangchane87.workers.dev")
KEY = Path.home() / ".webdesktop-vault-key"
UA = "vault-sync/1"  # 기본 Python 이름은 Cloudflare 가 막는다


class Gone(SystemExit):
    """없거나 그사이 지운 줄."""


def call(method, path="", body=None):
    key = os.environ.get("VAULT_TOKEN") or KEY.read_text(encoding="utf-8").strip()
    data = body if isinstance(body, bytes) or body is None else json.dumps(body, ensure_ascii=False).encode()
    req = urllib.request.Request(f"{URL}/agent/vault{path}", data, method=method, headers={
        "authorization": f"Bearer {key}", "user-agent": UA, "content-type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            raw = r.read()
    except urllib.error.HTTPError as e:
        raise (Gone if e.code == 404 else SystemExit)(f"보관함이 거절했습니다({e.code}): {method} {path} {e.read().decode(errors='replace')[:200]}")
    except urllib.error.URLError as e:
        raise SystemExit(f"보관함에 닿지 못했습니다: {e.reason}")
    return raw if path.startswith("/pic/") and method == "GET" else json.loads(raw)
