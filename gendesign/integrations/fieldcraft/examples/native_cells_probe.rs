//! Prescribed, in-memory native partition and conforming-cell mesher research probe.
use fieldcraft_geometry::{FaceSurface,partition::Cut};
use fieldcraft_mesh::{hex::{hex_mesh,hex_mesh_cells,hex_mesh_swept_cells,Cell,HexOptions,Surface},quality::{element_quality,Metric},size::UniformSize,surface::{BoundarySurface,SurfaceOptions}};
use std::{env,fs};
fn surface(s:FaceSurface)->Surface{match s{
 FaceSurface::Plane{normal,point}=>Surface::Plane{normal,point},FaceSurface::Cylinder{origin,axis,radius}=>Surface::Cylinder{origin,axis,radius},FaceSurface::Cone{apex,axis,half_angle}=>Surface::Cone{apex,axis,half_angle},FaceSurface::Sphere{center,radius}=>Surface::Sphere{center,radius},FaceSurface::Torus{center,axis,major,minor}=>Surface::Torus{center,axis,major,minor},
}}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source path required")?;let d=fieldcraft_geometry::open_design(&fs::read(path)?)?;if !d.errors.is_empty()||d.bodies.len()!=1{return Err("native design invalid".into());}
 let reference=d.bodies[0].measure()?.volume;
 let cuts=[Cut{name:"x10".into(),point:[10.,0.,0.],normal:[1.,0.,0.],bodies:vec!["Bracket".into()]},Cut{name:"zminus9".into(),point:[0.,0.,-9.],normal:[0.,0.,1.],bodies:vec!["Bracket".into()]},Cut{name:"ymiddle".into(),point:[0.,-30.,0.],normal:[0.,1.,0.],bodies:vec!["Bracket".into()]}];
 let partition=d.partitioned(&cuts)?;let errors:Vec<_>=partition.errors.iter().map(|e|serde_json::json!({"feature":e.feature,"message":e.message,"bodies":e.bodies})).collect();let reports:Vec<_>=partition.cuts.iter().map(|c|serde_json::json!({"name":c.name,"split":c.split,"faces":c.faces,"warnings":c.warnings})).collect();
 let mut cells=Vec::new();let mut sum=0.;for b in &partition.bodies{let v=b.measure()?.volume;sum+=v;cells.push(serde_json::json!({"name":b.name,"volume_mm3":v,"faces":b.faces().iter().map(|f|serde_json::json!({"name":f.name,"exact":f.exact})).collect::<Vec<_>>() }));}
 let mut outcomes=serde_json::json!({"status":"not_run_cut_errors"});
 if errors.is_empty(){
  let tol=d.bodies[0].size()?*1e-3;let mut boundaries=Vec::new();let mut face_surfaces=Vec::new();
  for b in &partition.bodies{let mesh=b.tessellate(tol)?;let opts=SurfaceOptions{weld_distance:mesh.weld_distance,..Default::default()};boundaries.push(BoundarySurface::new(&mesh.positions,&mesh.triangles,&mesh.tri_face,&opts)?);face_surfaces.push(b.face_surfaces()?.into_iter().map(|f|f.map(surface)).collect::<Vec<_>>());}
  let inputs:Vec<_>=partition.bodies.iter().zip(&boundaries).zip(&face_surfaces).map(|((b,s),f)|Cell{name:&b.name,surface:s,faces:f}).collect();
  let opts=HexOptions{chordal_tolerance:tol,max_elements:110_000,..Default::default()};
  let convert=|m:fieldcraft_mesh::Result<fieldcraft_mesh::hex::CellsMesh>|match m{Ok(x)=>serde_json::json!({"status":"unqualified_mesh","method":x.mesh.report.method.name(),"nodes":x.mesh.nodes.len(),"elements":x.mesh.element_count(),"interfaces":x.interfaces,"min_scaled_jacobian":x.mesh.report.min_scaled_jacobian,"volume_mm3":x.mesh.report.volume}),Err(e)=>serde_json::json!({"status":"refused","error":e.to_string()})};
  let mapped=convert(hex_mesh_cells(&inputs,&UniformSize(2.5),&opts));let swept=convert(hex_mesh_swept_cells(&inputs,&UniformSize(2.5),&opts));
  let individual:Vec<_>=inputs.iter().map(|cell| match hex_mesh(cell.surface,cell.faces,&UniformSize(2.5),&opts){
   Ok(m)=>{let mut max_ratio=0_f64;let mut marked=0;for i in 0..m.element_count(){if let Some(conn)=m.element(i){let coords:Vec<_>=conn.iter().map(|n|m.nodes[*n as usize]).collect();if let Ok(q)=element_quality(m.kind,&coords){let ratio=q.get(Metric::EdgeRatio).unwrap_or(f64::INFINITY);let jac=q.get(Metric::ScaledJacobian).unwrap_or(-1.);max_ratio=max_ratio.max(ratio);if jac<0.3 || ratio>10. {marked+=1;}}else{marked+=1;}}}serde_json::json!({"cell":cell.name,"status":"unqualified_mesh","method":m.report.method.name(),"nodes":m.nodes.len(),"elements":m.element_count(),"min_scaled_jacobian":m.report.min_scaled_jacobian,"max_edge_ratio":max_ratio,"marked":marked,"volume_mm3":m.report.volume,"surface_volume_mm3":m.report.surface_volume})},
   Err(e)=>serde_json::json!({"cell":cell.name,"status":"refused","error":e.to_string()}),
  }).collect();
  outcomes=serde_json::json!({"mapped":mapped,"swept":swept,"individual":individual,"interfaces_qualified":false});
 }
 println!("{}",serde_json::json!({"qualification":"research_only_unqualified","cuts":reports,"errors":errors,"cells":cells,"native_volume_mm3":reference,"cell_volume_mm3":sum,"relative_volume_difference":(reference-sum).abs()/reference.abs(),"meshing":outcomes}));Ok(())
}
