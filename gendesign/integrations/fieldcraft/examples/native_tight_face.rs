//! Inspect a source B-rep face at tighter tessellation settings; no 3MF is made.
use std::{env,fs,time::Instant};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source required")?;let d=fieldcraft_geometry::open_design(&fs::read(path)?)?;
 if !d.errors.is_empty() || d.bodies.len()!=1{return Err("invalid design".into());}
 let b=&d.bodies[0];let tag=b.face_index("F2:side:a").ok_or("load face missing")?;
 let mut results=Vec::new();
 for tol in [0.0005,0.00025]{
  let start=Instant::now();let mesh=b.tessellate(tol)?;let mut count=0;let mut area=0.;let mut first=[0.;3];let mut maxz=0_f64;
  for (t,f) in mesh.triangles.iter().zip(&mesh.tri_face){if *f!=tag{continue;}let [a,b,c]=t.map(|i|mesh.positions[i as usize]);
   let u=[b[0]-a[0],b[1]-a[1],b[2]-a[2]];let v=[c[0]-a[0],c[1]-a[1],c[2]-a[2]];
   let n=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];let w=0.5*n.iter().map(|x|x*x).sum::<f64>().sqrt();
   if !w.is_finite()||w<=0.{return Err("invalid triangle".into());}area+=w;count+=1;
   for i in 0..3{first[i]+=w*(a[i]+b[i]+c[i])/3.;}maxz=maxz.max(a[2].abs()).max(b[2].abs()).max(c[2].abs());
  }
  if count==0||area<=0.{return Err("empty load face".into());}
  results.push(serde_json::json!({"tolerance_mm":tol,"triangles":count,"all_body_triangles":mesh.triangles.len(),"area_mm2":area,"centroid_mm":first.map(|x|x/area),"max_plane_deviation_mm":maxz,"elapsed_seconds":start.elapsed().as_secs_f64()}));
 }
 println!("{}",serde_json::json!({"face":"F2:side:a","face_index":tag,"all_faces":b.faces().iter().map(|f|f.name.clone()).collect::<Vec<_>>(),"results":results,"qualification":"research_only_unqualified"}));Ok(())
}
