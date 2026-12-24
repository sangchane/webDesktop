# /// script
# requires-python = ">=3.12,<3.14"
# dependencies = ["yt-dlp[default]", "instaloader", "faster-whisper==1.2.1", "av<19",
#   "nvidia-cublas-cu12", "nvidia-cudnn-cu12==9.*"]
# ///
"""공개 유튜브·인스타 링크 하나를 본문·말소리·화면 사진으로 모은다. 로그인은 쓰지 않는다."""
import argparse, datetime, itertools, json, os, re, shutil, subprocess, sys, tempfile, urllib.request
from pathlib import Path
from urllib.parse import parse_qs, urlparse

import data

ID = re.compile(r"[\w-]{5,40}")


def parse(url):
    """링크를 (사이트, 종류, 게시물 번호)로 나눈다. 다른 주소는 거절한다."""
    u = urlparse(url)
    host = (u.hostname or "").removeprefix("www.").removeprefix("m.")
    parts = [p for p in u.path.split("/") if p]
    site = kind = pid = None
    if host == "youtu.be" and parts:
        site, kind, pid = "youtube", "video", parts[0]
    elif host == "youtube.com" and parts:
        site, kind = "youtube", "video"
        if parts[0] == "watch":
            pid = parse_qs(u.query).get("v", [""])[0]
        elif parts[0] in ("shorts", "live") and len(parts) > 1:
            pid = parts[1]
    elif host == "instagram.com":
        for i, p in enumerate(parts[:-1]):
            if p in ("p", "reel", "reels", "tv"):
                site, kind, pid = "instagram", "post" if p == "p" else "video", parts[i + 1]
                break
    if u.scheme not in ("http", "https") or not site or not ID.fullmatch(pid or ""):
        raise SystemExit(f"지원하지 않는 링크입니다: {url}")
    return site, kind, pid


def clock(sec):
    return f"{int(sec) // 60:02d}:{int(sec) % 60:02d}"


def transcribe(video):
    streams = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=index",
                              "-of", "csv=p=0", str(video)], capture_output=True, text=True, check=True).stdout
    if not streams.strip():
        return "(소리 없음)"
    import nvidia
    for base in nvidia.__path__:  # Windows는 pip로 깐 CUDA 파일을 스스로 찾지 못한다
        for d in Path(base).glob("*/bin"):
            os.environ["PATH"] = f"{d}{os.pathsep}{os.environ['PATH']}"
    from faster_whisper import WhisperModel

    def run(device, compute):
        model = WhisperModel("large-v3-turbo", device=device, compute_type=compute)
        return list(model.transcribe(str(video), vad_filter=True)[0])

    try:
        segments = run("cuda", "int8_float16")
    except RuntimeError as e:
        print(f"그래픽카드를 쓰지 못해 CPU로 돌립니다: {e}", file=sys.stderr)
        segments = run("cpu", "int8")
    return "\n".join(f"[{clock(s.start)}] {s.text.strip()}" for s in segments) or "(말소리 없음)"


def frames(video, out, name):
    """일정 간격 장면을 여러 칸짜리 사진으로 묶는다."""
    probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                            "stream=width,height:format=duration", "-of", "default=nw=1", str(video)],
                           capture_output=True, text=True, check=True).stdout
    info = dict(line.split("=", 1) for line in probe.split())
    tall = int(info["height"]) > int(info["width"])
    cols, rows, width = (3, 1, 480) if tall else (2, 2, 720)
    # shortcut: 최대 60장면, 긴 영상에서 글자를 놓치면 60을 늘린다
    step = max(2.0, float(info["duration"]) / 60)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(video), "-vf",
                    f"fps=1/{step},scale={width}:-2,tile={cols}x{rows}", "-q:v", "3",
                    str(out / f"{name}_%02d.jpg")], check=True)
    return f"{name}: 장면 간격 {step:.1f}초, 사진 1장에 {cols * rows}장면(왼쪽에서 오른쪽, 위에서 아래)"


def captions(info, ydl):
    for pool in (info.get("subtitles") or {}, info.get("automatic_captions") or {}):
        for lang in ("ko-orig", "ko", info.get("language")):  # ko만 있으면 번역본일 수 있어 원본이 먼저다
            track = next((t for t in pool.get(lang, []) if t["ext"] == "json3"), None)
            if track:
                data = json.loads(ydl.urlopen(track["url"]).read())
                lines = ((e["tStartMs"] / 1000, "".join(s.get("utf8", "") for s in e.get("segs", [])).strip())
                         for e in data.get("events", []))
                return f"(유튜브 자막 {lang}, 자동 자막이면 오류가 있을 수 있음)\n" + "\n".join(
                    f"[{clock(t)}] {x}" for t, x in lines if x)
    return None


