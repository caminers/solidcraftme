#!/usr/bin/env python3
"""Run the MFEM-native field comparison on the translated-prism bundle."""
import argparse
import os
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--bundle',type=Path,default=ROOT/'outputs/stage2-benchmarks/translated-prism-partition-final-20261027/bundle')
    p.add_argument('--mfem',type=Path,default=Path('/tmp/gendesign-mfem-cuboid-fields'))
    p.add_argument('--library',type=Path,default=Path('/tmp/stage2-mfem-build/libmfem.a'))
    p.add_argument('--archive',type=Path,default=Path('/tmp/stage2-mfem-4.10.tar.gz'))
    p.add_argument('--cli',type=Path,default=ROOT/'target/debug/gendesign')
    a=p.parse_args()
    if a.output.exists(): raise ValueError('DESTINATION_EXISTS')
    env=os.environ.copy();env['TMPDIR']=str(ROOT/'.work')
    with tempfile.TemporaryDirectory(prefix='translated-fields-',dir=ROOT/'.work') as d:
        directory=Path(d);(directory/'bundle-8').symlink_to(a.bundle.resolve(),target_is_directory=True)
        cmd=['python3',str(ROOT/'scripts/compare-cuboid-mfem-native-fields.py'),'--run',str(directory),'--divisions','8','--require-single-revision','--mfem',str(a.mfem.resolve()),'--mfem-library',str(a.library.resolve()),'--mfem-archive',str(a.archive.resolve()),'--cli',str(a.cli.resolve()),'--output',str(a.output.resolve())]
        subprocess.run(cmd,check=True,env=env,timeout=300)
if __name__=='__main__': main()
