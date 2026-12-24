"""모은 자료가 있는 곳. 저장소는 공개라 자료는 밖에 두고, 위치만 이 PC 의 설정 파일로 받는다."""
import os
from pathlib import Path

SETTING = Path.home() / ".webdesktop-research-dir"


def root():
    """자료 폴더. 없는 곳을 조용히 새로 만들지 않는다 — 옛 자료가 사라진 것처럼 보인다."""
    where = os.environ.get("RESEARCH_DIR") or (SETTING.read_text(encoding="utf-8-sig").strip() if SETTING.exists() else "")
    if not where:
        raise SystemExit(f"자료 폴더를 모릅니다. {SETTING} 에 폴더 경로 한 줄을 적으세요")
    if not Path(where).is_dir():
        raise SystemExit(f"자료 폴더가 없습니다: {where} ({SETTING} 를 확인하세요)")
    return Path(where).resolve()
