"""정리 프로그램 시험 — 네트워크 없이. 허브와의 왕복은 tools/vault.test.mjs 가 본다."""
import datetime, json, os, tempfile, unittest
from pathlib import Path
from unittest import mock

import claude_log
import collect
import data
import track


class Collect(unittest.TestCase):
    def test_links(self):
        for url, want in {
            "https://youtu.be/_S4ZbJmfiSw?si=x": ("youtube", "video", "_S4ZbJmfiSw"),
            "https://www.youtube.com/watch?v=U1laPR6S5cs&t=3": ("youtube", "video", "U1laPR6S5cs"),
            "https://www.instagram.com/name/reel/DhC1n8HnE3R/?igsh=x": ("instagram", "video", "DhC1n8HnE3R"),
            "https://www.instagram.com/p/DhMsVCNEdZp/": ("instagram", "post", "DhMsVCNEdZp"),
        }.items():
            self.assertEqual(collect.parse(url), want)
        for bad in ("https://evil.com/p/DhMsVCNEdZp/", "https://youtube.com/watch?v=../../x", "file:///p/abcdef"):
            with self.assertRaises(SystemExit, msg=bad):
                collect.parse(bad)


class Data(unittest.TestCase):
    def test_missing_folder_is_an_error(self):
        with tempfile.TemporaryDirectory() as t:
            with mock.patch.dict(os.environ, RESEARCH_DIR=t):
                self.assertEqual(data.root(), Path(t).resolve())
            with mock.patch.dict(os.environ, RESEARCH_DIR=f"{t}/none"), self.assertRaises(SystemExit):
                data.root()
            with mock.patch.dict(os.environ, RESEARCH_DIR=""), mock.patch.object(data, "SETTING", Path(t) / "x"), self.assertRaises(SystemExit):
                data.root()


class ClaudeLog(unittest.TestCase):
    def test_names(self):
        self.assertTrue(claude_log.matches("ponytail · 포니테일", "포니테일을 써") and claude_log.matches("REA", "rea로 봐"))
        self.assertFalse(claude_log.matches("REA", "area 계산"))
        self.assertEqual(claude_log.ran("cd x && archify a.md\ngrep ponytail"), "cd archify grep")
        self.assertIn("graphify", claude_log.ran("cat graphify-out/g.json"))

    def test_events_keep_old_days(self):
        rows = [(datetime.date(2026, 12, d), Path("X"), "a 써") for d in (1, 3, 3)]
        self.assertEqual(claude_log.events("a", rows, [["2026-11-01", "Y"]]), [["2026-12-03", "X"], ["2026-12-01", "X"], ["2026-11-01", "Y"]])

    def test_data_folder_is_not_counted(self):
        with tempfile.TemporaryDirectory() as t:
            home, own, other = Path(t), Path("D:/자료/re-search"), Path("D:/자료/app")
            at = datetime.datetime.now(datetime.timezone.utc)
            (home / "history.jsonl").write_text("".join(json.dumps({"timestamp": at.timestamp() * 1000, "project": str(p), "display": "archify 써"}) + "\n" for p in (own, other)) + "{쓰다 만", encoding="utf-8")
            for k, p in enumerate((own, other)):
                d = home / "projects" / "".join(c if c.isascii() and c.isalnum() else "-" for c in str(p))
                d.mkdir(parents=True)
                (d / "s.jsonl").write_text(json.dumps({"timestamp": at.isoformat(), "message": {"content": [{"type": "tool_use", "id": str(k), "name": "Skill", "input": {"skill": "archify"}}]}}), encoding="utf-8")
            with mock.patch.object(claude_log, "HOME", home):
                self.assertEqual([p for _, p, _ in claude_log.history(own)], [other])
                self.assertEqual(claude_log.counts([{"id": "a", "name": "archify", "usage": {"n": 0}}, {"id": "b", "name": "b", "usage": None}], own), {"a": 1})


class Track(unittest.TestCase):
    def test_table(self):
        i = dict(id="a", st=1, name="a · 에이", title="제목", found="2026-12-01", ev=[["2026-12-02", "X"]], url="https://www.instagram.com/p/AB/", memo="줄\n바꿈 | 칸")
        self.assertIn("| 볼 것 | a · 에이 | 제목 | 2026-12-01 | 2026-12-02 X | [글](https://www.instagram.com/p/AB/) · [정리](instagram_AB/정리.md) | 줄 바꿈 / 칸 | a |", track.table([i]))

    def test_run(self):
        at = 10 * track.RUN_STALE_MS
        self.assertEqual(track.new_run(None, [1], at), {"start": at, "last": at, "end": 0, "done": 0})
        self.assertEqual(track.new_run(None, [], at)["end"], at, "받은 것이 없으면 바로 끝")
        self.assertIsNone(track.new_run({"start": 1, "last": at - 1000, "end": 0, "done": 2}, [1], at), "하던 정리의 셈을 지우지 않는다")
        self.assertEqual(track.new_run({"start": 1, "last": 2, "end": 0, "done": 2}, [1], at)["done"], 0, "멈춘 정리는 새로 시작")


if __name__ == "__main__":
    unittest.main()
