//! Experimental native-face meshing probe. No backend qualification or fallback.
use fieldcraft_geometry::FaceSurface;
use fieldcraft_mesh::{hex::{hex_mesh,HexOptions,Surface},size::UniformSize,surface::{BoundarySurface,SurfaceOptions}};
use std::{env,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source path missing")?;
 let design=fieldcraft_geometry::open_design(&fs::read(path)?)?;
 if !design.errors.is_empty() || design.bodies.len()!=1{return Err("invalid or ambiguous native design".into());}
 let body=&design.bodies[0];let tol=body.size()?*1e-3;let surface=body.tessellate(tol)?;
 let options=SurfaceOptions{weld_distance:surface.weld_distance,..Default::default()};
 let prepared=BoundarySurface::new(&surface.positions,&surface.triangles,&surface.tri_face,&options)?;
 let faces:Vec<_>=body.face_surfaces()?.into_iter().map(|f|f.map(|s|match s {
  FaceSurface::Plane{normal,point}=>Surface::Plane{normal,point},
  FaceSurface::Cylinder{origin,axis,radius}=>Surface::Cylinder{origin,axis,radius},
  FaceSurface::Cone{apex,axis,half_angle}=>Surface::Cone{apex,axis,half_angle},
  FaceSurface::Sphere{center,radius}=>Surface::Sphere{center,radius},
  FaceSurface::Torus{center,axis,major,minor}=>Surface::Torus{center,axis,major,minor},
 })).collect();
 let opts=HexOptions{chordal_tolerance:tol,max_elements:110_000,..Default::default()};
 let result=match hex_mesh(&prepared,&faces,&UniformSize(2.5),&opts){
  Ok(m)=>serde_json::json!({"status":"mesh_generated_unqualified","method":m.report.method.name(),"description":m.report.description,"nodes":m.nodes.len(),"elements":m.element_count(),"boundary_faces":m.boundary.len(),"min_scaled_jacobian":m.report.min_scaled_jacobian,"mean_scaled_jacobian":m.report.mean_scaled_jacobian,"volume_mm3":m.report.volume,"surface_volume_mm3":m.report.surface_volume}),
  Err(e)=>serde_json::json!({"status":"mesher_refused","error":e.to_string()}),
 };
 println!("{}",serde_json::json!({"native_body":body.name,"named_faces":body.faces().len(),"surface_triangles":surface.triangles.len(),"analytic_faces":faces.iter().filter(|x|x.is_some()).count(),"size_mm":2.5,"tolerance_mm":tol,"result":result,"unqualified":true}));Ok(())
}