def video_post(url, tmp, out, text_only=False, stt=False):
    import yt_dlp
    opts = {"noplaylist": True, "quiet": True, "noprogress": True, "outtmpl": str(tmp / "v.%(ext)s"), "format_sort": ["res:720"],
            "merge_output_format": "mp4", "js_runtimes": {"node": {}}, "getcomments": True,
            "extractor_args": {"youtube": {"lang": ["ko"], "max_comments": ["20", "20", "0", "0"], "comment_sort": ["top"]}}}
    with yt_dlp.YoutubeDL(opts) as ydl:
        info = ydl.extract_info(url, download=not text_only)
        text, missing = None, "자막 없음"
        try:
            text = None if stt else captions(info, ydl)
        except Exception as e:  # 자막을 못 받으면 음성 인식으로 대신한다
            missing = f"자막 받기 실패: {e}"
            print(missing, file=sys.stderr)
    if text_only:
        text, note = text or f"({missing}. --text 없이 다시 돌리면 음성 인식을 쓴다)", None
    else:
        video = next(tmp.glob("v.*"))
        note = frames(video, out, "scene")
    return {"제목": info.get("title"), "올린 사람": info.get("uploader") or info.get("channel"),
            "올린 날": info.get("upload_date"), "본문": info.get("description"),
            "목차": "\n".join(f"[{clock(c['start_time'])}] {c['title']}" for c in info.get("chapters") or []),
            "말소리": text or transcribe(video), "화면 사진": note,
            "댓글": "\n".join(f"- {'(고정) ' if c.get('is_pinned') else ''}{c.get('author')}: {c.get('text')}"
                            for c in (info.get("comments") or [])[:20])}


def instagram_post(url, pid, tmp, out):
    import instaloader
    loader = instaloader.Instaloader(quiet=True, max_connection_attempts=1)
    post = instaloader.Post.from_shortcode(loader.context, pid)
    if post.typename == "GraphVideo":
        return video_post(url, tmp, out)
    nodes = list(post.get_sidecar_nodes()) if post.typename == "GraphSidecar" else [post]
    notes, speech = [], []
    for i, n in enumerate(nodes, 1):
        src = n.video_url if n.is_video else getattr(n, "display_url", None) or n.url
        dest = tmp / f"{i:02d}.mp4" if n.is_video else out / f"image_{i:02d}.jpg"
        with urllib.request.urlopen(src, timeout=60) as r, open(dest, "wb") as f:
            shutil.copyfileobj(r, f)
        if n.is_video:
            notes.append(frames(dest, out, f"image_{i:02d}_scene"))
            speech.append(f"{i}번째 영상\n{transcribe(dest)}")
        else:
            notes.append(dest.name)
    return {"올린 사람": post.owner_username, "올린 날": f"{post.date:%Y%m%d}", "본문": post.caption,
            "말소리": "\n".join(speech), "화면 사진": "\n".join(notes)}


def search_youtube(query, count):
    import yt_dlp
    opts = {"quiet": True, "extract_flat": True, "extractor_args": {"youtube": {"lang": ["ko"]}}}
    with yt_dlp.YoutubeDL(opts) as ydl:
        for e in ydl.extract_info(f"ytsearch{count}:{query}", download=False)["entries"]:
            print(f"{e['url']} | {e['title']} | {e.get('channel')} | {clock(e.get('duration') or 0)}")


def search_instagram(account, word):
    """계정의 최근 게시물 30개 중 본문에 낱말이 있는 것만 보여 준다."""
    import instaloader
    loader = instaloader.Instaloader(quiet=True, max_connection_attempts=1)
    profile = instaloader.Profile.from_username(loader.context, account.lstrip("@"))
    for post in itertools.islice(profile.get_posts(), 30):
        caption = " ".join((post.caption or "").split())
        if word in caption:
            print(f"https://www.instagram.com/{'reel' if post.is_video else 'p'}/{post.shortcode}/ | {post.date:%Y-%m-%d} | {caption[:80]}")


def main(url, text_only=False, stt=False):
    site, kind, pid = parse(url)
    out = data.root() / "collected" / f"{site}_{pid}"
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as t:
        tmp = Path(t)
        got = instagram_post(url, pid, tmp, out) if kind == "post" else video_post(url, tmp, out, text_only, stt)
    body = "\n\n".join(f"## {k}\n\n{v}" for k, v in got.items() if v)
    (out / "원문.md").write_text(f"# 원문\n\n링크: {url}\n모은 날: {datetime.date.today()}\n\n{body}\n", encoding="utf-8")
    print(out)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("url", nargs="?", help="모을 링크")
    ap.add_argument("--text", action="store_true", help="영상은 받지 않고 본문·자막·댓글만")
    ap.add_argument("--stt", action="store_true", help="유튜브 자막 대신 음성 인식을 쓴다")
    ap.add_argument("--youtube", metavar="검색어")
    ap.add_argument("--count", type=int, default=15)
    ap.add_argument("--instagram", nargs=2, metavar=("계정", "낱말"))
    a = ap.parse_args()
    if a.text and a.stt:
        ap.error("--text와 --stt는 함께 쓸 수 없습니다")
    if a.youtube:
        search_youtube(a.youtube, a.count)
    elif a.instagram:
        search_instagram(*a.instagram)
    elif a.url:
        main(a.url, a.text, a.stt)
    else:
        ap.error("링크나 검색어가 필요합니다")
