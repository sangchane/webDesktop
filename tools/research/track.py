"""받은 것을 정리해 보관함에 넣는 명령 묶음. 진실은 보관함이고 `collected/기능 목록.md` 는 보관함에서 뽑은 사본이다."""
import collections, datetime, json, re, subprocess, sys, time
from pathlib import Path

import claude_log
import data
import hub

STATES = ["하는 중", "볼 것", "쓰는 중", "안 씀"]
HEAD = ["상태", "기능", "쓸모", "찾은 날", "요청한 날", "원본", "메모", "id"]
RUN_STALE_MS = 60 * 60_000  # 03 상수 표 VAULT_RUN_STALE_MIN


def now():
    return time.time_ns() // 1_000_000


def table(items):
    cell = lambda s: " ".join(str(s).split()).replace("|", "/")
    lines = ["# 기능 목록", "", "보관함에서 뽑은 사본이다. 여기를 고쳐도 보관함은 바뀌지 않는다. 고칠 때는 보관함 화면이나 `track put` 을 쓴다.",
             "「요청한 날」은 이 PC의 Claude Code에 그 이름을 말한 날이고, 작업을 끝냈다는 뜻은 아니다.", "",
             "| " + " | ".join(HEAD) + " |", "|---" * len(HEAD) + "|"]
    for i in sorted(items, key=lambda i: (i["st"], i["found"])):
        ev = "<br>".join(f"{d} {p}" for d, p in i["ev"][:3]) or "없음"
        pid = re.search(r"instagram\.com/(?:p|reel)/([^/]+)", i["url"])
        src = f"[글]({i['url']})" + (f" · [정리](instagram_{pid[1]}/정리.md)" if pid else "") if i["url"] else ""
        lines.append("| " + " | ".join([STATES[i["st"]], cell(i["name"]), cell(i["title"]), i["found"], ev, src, cell(i["memo"]), i["id"]]) + " |")
    return "\n".join(lines) + "\n"


def sync(root):
    """요청한 날·횟수를 채우고 사본을 새로 쓴다."""
    live = [i for i in hub.call("GET")["items"] if not i["deleted"]]
    rows, n, used = list(claude_log.history(root)), 0, claude_log.counts(live, root)
    for i in live:
        p = {}
        if (ev := claude_log.events(i["name"], rows, i["ev"])) != i["ev"]:
            p["ev"] = ev
        if i["id"] in used and used[i["id"]] != i["usage"]["n"]:
            p["usage"] = {**i["usage"], "n": used[i["id"]]}
        if p:
            try:
                i.update(hub.call("PATCH", f"/item/{i['id']}", p))
            except hub.Gone:  # 기록을 읽는 사이 폰에서 지웠다
                i["deleted"] = True
                continue
            n += 1
    live = [i for i in live if not i["deleted"]]
    file = root / "collected" / "기능 목록.md"
    file.parent.mkdir(exist_ok=True)
    tmp = file.with_suffix(".tmp")
    tmp.write_text(table(live), encoding="utf-8")
    tmp.replace(file)
    print(f"{len(live)}개, 기록을 고친 것 {n}개 |", ", ".join(f"{s} {sum(i['st'] == k for i in live)}" for k, s in enumerate(STATES)))


def new_run(run, todo, at):
    """받은 것을 볼 때 보관함에 적을 정리 상태. 하던 정리를 다시 보는 것이면 None."""
    if run and not run["end"] and at - run["last"] < RUN_STALE_MS:
        return None
    return {"start": at, "last": at, "end": 0 if todo else at, "done": 0}


def seen_file(root):
    return root / "받은것" / "본 글.json"


def inbox(root):
    """받은 것을 보이고 캡처를 `받은것/<id>/` 로 내려받는다. 여기서 정리가 시작된다."""
    got = hub.call("GET")
    todo = [i for i in got["inbox"] if not i["deleted"]]
    if run := new_run(got.get("run"), todo, now()):
        hub.call("PATCH", "/meta/run", run)
    for i in sorted(todo, key=lambda i: i["at"]):
        print(f"\n[{i['id']}] {datetime.datetime.fromtimestamp(i['at'] / 1000):%Y-%m-%d %H:%M} {i['text']}")
        if i.get("err"):
            print(f"  지난번 실패: {i['err']}")
        for k in range(i["pics"]):
            d = root / "받은것" / i["id"]
            d.mkdir(parents=True, exist_ok=True)
            raw = hub.call("GET", f"/pic/inbox/{i['id']}/{k}")
            f = d / f"{k}.{'png' if raw.startswith(b'\x89PNG') else 'webp' if raw[:4] == b'RIFF' else 'jpg'}"
            f.write_bytes(raw)
            print(f"  캡처 {f}")
    seen_file(root).parent.mkdir(exist_ok=True)
    seen_file(root).write_text(json.dumps({i["id"]: i["text"] for i in todo}, ensure_ascii=False), encoding="utf-8")
    print(f"\n받은 것 {len(todo)}개")


