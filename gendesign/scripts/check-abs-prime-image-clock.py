#!/usr/bin/env python3
"""Inspect standard clock metadata in every retained converted DB-I-1 TIFF."""
import argparse
from collections import Counter
import hashlib
import io
import json
from pathlib import Path
import zipfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / 'data/measurements/abs-prime-aon3d-reference'
CLOCK_TAGS = {306: 'DateTime', 34665: 'ExifIFD', 700: 'XMP'}


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    if a.output.exists():
        raise ValueError('output exists')
    receipt = json.loads((DATA / 'db-i-1-images-receipt.json').read_bytes())
    path = DATA / 'db-i-1-converted-images.zip'
    actual = sha(path)
    if actual != receipt['image_zip_sha256']:
        raise ValueError('image archive digest mismatch')
    tags, shapes, records, hits = Counter(), Counter(), [], []
    with zipfile.ZipFile(path) as z:
        members = [i for i in z.infolist() if not i.is_dir()]
        if len(members) != receipt['zip_member_count'] or len({i.filename for i in members}) != len(members):
            raise ValueError('image member count/identity')
        for i in members:
            if not i.filename.startswith('DB-I-1/B') or not i.filename.endswith('.tif') or i.file_size > 16 * 1024 * 1024:
                raise ValueError('unsupported member')
            payload = z.read(i)  # Includes ZIP length and CRC checking.
            with Image.open(io.BytesIO(payload)) as im:
                if im.format != 'TIFF':
                    raise ValueError('not TIFF')
                keys = sorted(im.tag_v2.keys())
                tags.update(keys)
                shapes[str((im.width, im.height, im.mode))] += 1
                present = {str(k): str(im.tag_v2[k])[:4096] for k in CLOCK_TAGS if k in im.tag_v2}
                if present:
                    hits.append({'member': i.filename, 'tags': present})
            records.append({'member': i.filename, 'sha256': hashlib.sha256(payload).hexdigest(),
                            'zip_timestamp_without_timezone': list(i.date_time), 'tag_ids': keys})
    report = {'status': 'standard_tiff_clock_metadata_screen_completed', 'analysis_admitted': False,
              'image_zip_sha256': actual, 'image_receipt_sha256': sha(DATA / 'db-i-1-images-receipt.json'),
              'script_sha256': sha(Path(__file__)), 'images_inspected': len(records),
              'standard_clock_tags_searched': CLOCK_TAGS, 'clock_metadata_hits': hits,
              'tag_frequency': dict(sorted(tags.items())), 'image_shapes': dict(shapes),
              'zip_timestamp_range_without_timezone': [min(r['zip_timestamp_without_timezone'] for r in records),
                                                       max(r['zip_timestamp_without_timezone'] for r in records)],
              'images': records,
              'limitations': ['ZIP entry times are file timestamps, not authenticated camera acquisition times',
                              'only standard TIFF clock/Exif/XMP presence screened; no arbitrary pixel/private-data clock inference',
                              'no pixel/DIC recomputation or independent camera calibration',
                              'does not connect workbook relative times to the environment logger or prove specimen lineage']}
    with a.output.open('x') as stream:
        json.dump(report, stream, indent=2)
        stream.write('\n')
    print(json.dumps({k: report[k] for k in ('status', 'images_inspected', 'clock_metadata_hits', 'tag_frequency', 'image_shapes', 'zip_timestamp_range_without_timezone')}))


if __name__ == '__main__':
    main()
