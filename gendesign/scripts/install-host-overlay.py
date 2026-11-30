#!/usr/bin/env python3
"""Install the pinned SolidCraft integration into a new, empty destination."""
import argparse,hashlib,json,os,subprocess,tarfile,tempfile
from pathlib import Path
import gendesign_source
ROOT=Path(__file__).resolve().parents[1]
REV='7591b9ff4822093d2040529072602266506ccfd0'
ARCHIVE_SHA256='071dddd5f91184cc21bf1b2f4f84f9e6a12592e31774a3ad806ae1e8006c7011'
PATCH=ROOT/'integrations/solidcraft/stage-1.patch'
RECEIPT=ROOT/'integrations/solidcraft/receipt.json'
sha=lambda data:hashlib.sha256(data).hexdigest()
def safe_path(name):
    path=Path(name)
    if not name or path.is_absolute() or any(part in ('.','..') for part in path.parts) or path.as_posix()!=name:raise ValueError('INTEGRATION_PATH_INVALID')
    return path

def receipt_and_patch(archive):
    if archive.is_symlink() or not archive.is_file() or sha(archive.read_bytes())!=ARCHIVE_SHA256:raise ValueError('PINNED_ARCHIVE_MISMATCH')
    patch=PATCH.read_bytes();receipt=json.loads(RECEIPT.read_bytes())
    if receipt.get('host_commit')!=REV or receipt.get('archive_sha256')!=ARCHIVE_SHA256 or receipt.get('patch_sha256')!=sha(patch):raise ValueError('INTEGRATION_RECEIPT_MISMATCH')
    if not isinstance(receipt.get('effective_files'),dict) or not receipt['effective_files']:raise ValueError('INTEGRATION_RECEIPT_INVALID')
    if not isinstance(receipt.get('gendesign_files'),dict) or not receipt['gendesign_files']:raise ValueError('GENDESIGN_RECEIPT_INVALID')
    for name,digest in {**receipt['effective_files'],**receipt['gendesign_files']}.items():
        safe_path(name)
        if not isinstance(digest,str) or len(digest)!=64 or any(c not in '0123456789abcdef' for c in digest):raise ValueError('INTEGRATION_RECEIPT_INVALID')
    return receipt,patch

def verify(host,receipt):
    if host.is_symlink() or not host.is_dir():raise ValueError('HOST_DIRECTORY_INVALID')
    for name,expected in receipt['effective_files'].items():
        rel=safe_path(name);path=host/rel
        if path.is_symlink() or any((host/Path(*rel.parts[:i])).is_symlink() for i in range(1,len(rel.parts))) or not path.is_file() or sha(path.read_bytes())!=expected:raise ValueError('INTEGRATION_FILE_MISMATCH: '+name)
    if (host/'gendesign').is_symlink():raise ValueError('GENDESIGN_SOURCE_MISMATCH: directory')
    for name,expected in receipt['gendesign_files'].items():
        rel=safe_path(name);path=host/'gendesign'/rel
        if path.is_symlink() or any((host/'gendesign'/Path(*rel.parts[:i])).is_symlink() for i in range(1,len(rel.parts))) or not path.is_file() or sha(path.read_bytes())!=expected:raise ValueError('GENDESIGN_SOURCE_MISMATCH: '+name)
    for name in ('Cargo.lock','stage-1.patch','receipt.json'):
        rel=Path('integrations/solidcraft')/name;path=host/'gendesign'/rel
        if path.is_symlink() or any((host/'gendesign'/Path(*rel.parts[:i])).is_symlink() for i in range(1,len(rel.parts))) or not path.is_file() or path.read_bytes()!=(ROOT/rel).read_bytes():raise ValueError('GENDESIGN_INTEGRATION_METADATA_MISMATCH: '+name)
    if (host/'Cargo.lock').read_bytes()!=(ROOT/'integrations/solidcraft/Cargo.lock').read_bytes():raise ValueError('INTEGRATION_LOCK_MISMATCH')
    return len(receipt['effective_files'])

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--archive',type=Path,required=True);p.add_argument('--host',type=Path,default=ROOT/'.work/solidcraft');p.add_argument('--verify-only',action='store_true');a=p.parse_args()
    receipt,patch=receipt_and_patch(a.archive);host=a.host.absolute()
    if a.verify_only:
        count=verify(host,receipt);print(json.dumps({'status':'integration_files_match_not_authenticated','host':str(host),'files':count,'patch_sha256':sha(patch)}));return
    if host.exists() or host.is_symlink():raise ValueError('DESTINATION_EXISTS: choose a new host directory')
    if not host.parent.is_dir():raise ValueError('DESTINATION_PARENT_MISSING')
    with tempfile.TemporaryDirectory(prefix='.solidcraft-install-',dir=host.parent) as td:
        stage=Path(td)/'source';stage.mkdir()
        with tarfile.open(a.archive) as source:
            prefix=f'solidcraft-{REV}/';members=[]
            for member in source.getmembers():
                if member.name.rstrip('/')==prefix.rstrip('/'):continue
                if not member.name.startswith(prefix):raise ValueError('ARCHIVE_ROOT_INVALID')
                member.name=member.name[len(prefix):]
                if member.name:members.append(member)
            source.extractall(stage,members=members,filter='data')
        result=subprocess.run(['patch','--batch','--forward','--fuzz=0','-p1','-d',str(stage)],input=patch,capture_output=True)
        if result.returncode:raise ValueError('PATCH_APPLY_FAILED: '+result.stderr.decode(errors='replace')[-1000:])
        gendesign_source.export(stage/'gendesign',include_integration=True)
        count=verify(stage,receipt)
        # Destination must not be modified concurrently by another process.
        if host.exists() or host.is_symlink():raise ValueError('DESTINATION_EXISTS')
        os.rename(stage,host)
    print(json.dumps({'status':'pinned_integration_installed','host':str(host),'files':count,'archive_sha256':ARCHIVE_SHA256,'patch_sha256':sha(patch)}))
if __name__=='__main__':
    try:main()
    except (OSError,ValueError,KeyError,TypeError,json.JSONDecodeError,tarfile.TarError) as e:raise SystemExit('SolidCraft installation failed: '+str(e))