def close(root, id, patch, add):
    """받은 것 하나의 결과를 적는다. 본 뒤에 폰에서 글을 고쳤으면 거절한다 — 읽지 않은 새 링크가 사라지지 않게."""
    got = hub.call("GET")
    one = next((i for i in got["inbox"] if i["id"] == id and not i["deleted"]), None)
    if not one:
        raise SystemExit(f"받은 것에 없습니다: {id}")
    seen = json.loads(seen_file(root).read_text(encoding="utf-8")) if seen_file(root).exists() else {}
    if seen.get(id) != one["text"]:
        raise SystemExit("본 뒤에 글이 바뀌었습니다. track inbox 로 다시 보고 정리하세요")
    hub.call("PATCH", f"/inbox/{id}", patch)
    if run := got.get("run"):
        hub.call("PATCH", "/meta/run", {"done": run["done"] + add, "last": now()})


def end():
    """정리를 마쳤다고 적는다. 정리 절차의 맨 끝에서만 부른다."""
    run = hub.call("GET").get("run")
    if not run or run["end"]:
        raise SystemExit("열린 정리가 없습니다")
    at = now()
    hub.call("PATCH", "/meta/run", {"last": at, "end": at})
    print("정리를 마쳤다고 적었습니다")


def commits(project, first, last):
    def git(*args):
        return subprocess.run(["git", "-C", str(project), *args], capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=20).stdout.strip()
    if not project.is_dir() or not (me := git("config", "user.email")):
        return []
    return git("log", "--all", "--no-merges", "--fixed-strings", f"--author={me}", f"--since={first} 00:00:00",
               f"--until={last} 23:59:59", "--date=short", "--format=%ad %s").splitlines()


def show_days(root, first, last):
    groups = collections.defaultdict(list)
    for day, project, text in claude_log.history(root):
        if first <= day <= last:
            groups[project].append(f"{day} {text[:160]}")
    for project, texts in groups.items():
        print(f"\n## {project.name}: 요청 {len(texts)}번")
        print("\n".join(f"- {t}" for t in texts))
        for c in commits(project, first, last):
            print(f"- [커밋] {c}")
    if not groups:
        print("그 기간의 요청 기록이 없습니다.")


def main(args):
    match args:
        case ["sync"]:
            sync(data.root())
        case ["inbox"]:
            inbox(data.root())
        case ["done", id]:
            close(data.root(), id, {"deleted": True, "err": ""}, 1)
            print("받은 것에서 뺐습니다")
        case ["fail", id, why] if why.strip():
            close(data.root(), id, {"err": why.strip()}, 0)
            print("실패한 까닭을 적었습니다")
        case ["end"]:
            end()
        case ["put", kind, id, file] if kind in ("item", "inbox", "meta"):  # 바꿀 칸만 든 JSON 파일
            print(json.dumps(hub.call("PATCH", f"/{kind}/{id}", json.loads(Path(file).read_text(encoding="utf-8"))), ensure_ascii=False))
        case ["get", id]:  # 고치기 전에 지금 값을 본다
            print(json.dumps(next((i for i in hub.call("GET")["items"] if i["id"] == id), None), ensure_ascii=False, indent=1))
        case ["pic", id, file]:
            hub.call("PUT", f"/pic/item/{id}/0", Path(file).read_bytes())
            print("사진을 넣었습니다")
        case ["day", first, *rest] if len(rest) < 2:
            show_days(data.root(), datetime.date.fromisoformat(first), datetime.date.fromisoformat((rest or [first])[0]))
        case ["find", *words] if words:
            for d, p, t in claude_log.history(data.root()):
                if claude_log.matches("·".join(words), t):
                    print(f"{d} | {p.name} | {t[:200]}")
        case ["where"]:
            print(data.root())
        case _:
            raise SystemExit("쓰는 법: track.py sync | inbox | done 받은것이름 | fail 받은것이름 까닭 | end | get 이름 | put item|inbox|meta 이름 파일.json"
                             " | pic 이름 사진 | day 2026-12-23 [2026-12-24] | find 낱말... | where")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    main(sys.argv[1:])
