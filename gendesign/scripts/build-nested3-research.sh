#!/usr/bin/env bash
# Isolated research-only capacity change; does not alter the workspace solver.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
copy="$root/.work/nested3-research"
target=${CARGO_TARGET_DIR:-/tmp/gendesign-nested3-research-target}
mkdir -p "$copy"
cp -a "$root/Cargo.toml" "$root/Cargo.lock" "$root/crates" "$root/apps" "$copy/"
python3 - "$copy/crates/analysis/src/fem.rs" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1])
s = p.read_text()
for old, new in [('(135_000, 120_000)', '(450_000, 410_000)'), ('next > 5_000_000', 'next > 15_000_000')]:
    if s.count(old) != 1:
        raise SystemExit(f'expected exactly one original limit: {old}')
    s = s.replace(old, new)
p.write_text(s)
PY
CARGO_TARGET_DIR="$target" cargo build --manifest-path "$copy/Cargo.toml" --offline --release -p gendesign-analysis --example hex_block_probe
