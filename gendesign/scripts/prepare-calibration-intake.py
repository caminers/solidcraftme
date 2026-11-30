#!/usr/bin/env python3
"""Prepare an unverified dataset from completed starter metadata and raw files."""
import argparse
import csv
import hashlib
import json
import math
import os
import stat
import tempfile
import uuid
from pathlib import Path

MAX_RAW = 32 * 1024 * 1024
MAX_TOTAL = 256 * 1024 * 1024
HEADERS = {'specimen_id','test_status','raw_file_relative_path','raw_file_sha256','test_method','length_m','width_m','thickness_m','mass_kg','age_seconds','test_temperature_k','relative_humidity_fraction','instrument_and_calibration','force_uncertainty_n','displacement_uncertainty_m'}
FRAME_HEADERS = tuple(f'specimen_to_material_{i}{j}' for i in range(1,4) for j in range(1,4))
def sha(data): return hashlib.sha256(data).hexdigest()
def read_open_fd(fd, limit):
    with os.fdopen(fd, 'rb') as source:
        info = os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
            raise ValueError('input must be a regular file within size limit')
        data = source.read(limit + 1)
    if len(data) > limit:
        raise ValueError('input exceeds size limit')
    return data

def read_bounded_file(path, limit):
    """Bound actual bytes and refuse non-regular inputs after opening."""
    path = path.resolve(strict=True)
    flags = os.O_RDONLY | getattr(os, 'O_NONBLOCK', 0) | getattr(os, 'O_NOFOLLOW', 0)
    return read_open_fd(os.open(path, flags), limit)

def read_raw_file(root, relative, limit):
    """Read a resolved in-root file, anchoring path traversal where available."""
    path = (root / relative).resolve(strict=True)
    if not path.is_relative_to(root) or path == root:
        raise ValueError('raw file outside root')
    parts = path.relative_to(root).parts
    if os.open not in os.supports_dir_fd or not hasattr(os, 'O_NOFOLLOW') or not hasattr(os, 'O_DIRECTORY'):
        return read_bounded_file(path, limit)
    directory_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    file_flags = os.O_RDONLY | os.O_NOFOLLOW | getattr(os, 'O_NONBLOCK', 0)
    current = os.open(root, directory_flags)
    try:
        for component in parts[:-1]:
            child = os.open(component, directory_flags, dir_fd=current)
            os.close(current)
            current = child
        fd = os.open(parts[-1], file_flags, dir_fd=current)
        return read_open_fd(fd, limit)
    finally:
        os.close(current)
def number(row, name, positive=False, maximum=None):
    value = row[name].strip()
    if not value: return None
    result = float(value)
    if not math.isfinite(result) or result < 0 or (positive and result == 0) or (maximum is not None and result > maximum):
        raise ValueError(f'invalid {name} for {row["specimen_id"]}')
    return result
def frame(row):
    if not any(k in row for k in FRAME_HEADERS): return None
    if not all(k in row for k in FRAME_HEADERS): raise ValueError('frame requires all nine column headers')
    values = [row[k].strip() for k in FRAME_HEADERS]
    if not any(values): return None
    if not all(values): raise ValueError('frame requires nine values or all blank')
    v = [float(x) for x in values]
    if not all(math.isfinite(x) for x in v): raise ValueError('frame values must be finite')
    m = [v[0:3],v[3:6],v[6:9]]
    for i in range(3):
        for j in range(3):
            if abs(sum(m[k][i]*m[k][j] for k in range(3))-(1.0 if i==j else 0.0)) > 1e-8:
                raise ValueError('frame must be orthonormal')
    det = (m[0][0]*(m[1][1]*m[2][2]-m[1][2]*m[2][1])
           -m[0][1]*(m[1][0]*m[2][2]-m[1][2]*m[2][0])
           +m[0][2]*(m[1][0]*m[2][1]-m[1][1]*m[2][0]))
    if not math.isfinite(det) or abs(det-1.0)>1e-8: raise ValueError('frame must be right-handed')
    return m
