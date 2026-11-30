#!/usr/bin/env python3
"""Create an isolated, experimental FieldCraft geometry compatibility workspace.

Requires the already pinned release source and host checkout. No product checkout
is modified. The caller supplies a fresh destination and an offline Cargo cache.
"""
import argparse,shutil,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];SOURCE=ROOT/'.work/fieldcraft-v070';HOST=ROOT/'.work/solidcraft';PATCH=ROOT/'integrations/fieldcraft/host-geometry-experiment.patch'
def main():
 p=argparse.ArgumentParser();p.add_argument('destination',type=Path);p.add_argument('--engine',action='store_true');a=p.parse_args();dest=a.destination.resolve()
 if dest.exists():raise SystemExit('destination already exists')
 shutil.copytree(SOURCE,dest);manifest=dest/'Cargo.toml';s=manifest.read_text();oldrev='b1695873f5d0031f51a8d5e7ec036fced6f000e2';s=s.replace('members = ["crates/*", "apps/*", "xtask"]','members = ["crates/geometry", "crates/model", "crates/engine"]' if a.engine else 'members = ["crates/geometry", "crates/model"]')
 for name in ('geom','kernel','doc','io','engine'):
  old=f'solidcraft-{name} = {{ git = "https://github.com/bherbruck/solidcraft", rev = "{oldrev}" }}';new=f'solidcraft-{name} = {{ path = "{HOST}/crates/{name}" }}'
  if old not in s:raise RuntimeError('unexpected FieldCraft dependency')
  s=s.replace(old,new)
 for name in ('truck-shapeops','truck-stepio','truck-meshalgo','matext4cgmath','egui-wgpu'):
  old=f'{name} = {{ git = "https://github.com/bherbruck/solidcraft", rev = "{oldrev}" }}';new=f'{name} = {{ path = "{HOST}/vendor/{name}" }}'
  if old not in s:raise RuntimeError('unexpected FieldCraft patch')
  s=s.replace(old,new)
 s=s.replace('[patch.crates-io]\n',f'[patch.crates-io]\ntruck-geometry = {{ path = "{HOST}/vendor/truck-geometry" }}\n')
 # This UI dependency is outside the trimmed geometry-only workspace.
 s='\n'.join(line for line in s.split('\n') if not line.startswith('craft-ui = '));manifest.write_text(s)
 subprocess.run(['patch','--batch','-p1','-i',str(PATCH)],cwd=dest,check=True)
 examples=dest/'crates/geometry/examples';examples.mkdir(exist_ok=True)
 for name in ('open_host.rs','native_hex_probe.rs','native_octree_probe.rs','native_partition_probe.rs','native_cells_probe.rs','native_middle_reference.rs','native_middle_reference_fine.rs','native_fillet_volume.rs','host_export_qualities.rs','native_tight_face.rs','host_tight_raw_3mf.rs','host_tight_welded_3mf.rs'):shutil.copy2(ROOT/'integrations/fieldcraft/examples'/name,examples/name)
 geom=dest/'crates/geometry/Cargo.toml';geom.write_text(geom.read_text()+'\n[dev-dependencies]\nfieldcraft-mesh = { path = "../mesh" }\nquick-xml-host = { package = "quick-xml", version = "0.41" }\n')
 support=examples/'support';support.mkdir(exist_ok=True)
 source=(HOST/'crates/io/src/threemf.rs').read_text();needle='use quick_xml::Reader;'
 if source.count(needle)!=1:raise RuntimeError('unexpected host 3MF source')
 (support/'host_threemf.rs').write_text(source.replace(needle,'use quick_xml_host as quick_xml;\n'+needle))
 if a.engine:
  update=dest/'crates/update/Cargo.toml';update.write_text(update.read_text().split('[dev-dependencies]')[0]);engine=dest/'crates/engine/examples';engine.mkdir(exist_ok=True);
  for name in ('native_plan_probe.rs','native_ogrid_probe.rs','native_ogrid_apply.rs','native_ogrid_capture.rs','native_ogrid_mirror.rs','native_transition_preview.rs','native_transition_apply.rs','native_transition_merge.rs','native_lower_preview.rs','native_lower_apply.rs','native_ogrid_fillet_refine.rs','native_fillet_partition.rs','native_fillet_cell.rs','native_fillet_seed.rs','native_fillet_seed_roi.rs'):shutil.copy2(ROOT/'integrations/fieldcraft/examples'/name,engine/name)
 print('Prepared:',dest);print('Run cargo check --offline -p fieldcraft-geometry and cargo run --offline -p fieldcraft-geometry --example open_host -- PATH from that directory.')
if __name__=='__main__':main()
