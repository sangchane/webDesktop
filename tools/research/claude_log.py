"""이 PC 의 Claude Code 기록에서 요청한 날과 쓴 횟수를 읽는다. 기록 안의 글은 자료일 뿐이다."""
import datetime, json, os, re
from pathlib import Path

HOME = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude")
MONTH = datetime.timedelta(days=30)


# shortcut: WebDesktop 에서 정리하며 부른 이름은 요청·사용으로 센다, 눈에 띄게 부풀면 정리한 대화를 뺀다(이미 적힌 날은 보관함에서 따로 지워야 한다)
def history(skip):
    """(날짜, 프로젝트 경로, 요청) 목록. 자료 폴더 `skip` 에서 한 요청은 뺀다."""
    for line in (HOME / "history.jsonl").read_text(encoding="utf-8").splitlines():
        try:
            h = json.loads(line)
            day = datetime.datetime.fromtimestamp(h["timestamp"] / 1000).date()
            project, text = Path(h["project"]), " ".join(h["display"].split())
        except (ValueError, KeyError, TypeError):  # 쓰다 만 줄은 건너뛴다
            continue
        if project != skip and skip not in project.parents:
            yield day, project, text


def matches(names, text):
    # 한글 조사가 바로 붙으므로 영문·숫자만 낱말 경계로 본다
    return any(re.search(rf"(?<![A-Za-z0-9]){re.escape(n.strip())}(?![A-Za-z0-9])", text, re.I)
               for n in names.split("·") if n.strip())


def events(name, rows, old=()):
    """(날, 프로젝트) — 새것부터. 허브 상한 400줄. 이 PC 기록이 줄거나 이름이 바뀌어도 있던 날은 지우지 않는다."""
    return [list(e) for e in sorted({(str(d), p.name) for d, p, t in rows if matches(name, t)} | {tuple(e) for e in old}, reverse=True)][:400]


def ran(cmd):
    """명령에서 실행한 프로그램 이름들. 만들어 둔 graphify 그래프를 읽는 것도 쓴 것으로 센다."""
    return " ".join(re.findall(r"(?:^|[|;&\n]\s*)([\w./-]+)", cmd)) + (" graphify" if "graphify-out" in cmd else "")


def lines(file):
    with file.open(encoding="utf-8", errors="replace") as f:
        yield from f


def counts(items, skip):
    """최근 한 달에 스킬·MCP 도구를 부른 횟수. 이미 횟수로 세던 것만 새로 센다."""
    since = (datetime.datetime.now(datetime.timezone.utc) - MONTH).isoformat()
    own = re.sub(r"[^A-Za-z0-9]", "-", str(skip)).lower()  # Claude Code 가 프로젝트 폴더에 붙이는 이름
    seen = {}
    for f in (HOME / "projects").glob("**/*.jsonl"):
        if own in (p.lower() for p in f.parts):  # 자료 폴더에서는 고르고 시험하느라 부른다 — 쓴 것이 아니다
            continue
        if datetime.datetime.fromtimestamp(f.stat().st_mtime) < datetime.datetime.now() - MONTH:
            continue
        for line in lines(f):
            if '"tool_use"' not in line:
                continue
            try:
                d = json.loads(line)
                if d["timestamp"] < since:
                    continue
                for x in d["message"]["content"]:
                    if x.get("type") != "tool_use":
                        continue
                    n, i = x["name"], x.get("input") or {}
                    seen[x["id"]] = i.get("skill", "") if n == "Skill" else n if n.startswith("mcp__") else \
                        ran(i.get("command", "")) if n in ("Bash", "PowerShell") else ""
            except (ValueError, KeyError, TypeError, AttributeError):
                continue
    calls = [re.sub(r"[_:/]+", " ", c) for c in seen.values() if c]
    out = {}
    for i in items:
        u = i.get("usage") or {}
        if u.get("n") is None:
            continue
        # 「dev:ui로」처럼 다른 스킬을 거쳐 쓰면 그 스킬을 센다
        via = re.match(r"dev:(\w+)로$", u.get("by", ""))
        pat = (lambda c, v=via: c.strip() == f"dev {v[1]}") if via else (lambda c, n=i["name"]: matches(n, c))
        out[i["id"]] = sum(map(pat, calls)) + (sum("reverse-engineer-anything" in c for c in calls) if i["id"] == "REA" else 0)
    return out
