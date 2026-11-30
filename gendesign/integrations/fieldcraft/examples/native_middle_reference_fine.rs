//! Export partition-face triangles for a single exploratory cross-section comparison.
use fieldcraft_geometry::partition::Cut;
use std::{env,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source path required")?;
 let d=fieldcraft_geometry::open_design(&fs::read(path)?)?;
 if !d.errors.is_empty() || d.bodies.len()!=1{return Err("invalid source".into());}
 let cuts=[Cut{name:"x10".into(),point:[10.,0.,0.],normal:[1.,0.,0.],bodies:vec!["Bracket".into()]},Cut{name:"zminus9".into(),point:[0.,0.,-9.],normal:[0.,0.,1.],bodies:vec!["Bracket".into()]},Cut{name:"ymiddle".into(),point:[0.,-30.,0.],normal:[0.,1.,0.],bodies:vec!["Bracket".into()]}];
 let p=d.partitioned(&cuts)?;if !p.errors.is_empty(){return Err("partition error".into());}
 let names=["Bracket/a/a/a","Bracket/a/b/a","Bracket/b/a"];let mut output=Vec::new();
 for name in names {let b=p.bodies.iter().find(|b|b.name==name).ok_or("missing cell")?;let faces=b.faces();let indices:Vec<_>=faces.iter().enumerate().filter(|(_,f)|f.name=="partition:ymiddle:a").map(|(i,_)|i).collect();if indices.len()!=1{return Err("ambiguous face".into());}let face=indices[0] as u32;let m=b.tessellate(0.0025)?;
 let triangles:Vec<_>=m.triangles.iter().zip(&m.tri_face).filter(|(_,f)|**f==face).map(|(tri,_)|tri.map(|i|m.positions[i as usize])).collect();if triangles.is_empty(){return Err("empty face".into());}
 output.push(serde_json::json!({"body":name,"face":"partition:ymiddle:a","triangles":triangles}));}
 println!("{}",serde_json::json!({"tolerance_mm":0.0025,"faces":output,"qualification":"research_only_unqualified"}));Ok(())
}
