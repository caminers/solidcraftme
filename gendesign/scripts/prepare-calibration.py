#!/usr/bin/env python3
"""Create a configurable FDM measurement starter package; no testing is performed."""
import argparse,csv,hashlib,json,math
from pathlib import Path

def facets(gauge_length,gauge_width,grip_width,transition,grip_length,thickness,steps):
 half=gauge_length/2;end=half+transition+grip_length
 xs=[-end,-half-transition]+[-half-transition+transition*i/steps for i in range(1,steps+1)]
 xs += [half]+[half+transition*i/steps for i in range(1,steps+1)]+[end]
 def width(x):
  u=min(1.,max(0.,(abs(x)-half)/transition));return gauge_width+(grip_width-gauge_width)*(1-math.cos(math.pi*u))/2
 pts=[]
 for x in xs:
  w=width(x)/2;pts.extend([(x,-w,0.),(x,w,0.),(x,-w,thickness),(x,w,thickness)])
 tris=[]
 def quad(a,b,c,d):tris.extend([(a,b,c),(a,c,d)])
 for i in range(len(xs)-1):
  a=4*i;b=4*(i+1);quad(a,b,b+1,a+1);quad(a+2,a+3,b+3,b+2);quad(a,a+2,b+2,b);quad(a+1,b+1,b+3,a+3)
 quad(0,1,3,2);a=4*(len(xs)-1);quad(a,a+2,a+3,a+1)
 # Orient normals outwards; the station quads above wind inward.
 tris=[(a,c,b) for a,b,c in tris]
 lines=['solid generic_tensile_coupon_mm\n']
 for tri in tris:
  p,q,r=(pts[i] for i in tri);u=[q[j]-p[j] for j in range(3)];v=[r[j]-p[j] for j in range(3)];n=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];length=math.sqrt(sum(t*t for t in n));n=[t/length for t in n]
  lines.append('  facet normal '+ ' '.join(f'{t:.9g}' for t in n)+'\n    outer loop\n')
  for point in (p,q,r):lines.append('      vertex '+' '.join(f'{x:.9g}' for x in point)+'\n')
  lines.append('    endloop\n  endfacet\n')
 lines.append('endsolid generic_tensile_coupon_mm\n');return ''.join(lines).encode(),{'length_mm':2*end,'gauge_length_mm':gauge_length,'gauge_width_mm':gauge_width,'grip_width_mm':grip_width,'transition_length_mm':transition,'grip_length_each_mm':grip_length,'thickness_mm':thickness,'transition_segments':steps}

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--gauge-length-mm',type=float,default=40);p.add_argument('--gauge-width-mm',type=float,default=10);p.add_argument('--grip-width-mm',type=float,default=20);p.add_argument('--transition-mm',type=float,default=20);p.add_argument('--grip-length-mm',type=float,default=20);p.add_argument('--thickness-mm',type=float,default=4);p.add_argument('--replicates',type=int,default=5);a=p.parse_args()
 values=[a.gauge_length_mm,a.gauge_width_mm,a.grip_width_mm,a.transition_mm,a.grip_length_mm,a.thickness_mm]
 if any(not math.isfinite(x) or x<=0 or x>1000 for x in values) or a.grip_width_mm<a.gauge_width_mm or not 2<=a.replicates<=50:p.error('dimensions must be finite positive <=1000 mm, grip at least gauge width, replicates 2..50')
 geometry,dimensions=facets(*values,steps=12);a.output.mkdir(parents=True,exist_ok=False)
 (a.output/'generic-tensile-coupon-mm.stl').write_bytes(geometry)
 recipe={'schema_version':1,'status':'unmeasured_template','printer':{'manufacturer':None,'model':None,'firmware':None,'machine_calibration':None},'filament':{'manufacturer':None,'material':None,'grade':None,'batch':None,'diameter_mm':None,'drying_and_storage':None},'slicer':{'name':None,'version':None,'effective_profile_sha256':None},'process':{'nozzle_diameter_mm':None,'layer_height_mm':None,'extrusion_width_mm':None,'wall_count':None,'top_bottom_layers':None,'infill_pattern':None,'infill_fraction':None,'raster_sequence':None,'nozzle_temperature_c':None,'bed_temperature_c':None,'enclosure_temperature_c':None,'print_speed_mm_s':None,'cooling':None,'other_settings':None},'test_conditions':{'temperature_k':None,'relative_humidity_fraction':None,'specimen_age_s':None,'strain_rate_per_s':None,'fixture_and_instrument':None,'uncertainty_method':None},'notes':'Null means not supplied. Complete and freeze the exact recipe; this is not a calibrated profile.'}
 (a.output/'recipe-template.json').write_text(json.dumps(recipe,indent=2)+'\n')
 with (a.output/'specimen-plan.csv').open('w',newline='') as f:
  w=csv.writer(f);w.writerow(['specimen_id','test_mode','material_axis_or_plane','replicate','independent_print_batch','build_orientation','raster_orientation','specimen_geometry','status','notes'])
  for mode,axis in [('tension','1'),('tension','2'),('tension','3'),('shear','12'),('shear','23'),('shear','31')]:
   for i in range(1,a.replicates+1):w.writerow([f'{mode}-{axis}-{i:02}',mode,axis,i,'','','','generic tensile coupon; confirm fixture and standard' if mode=='tension' else 'select appropriate shear specimen and rig','planned',''])
 with (a.output/'specimen-metadata-template.csv').open('w',newline='') as f:
  csv.writer(f).writerow(['specimen_id','print_batch','filament_batch','position_on_build_plate','material_axis_in_specimen_coordinates','print_started_utc','test_started_utc','age_seconds','length_m','width_m','thickness_m','mass_kg','test_temperature_k','relative_humidity_fraction','test_method','instrument_and_calibration','force_uncertainty_n','displacement_uncertainty_m','raw_file_relative_path','raw_file_sha256','test_status','observations','strain_rate_per_s']+[f'specimen_to_material_{i}{j}' for i in range(1,4) for j in range(1,4)])
 with (a.output/'raw-series-template.csv').open('w',newline='') as f:csv.writer(f).writerow(['time_s','force_n','axial_displacement_m','axial_strain','transverse_strain','shear_strain','notes'])
 (a.output/'LAB-HANDOFF.md').write_bytes((Path(__file__).resolve().parents[1]/'calibration/starter/LAB-HANDOFF.md').read_bytes())
 (a.output/'README.md').write_text('''# Calibration measurement starter\n\nFor a concise collection request to give an operator or laboratory, use [LAB-HANDOFF.md](LAB-HANDOFF.md).\n\nThis package contains no measurements. The generic tensile coupon is an editable engineering starting point, not an ASTM/ISO-certified specimen. Confirm its geometry, grip and extensometer setup with your test method and laboratory; choose a suitable separate specimen and rig for each shear mode. STL coordinates are millimetres and SolidCraft is Z-up.\n\n1. Complete and freeze `recipe-template.json`, preserving the original slicer project and effective profile. Record missing conditions as unknown rather than guessing.\n2. Use `specimen-plan.csv` as a pilot matrix: three principal tensile and three shear modes. Decide the required sample count from a pilot and uncertainty target; distribute specimens across independent print batches. Do not infer axis orientation from an STL name.\n3. Orient the tensile coupon in the slicer so its long axis is material axis 1, 2, or 3 as appropriate; record the full build and raster axes for each specimen. Use a suitable shear-specific geometry, loading method and rig for the shear rows. Never use the generic tensile shape as an automatic shear standard.\n4. Measure dimensions and mass. Record specimen ID, actual orientation, conditioning, age, environment, fixture, instrument calibration and uncertainty in `specimen-metadata-template.csv`.\n5. Preserve the instrument's original raw files, with units and acquisition settings; do not overwrite or resample them. Record a SHA-256 hash for each. `raw-series-template.csv` is an optional data dictionary for derived exports, not a replacement for the original.\n6. Record axial and lateral strain where needed for Poisson ratios and appropriate shear measurements for G12, G23 and G31. Three tensile moduli alone cannot establish all nine elastic constants. Label estimates and missing data; hold out independent printed parts for later validation.\n7. Keep these files and raw observations as an immutable dataset. Predictions for another machine, recipe, batch, temperature or rate require a separate applicability check. No strength, fatigue, creep or part safety claim follows from this package.\n\nFor an unverified pilot shear regression of caller-normalized engineering shear strain and shear stress, consult the repository's `calibration/starter/README.md` and the `gendesign calibration-fit-shear` command. The shear method, stress conversion, axes, selected window and source data require independent review.\n''')
 manifest={'schema_version':1,'created_by':'gendesign calibration package generator','status':'unmeasured_template','geometry_is_standard_certified':False,'units':'STL coordinates mm; metadata and raw-series templates SI','tensile_geometry':dimensions,'replicates_per_mode':a.replicates,'files_sha256':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(a.output.iterdir()) if p.is_file()}}
 (a.output/'manifest.json').write_text(json.dumps(manifest,indent=2,sort_keys=True)+'\n');print(json.dumps({'output':str(a.output),'planned_specimens':a.replicates*6,'stl_sha256':manifest['files_sha256']['generic-tensile-coupon-mm.stl'],'status':manifest['status']},indent=2))
if __name__=='__main__':main()
