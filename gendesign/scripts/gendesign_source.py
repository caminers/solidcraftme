"""The source-only project snapshot embedded in a standalone SolidCraft checkout."""
from pathlib import Path
import hashlib
import shutil

ROOT = Path(__file__).resolve().parents[1]
ENTRIES = ('.gitignore', '.gitattributes', 'rustfmt.toml', 'AGENTS.md', 'Cargo.toml', 'Cargo.lock', 'LICENSE-APACHE', 'LICENSE-MIT',
           'README.md', 'fdm-generative-design-outline.md', 'apps', 'benchmarks',
           'calibration', 'crates', 'docs', 'schemas', 'scripts')
SKIP = {'.git', '.work', 'target', 'outputs', '__pycache__', '.pytest_cache'}


def files(include_integration=False):
    entries = (*ENTRIES, 'integrations') if include_integration else ENTRIES
    result = {}
    for name in entries:
        base = ROOT / name
        paths = [base] if base.is_file() else sorted(base.rglob('*'))
        for path in paths:
            relative = path.relative_to(ROOT)
            # The host source is authoritative; a second Rust copy of the adapter
            # would be counted as application code by the host's layer guards.
            if relative.parts[:3] == ('integrations', 'solidcraft', 'overlay'):
                continue
            if any(part in SKIP for part in relative.parts):
                continue
            if path.is_symlink():
                raise ValueError('GENDESIGN_SOURCE_SYMLINK: ' + str(relative))
            if path.is_file():
                result[relative.as_posix()] = path
    return result


def hashes():
    return {name: hashlib.sha256(path.read_bytes()).hexdigest()
            for name, path in files().items()}


def export(destination, include_integration=False):
    """Copy declared sources; no build caches, runtime state or downloaded datasets."""
    destination = Path(destination)
    destination.mkdir(parents=True, exist_ok=True)
    for name, source in files(include_integration).items():
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        if target.is_symlink():
            raise ValueError('GENDESIGN_DESTINATION_SYMLINK: ' + name)
        if target.is_file() and target.read_bytes() == source.read_bytes():
            continue
        shutil.copy2(source, target)
        # A changed source may carry an older timestamp than cached build output.
        # Give changed copies a fresh mtime so Cargo recompiles their contents.
        target.touch()