def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--metadata', required=True, type=Path, help='completed specimen metadata CSV')
    p.add_argument('--raw-root', required=True, type=Path, help='directory containing raw files')
    p.add_argument('--process', required=True, type=Path, help='exact canonical JSON process bytes from the target revision')
    p.add_argument('--origin', required=True, choices=['original_instrument_file','converted_measurement_file'])
    p.add_argument('--source-title', required=True)
    p.add_argument('--provenance-json', type=Path, help='optional JSON object to retain as unverified reference provenance (dataset version 2)')
    p.add_argument('--streams-json', type=Path, help='optional JSON array of additional unverified specimen stream declarations (dataset version 3)')
    p.add_argument('--output', required=True, type=Path, help='new output directory')
    a = p.parse_args()
    if not a.source_title.strip() or len(a.source_title.encode()) > 380 or any(ord(c)<32 for c in a.source_title): raise ValueError('invalid source title')
    process = read_bounded_file(a.process, 65536)
    if len(process) > 65536 or not isinstance(json.loads(process), dict): raise ValueError('process must be a JSON object at most 65536 bytes')
    metadata = read_bounded_file(a.metadata, 2*1024*1024)
    if len(metadata) > 2*1024*1024: raise ValueError('metadata too large')
    provenance = None
    if a.provenance_json is not None:
        provenance = read_bounded_file(a.provenance_json, 2*1024*1024)
        if not provenance or len(provenance)>2*1024*1024 or not isinstance(json.loads(provenance),dict): raise ValueError('provenance must be a JSON object at most 2 MiB')
    import io
    reader = csv.DictReader(io.StringIO(metadata.decode('utf-8-sig'), newline=''))
    if not reader.fieldnames or len(set(reader.fieldnames)) != len(reader.fieldnames) or not HEADERS.issubset(reader.fieldnames): raise ValueError('missing or duplicated metadata columns')
    rows = list(reader)
    if not 1 <= len(rows) <= 128: raise ValueError('expected 1 to 128 measured rows')
    root = a.raw_root.resolve(strict=True)
    if not root.is_dir(): raise ValueError('raw root must be a directory')
    if a.output.exists(): raise ValueError('output already exists')
    dataset_id = uuid.uuid4(); process_hash = sha(process); ids = set(); unique = {}; specimens = []; mapping = []
    parent = a.output.resolve().parent
    if not parent.is_dir(): raise ValueError('output parent must exist')
    with tempfile.TemporaryDirectory(prefix='.calibration-intake-', dir=parent) as temporary:
        stage=Path(temporary)/'package'; (stage/'raw').mkdir(parents=True)
        for row in rows:
            if None in row or any(v is None for v in row.values()): raise ValueError('malformed CSV row')
            label=row['specimen_id'].strip(); method=row['test_method'].strip()
            if not label or len(label.encode())>128 or any(ord(c)<32 for c in label) or label in ids or not method or len(method.encode())>512 or any(ord(c)<32 for c in method): raise ValueError('invalid, missing or duplicate specimen label or method')
            instrument=row['instrument_and_calibration'].strip()
            if instrument and (len(instrument.encode())>2048 or any(ord(c)<32 for c in instrument)): raise ValueError(f'{label}: invalid instrument description')
            ids.add(label)
            if row['test_status'].strip().lower() != 'measured': raise ValueError(f'{label}: test_status must be measured')
            relative=Path(row['raw_file_relative_path'].strip())
            if relative.is_absolute() or not relative.parts or '..' in relative.parts: raise ValueError(f'{label}: unsafe raw path')
            data=read_raw_file(root, relative, MAX_RAW); digest=sha(data)
            if len(data)==0 or len(data)>MAX_RAW or row['raw_file_sha256'].strip()!=digest: raise ValueError(f'{label}: raw SHA-256 mismatch')
            if digest not in unique:
                unique[digest]=len(data)
                if sum(unique.values()) > MAX_TOTAL: raise ValueError('raw dataset size limit exceeded')
                (stage/'raw'/digest).write_bytes(data)
            dims=[number(row,k,True) for k in ('length_m','width_m','thickness_m')]
            if any(x is None for x in dims) and any(x is not None for x in dims): raise ValueError(f'{label}: dimensions must all be provided or all blank')
            specimen_id=str(uuid.uuid5(dataset_id,label)); mapping.append({'label':label,'specimen_id':specimen_id,'raw_sha256':digest})
            specimens.append({'schema_version':1,'specimen_id':specimen_id,'process_sha256':process_hash,'measurement':{'digest':digest,'role':'raw_measurements','media_type':'application/octet-stream','bytes':len(data)},'origin':a.origin,'original_sha256':digest if a.origin=='original_instrument_file' else None,'source_title':a.source_title+' / '+label,'source_reference':None,'source_license':None,'test_method':method,'dimensions_m':None if dims[0] is None else dims,'mass_kg':number(row,'mass_kg',True),'specimen_to_material':frame(row),'specimen_age_s':number(row,'age_seconds'),'test_temperature_k':number(row,'test_temperature_k',True),'relative_humidity_fraction':number(row,'relative_humidity_fraction',maximum=1.0),'strain_rate_per_s':number(row,'strain_rate_per_s',True) if 'strain_rate_per_s' in row else None,'force_uncertainty_n':number(row,'force_uncertainty_n'),'displacement_uncertainty_m':number(row,'displacement_uncertainty_m'),'instrument_description':instrument or None,'conditioning_description':None,'known_issues':[]})
        streams=[]
        if a.streams_json is not None:
            stream_bytes=read_bounded_file(a.streams_json, 2*1024*1024)
            if not stream_bytes or len(stream_bytes)>2*1024*1024:raise ValueError('invalid stream declarations')
            declarations=json.loads(stream_bytes)
            if not isinstance(declarations,list) or not 1<=len(declarations)<=512:raise ValueError('invalid stream declarations')
            names=set();by_label={m['label']:m['specimen_id'] for m in mapping}
            for d in declarations:
                if not isinstance(d,dict) or set(d)!={'specimen_label','channel','raw_file_relative_path','sha256','origin','original_sha256'}:raise ValueError('invalid stream declaration')
                label=d['specimen_label'];channel=d['channel'];origin=d['origin'];original=d['original_sha256']
                if not isinstance(label,str) or label not in by_label or not isinstance(channel,str) or not channel.strip() or len(channel.encode())>128 or any(ord(c)<32 for c in channel) or (label,channel) in names or origin not in ('original_instrument_file','converted_measurement_file'):raise ValueError('invalid stream association')
                names.add((label,channel))
                if not isinstance(d['raw_file_relative_path'],str):raise ValueError('invalid stream path')
                relative=Path(d['raw_file_relative_path'])
                if relative.is_absolute() or not relative.parts or '..' in relative.parts:raise ValueError('unsafe stream path')
                data=read_raw_file(root, relative, MAX_RAW);h=sha(data)
                if len(data)==0 or len(data)>MAX_RAW or d['sha256']!=h or (original is not None and (not isinstance(original,str) or len(original)!=64 or any(c not in '0123456789abcdef' for c in original))) or (origin=='original_instrument_file' and original is not None and original!=h):raise ValueError('invalid stream digest')
                if h not in unique:
                    unique[h]=len(data)
                    if sum(unique.values())>MAX_TOTAL:raise ValueError('raw dataset size limit exceeded')
                    (stage/'raw'/h).write_bytes(data)
                streams.append({'specimen_id':by_label[label],'channel':channel,'measurement':{'digest':h,'role':'raw_measurements','media_type':'application/octet-stream','bytes':len(data)},'origin':origin,'original_sha256':original})
        mapping_bytes=(json.dumps({'metadata_sha256':sha(metadata),'process_sha256':process_hash,'specimens':mapping,'status':'prepared_unverified'},indent=2)+'\n').encode()
        documents=[]
        document_inputs=[('specimen_metadata_csv','text/csv',metadata),('specimen_label_mapping','application/json',mapping_bytes)]
        if provenance is not None: document_inputs.append(('reference_provenance_json','application/json',provenance))
        for role,media,data in document_inputs:
            digest=sha(data)
            if not data or len(data)>2*1024*1024 or digest in unique or digest==process_hash: raise ValueError('supporting document conflicts or exceeds size limit')
            unique[digest]=len(data)
            if sum(unique.values())>MAX_TOTAL: raise ValueError('dataset size limit exceeded')
            (stage/'raw'/digest).write_bytes(data)
            documents.append({'digest':digest,'role':role,'media_type':media,'bytes':len(data)})
        structured = 'strain_rate_per_s' in reader.fieldnames or any(k in reader.fieldnames for k in FRAME_HEADERS)
        dataset={'schema_version':3 if streams else (2 if provenance is not None or structured else 1),'dataset_id':str(dataset_id),'process':{'digest':process_hash,'role':'process_profile','media_type':'application/json','bytes':len(process)},'specimens':specimens,'supporting_documents':documents,'mapping_scheme':'gendesign_specimen_mapping_v2' if structured else 'gendesign_specimen_mapping_v1'}
        if streams:dataset['additional_streams']=streams
        (stage/'dataset.json').write_text(json.dumps(dataset,indent=2,allow_nan=False)+'\n',encoding='utf-8')
        (stage/'completed-metadata.csv').write_bytes(metadata); (stage/'process.json').write_bytes(process)
        (stage/'mapping.json').write_bytes(mapping_bytes)
        a.output.mkdir()
        for child in stage.iterdir():
            os.rename(child,a.output/child.name)
    print('Prepared unverified dataset. Run gendesign calibration-check, then register against the matching revision.')
if __name__=='__main__':
    try: main()
    except (OSError, ValueError, UnicodeError, json.JSONDecodeError) as e: raise SystemExit(f'Preparation failed: {e}')
