"""Save the prototype's random numbers for G's tests.  python tools/reference.py"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
import arveni  # noqa: E402

data = arveni.run({"mode": "reference"}, "reference", page="tools/reference.html").score
target = ROOT / "g/crates/g-core/tests/random.json"
target.write_text(json.dumps(data), encoding="utf-8")
print(target.relative_to(ROOT), {k: len(v) for k, v in data.items()})
