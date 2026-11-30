//! Separate native-tessellation octree research probe; no production fallback.
use fieldcraft_mesh::{octree::{octree_hex_mesh,OctreeOptions},quality::{element_quality,Metric},size::UniformSize,surface::{BoundarySurface,SurfaceOptions}};
use fieldcraft_model::ElementKind;
use std::{env,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let args:Vec<_>=env::args().collect();if args.len()!=3{return Err("source and output paths required".into());}
 let design=fieldcraft_geometry::open_design(&fs::read(&args[1])?)?;
 if !design.errors.is_empty() || design.bodies.len()!=1{return Err("invalid or ambiguous native design".into());}
 let body=&design.bodies[0];let tol=0.02;let surface=body.tessellate(tol)?;
 let prepared=BoundarySurface::new(&surface.positions,&surface.triangles,&surface.tri_face,&SurfaceOptions{weld_distance:surface.weld_distance,..Default::default()})?;
 let opts=OctreeOptions{max_elements:110_000,..Default::default()};let m=octree_hex_mesh(&prepared,&UniformSize(2.5),&opts)?;
 let mut marked=0;let mut max_ratio=0_f64;let mut minimum=1_f64;
 for cell in &m.hexes {
  let xyz=cell.map(|i|m.nodes[i as usize]);let q=element_quality(ElementKind::Hex8,&xyz)?;
  let j=q.get(Metric::ScaledJacobian).ok_or("missing Jacobian metric")?;let ratio=q.get(Metric::EdgeRatio).ok_or("missing edge metric")?;
  minimum=minimum.min(j);max_ratio=max_ratio.max(ratio);if j<0.3 || ratio>10. {marked+=1;}
 }
 let boundary:Vec<_>=m.boundary.iter().map(|f|serde_json::json!({"element":f.element,"face":f.face,"brep_face":f.brep_face})).collect();
 let output=serde_json::json!({"qualification":"research_only_unqualified","size_mm":2.5,"tessellation_tolerance_mm":tol,"source_triangles":surface.triangles.len(),"face_names":body.faces().iter().map(|f|f.name.clone()).collect::<Vec<_>>(),"nodes_mm":m.nodes,"cells":m.hexes,"boundary":boundary,"quality":{"min_scaled_jacobian":minimum,"max_edge_ratio":max_ratio,"marked":marked},"volume_mm3":m.report.volume,"surface_volume_mm3":m.report.surface_volume,"boundary_distance_mm":m.report.boundary_distance,"attempts":m.report.attempts,"retries":m.report.retries});
 fs::write(&args[2],serde_json::to_vec(&output)?)?;
 println!("{}",serde_json::json!({"nodes":output["nodes_mm"].as_array().map_or(0,Vec::len),"elements":output["cells"].as_array().map_or(0,Vec::len),"quality":output["quality"],"boundary_distance_mm":output["boundary_distance_mm"],"qualification":"research_only_unqualified"}));Ok(())
}
