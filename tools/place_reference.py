"""Save the prototype's hill, wind and oak for G's tests.  python tools/place_reference.py"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import arveni  # noqa: E402

data = arveni.run({"mode": "reference"}, "place-reference", page="tools/place_reference.html").score
target = ROOT / "g/crates/g-place/tests/prototype.json"
target.parent.mkdir(exist_ok=True)
target.write_text(json.dumps(data, separators=(",", ":")), encoding="utf-8")
print(target.relative_to(ROOT), target.stat().st_size // 1024, "KB,", data["oak"]["nodes"], "nodes,", data["oak"]["leafCount"], "leaves")
