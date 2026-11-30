#!/usr/bin/env python3
"""Record local bundled SQLite identity and build evidence; not an advisory scan."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT=Path(__file__).resolve().parents[1]
OFFICIAL_SHA3='44fd61b9f93b4155105cb2d80c957ae6c64a8b5bd6ed51a4992f0dbd438e4e11'
OFFICIAL_SOURCE='2026-06-03 19:12:13 d6e03d8c777cfa2d35e3b60d8ec3e0187f3e9f99d8e2ee9cac695fd6fcdf1a24'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vendor',type=Path,required=True);p.add_argument('--probe',type=Path,required=True);p.add_argument('--cli',type=Path,required=True);p.add_argument('--build-output',type=Path,required=True);a=p.parse_args()
    source=a.vendor/'sqlite3/sqlite3.c';header=a.vendor/'sqlite3/sqlite3.h';build=a.vendor/'build.rs';license_file=a.vendor/'LICENSE'
    source_sha3=hashlib.sha3_256(source.read_bytes()).hexdigest()
    runtime=json.loads(subprocess.run([str(a.probe)],capture_output=True,text=True,check=True).stdout)
    build_output=a.build_output.read_text();ldd=subprocess.run(['ldd',str(a.cli)],capture_output=True,text=True,check=True).stdout
    features=subprocess.run(['cargo','tree','--locked','--offline','-e','features','-i','libsqlite3-sys','-p','gendesign-cli'],cwd=ROOT,capture_output=True,text=True,check=True).stdout
    passed=(source_sha3==OFFICIAL_SHA3 and runtime['sqlite_version']=='3.53.2' and runtime['sqlite_source_id']==OFFICIAL_SOURCE and 'cargo:rustc-link-lib=static=sqlite3' in build_output and 'libsqlite3.so' not in ldd and 'libsqlite3-sys feature "bundled"' in features)
    report={'date':'2026-10-26','sqlite_version':runtime['sqlite_version'],'sqlite_source_id':runtime['sqlite_source_id'],'sqlite_amalgamation_sha3_256':source_sha3,'official_release_sha3_256':OFFICIAL_SHA3,'official_release_page':'https://sqlite.org/changes.html','official_copyright_page':'https://www.sqlite.org/copyright.html',
            'source_sha3_matches_official_release':source_sha3==OFFICIAL_SHA3,'wrapper_license_declaration':'MIT','runtime_compile_options':runtime['compile_options'],'cargo_feature_tree':features,'build_output_static_link': 'cargo:rustc-link-lib=static=sqlite3' in build_output,'cli_ldd':ldd,
            'sha256':{str(x):sha(x) for x in [source,header,build,license_file,a.probe,a.cli,a.build_output,ROOT/'Cargo.lock',ROOT/'crates/service/examples/sqlite_build_info.rs',Path(__file__)]},
            'passed':passed,'limitations':['probe executable and CLI are separate binaries built from the same locked dependency graph','build environment and linked artifact may change; Cargo features alone do not prove runtime linkage','SQLite release history lists newer versions; vulnerability and applicability assessment not performed','no audit of other dependency sources, system libraries, distribution notices or advisory database']}
    (ROOT/'outputs/stage2-benchmarks/sqlite-build-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
