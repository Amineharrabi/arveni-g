"""Save poses of the prototype's "The Hat" for G's tests.  python g/crates/g-world/tests/prototype.py"""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT))
import arveni  # noqa: E402

data = arveni.run({"mode": "reference"}, "reference", page=(HERE / "prototype.html").relative_to(ROOT).as_posix()).score


def trim(x):
    return round(x, 5) if isinstance(x, float) else [trim(v) for v in x] if isinstance(x, list) else {k: trim(v) for k, v in x.items()} if isinstance(x, dict) else x


target = HERE / "prototype.json"
target.write_text(json.dumps(trim(data)), encoding="utf-8")
print(target.relative_to(ROOT), len(data["rows"]), "poses")
