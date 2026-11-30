#!/usr/bin/env python3
"""Check fresh host integration identities and no-clobber refusal."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];INSTALL=ROOT/'scripts/install-host-overlay.py';HOST=ROOT/'.work/solidcraft-current-install-check-20261027';ARCHIVE=Path('/tmp/stage1-solidcraft.tar.gz');OUT=ROOT/'outputs/stage2-benchmarks/current-host-install-integrity-20261027.json'
parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--host',type=Path,default=HOST);parser.add_argument('--archive',type=Path,default=ARCHIVE);parser.add_argument('--output',type=Path,default=OUT);args=parser.parse_args();HOST=args.host.resolve();ARCHIVE=args.archive.resolve();OUT=args.output.resolve()
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def run(args):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=90)
base=['python3',INSTALL,'--archive',ARCHIVE,'--host',HOST]
ok=run(base+['--verify-only']);assert ok.returncode==0,ok.stderr
sentinel=HOST/'.installer-no-clobber-test';sentinel.write_text('preserve');again=run(base);assert again.returncode and 'DESTINATION_EXISTS' in again.stderr and sentinel.read_text()=='preserve';sentinel.unlink()
with tempfile.TemporaryDirectory(dir=ROOT/'.work') as td:
 temp=Path(td);bad=temp/'invalid-archive';bad.write_text('invalid archive');dest=temp/'nonexistent-invalid-install';assert not dest.exists()
 mismatch=run(['python3',INSTALL,'--archive',bad,'--host',dest]);assert mismatch.returncode and 'PINNED_ARCHIVE_MISMATCH' in mismatch.stderr and not dest.exists()
file=HOST/'crates/engine/src/cmd/study.rs';original=file.read_bytes()
try:
 file.write_bytes(original+b'\n// corruption check\n');bad=run(base+['--verify-only']);assert bad.returncode and 'INTEGRATION_FILE_MISMATCH' in bad.stderr
finally:file.write_bytes(original)
assert run(base+['--verify-only']).returncode==0
source=HOST/'gendesign/crates/contracts/src/lib.rs';original=source.read_bytes()
try:
 source.write_bytes(original+b'\n// corruption check\n');bad=run(base+['--verify-only']);assert bad.returncode and 'GENDESIGN_SOURCE_MISMATCH' in bad.stderr
finally:source.write_bytes(original)
linked=HOST/'gendesign';saved=HOST/'.gendesign-source-control';linked.rename(saved)
try:
 linked.symlink_to(saved, target_is_directory=True);bad=run(base+['--verify-only']);assert bad.returncode and 'GENDESIGN_SOURCE_MISMATCH' in bad.stderr
finally:
 if linked.is_symlink():linked.unlink()
 saved.rename(linked)
assert run(base+['--verify-only']).returncode==0
receipt=json.loads((ROOT/'integrations/solidcraft/receipt.json').read_bytes());record={'status':'passed','host_commit':receipt['host_commit'],'archive_sha256':sha(ARCHIVE),'integration_receipt_sha256':sha(ROOT/'integrations/solidcraft/receipt.json'),'patch_sha256':sha(ROOT/'integrations/solidcraft/stage-1.patch'),'installer_sha256':sha(INSTALL),'script_sha256':sha(Path(__file__)),'effective_files':len(receipt['effective_files']),'verified_fresh_install':True,'existing_host_untouched':True,'wrong_archive_refused':True,'modified_integrated_file_refused':True,'gendesign_source_files':len(receipt['gendesign_files']),'modified_gendesign_source_refused':True,'gendesign_directory_symlink_refused':True,'limitations':['same-host pinned source and integration; not authenticated beyond local hashes','verification covers the receipt-listed integration files, not all source files or dependencies','no live socket, interactive desktop or Stage 2 qualification']}
with OUT.open('x') as f:json.dump(record,f,indent=2);f.write('\n')
print(json.dumps(record,indent=2))
