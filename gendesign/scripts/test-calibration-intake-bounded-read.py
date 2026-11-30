#!/usr/bin/env python3
"""Exercise calibration intake's actual-byte limits and special-file refusal."""
import os
import runpy
import tempfile
from pathlib import Path
from types import SimpleNamespace

root = Path(__file__).resolve().parents[1]
module = runpy.run_path(str(root / 'scripts/prepare-calibration-intake.py'))
read = module['read_bounded_file']
with tempfile.TemporaryDirectory(prefix='gendesign-intake-bounded-') as tmp:
    directory = Path(tmp)
    regular = directory / 'input'
    regular.write_bytes(b'abcde')
    assert read(regular, 5) == b'abcde'
    try:
        read(regular, 4)
    except ValueError:
        pass
    else:
        raise AssertionError('oversized input accepted')
    original = os.fstat
    def stale_size(fd):
        actual = original(fd)
        return SimpleNamespace(st_mode=actual.st_mode, st_size=0)
    try:
        os.fstat = stale_size
        try:
            read(regular, 4)
        except ValueError:
            pass
        else:
            raise AssertionError('growth after size inspection accepted')
    finally:
        os.fstat = original
    if hasattr(os, 'mkfifo') and hasattr(os, 'O_NONBLOCK'):
        fifo = directory / 'fifo'
        os.mkfifo(fifo)
        try:
            read(fifo, 8)
        except ValueError:
            pass
        else:
            raise AssertionError('FIFO accepted')
    if os.open in os.supports_dir_fd and hasattr(os, 'O_NOFOLLOW') and hasattr(os, 'O_DIRECTORY'):
        raw = directory / 'raw'; raw.mkdir()
        nested = raw / 'nested'; nested.mkdir()
        (nested / 'sample').write_bytes(b'inside')
        outside = directory / 'outside'; outside.mkdir()
        (outside / 'sample').write_bytes(b'outside')
        raw_read = module['read_raw_file']
        assert raw_read(raw, Path('nested/sample'), 20) == b'inside'
        (raw / 'alias').symlink_to(nested, target_is_directory=True)
        assert raw_read(raw, Path('alias/sample'), 20) == b'inside'
        (raw / 'escape').symlink_to(outside, target_is_directory=True)
        try:
            raw_read(raw, Path('escape/sample'), 20)
        except ValueError:
            pass
        else:
            raise AssertionError('outside symlink accepted')
        real_open = os.open
        def raced_open(path, flags, mode=0o777, *, dir_fd=None):
            fd = real_open(path, flags, mode, dir_fd=dir_fd)
            if dir_fd is None and Path(path) == raw:
                nested.rename(raw / 'original')
                nested.symlink_to(outside, target_is_directory=True)
            return fd
        os.supports_dir_fd.add(raced_open)
        os.open = raced_open
        try:
            try:
                raw_read(raw, Path('nested/sample'), 20)
            except OSError:
                pass
            else:
                raise AssertionError('raced directory symlink accepted')
        finally:
            os.open = real_open
            os.supports_dir_fd.remove(raced_open)
print('bounded calibration intake reads passed')
