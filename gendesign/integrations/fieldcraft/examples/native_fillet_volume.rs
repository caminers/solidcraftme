//! Partition volume sensitivity, from independently summed tessellated surfaces.
use fieldcraft_geometry::{partition::Cut,SurfaceMesh};
use std::{env,fs};
fn stats(m:&SurfaceMesh)->serde_json::Value{
 let mut v=0.0;let mut area=[0.0_f64;3];
 for t in &m.triangles {let [a,b,c]=t.map(|i|m.positions[i as usize]);
  let cross=[(b[1]-a[1])*(c[2]-a[2])-(b[2]-a[2])*(c[1]-a[1]),(b[2]-a[2])*(c[0]-a[0])-(b[0]-a[0])*(c[2]-a[2]),(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])];
  for i in 0..3{area[i]+=cross[i]*0.5;}
  v+=(a[0]*(b[1]*c[2]-b[2]*c[1])+a[1]*(b[2]*c[0]-b[0]*c[2])+a[2]*(b[0]*c[1]-b[1]*c[0]))/6.0;
 }
 serde_json::json!({"signed_volume_mm3":v,"area_vector_mm2":area,"triangles":m.triangles.len()})
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source path required")?;let d=fieldcraft_geometry::open_design(&fs::read(path)?)?;
 if !d.errors.is_empty()||d.bodies.len()!=1{return Err("invalid design".into());}
 let cuts=[Cut{name:"x10".into(),point:[10.,0.,0.],normal:[1.,0.,0.],bodies:vec!["Bracket".into()]},Cut{name:"zminus9".into(),point:[0.,0.,-9.],normal:[0.,0.,1.],bodies:vec!["Bracket".into()]},Cut{name:"ymiddle".into(),point:[0.,-30.,0.],normal:[0.,1.,0.],bodies:vec!["Bracket".into()]}];
 let old=d.partitioned(&cuts)?;if !old.errors.is_empty(){return Err("original partition failed".into());}
 let mut more=cuts.to_vec();more.push(Cut{name:"x35".into(),point:[35.,0.,0.],normal:[1.,0.,0.],bodies:vec!["Bracket/b/a".into()]});let new=d.partitioned(&more)?;if !new.errors.is_empty(){return Err("new partition failed".into());}
 let parent=old.bodies.iter().find(|b|b.name=="Bracket/b/a").ok_or("parent missing")?;
 let a=new.bodies.iter().find(|b|b.name=="Bracket/b/a/a").ok_or("child a missing")?;
 let b=new.bodies.iter().find(|b|b.name=="Bracket/b/a/b").ok_or("child b missing")?;
 let mut cases=Vec::new();for tol in [0.04,0.01,0.0025,0.000625]{cases.push(serde_json::json!({"tolerance_mm":tol,"parent":stats(&parent.tessellate(tol)?),"child_a":stats(&a.tessellate(tol)?),"child_b":stats(&b.tessellate(tol)?)}));}
 println!("{}",serde_json::json!({"parent_measure_mm3":parent.measure()?.volume,"child_a_measure_mm3":a.measure()?.volume,"child_b_measure_mm3":b.measure()?.volume,"cases":cases,"qualification":"research_only_unqualified"}));Ok(())
}
