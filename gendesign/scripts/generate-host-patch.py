#!/usr/bin/env python3
"""Record the effective, formatted integration against the verified source archive."""
from pathlib import Path
import argparse,difflib,hashlib,json,shutil,tarfile
import gendesign_source
ROOT=Path(__file__).resolve().parents[1]
REV='7591b9ff4822093d2040529072602266506ccfd0'
SHA='071dddd5f91184cc21bf1b2f4f84f9e6a12592e31774a3ad806ae1e8006c7011'
def main():
    p=argparse.ArgumentParser();p.add_argument('--archive',type=Path,required=True);p.add_argument('--host',type=Path,default=ROOT/'.work/solidcraft');a=p.parse_args();assert hashlib.sha256(a.archive.read_bytes()).hexdigest()==SHA
    host=a.host.resolve();overlay=ROOT/'integrations/solidcraft/overlay';patch=[];hashes={}
    names=set(json.loads((ROOT/'integrations/solidcraft/receipt.json').read_text()).get('effective_files',{}))
    with tarfile.open(a.archive) as archive:
        originals={m.name.split('/',1)[1]:m for m in archive if m.isfile() and '/' in m.name}
        for name,member in originals.items():
            current=host/name
            if current.is_file() and (name in names or current.suffix in ('.rs','.toml') or name in ('Cargo.lock','README.md','vendor/README.md','assets/icons/ui/design/requested_icons.txt','crates/look/icons/design/requested_icons.txt','xtask/app-geometry.txt')):
                before=archive.extractfile(member).read();after=current.read_bytes()
                if before!=after:
                    patch.extend(difflib.unified_diff(before.decode().splitlines(True),after.decode().splitlines(True),fromfile='a/'+name,tofile='b/'+name))
                    hashes[name]=hashlib.sha256(after).hexdigest()
        # Added host files are recorded by the receipt. A local overlay may seed
        # new entries, but published checkouts keep one authoritative host tree.
        names.update(str(p.relative_to(overlay)) for p in overlay.rglob('*') if p.is_file())
        for name in sorted(names-set(originals)):
            if not (host/name).is_file():
                continue
            after=(host/name).read_bytes()
            if (overlay/name).is_file():shutil.copyfile(host/name,overlay/name)
            patch.extend(difflib.unified_diff([],after.decode().splitlines(True),fromfile='/dev/null',tofile='b/'+name));hashes[name]=hashlib.sha256(after).hexdigest()
    out=ROOT/'integrations/solidcraft/stage-1.patch';out.write_text(''.join(patch))
    shutil.copyfile(host/'Cargo.lock',ROOT/'integrations/solidcraft/Cargo.lock')
    receipt={'gendesign_files':gendesign_source.hashes(),'host_commit':REV,'archive_sha256':SHA,'patch_sha256':hashlib.sha256(out.read_bytes()).hexdigest(),'effective_files':hashes}
    (ROOT/'integrations/solidcraft/receipt.json').write_text(json.dumps(receipt,indent=2,sort_keys=True)+'\n');print(f'Recorded {len(hashes)} effective files and {len(patch)} patch lines')
if __name__=='__main__':main()
