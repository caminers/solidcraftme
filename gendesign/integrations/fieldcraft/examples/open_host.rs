use std::{env,fs};
fn main() -> Result<(), Box<dyn std::error::Error>> {
 let input=env::args().nth(1).ok_or("path")?;let d=fieldcraft_geometry::open_design(&fs::read(input)?)?;
 let mut bodies=Vec::new();
 for b in &d.bodies {let m=b.measure()?;let faces:Vec<_>=b.faces().iter().map(|f|serde_json::json!({"name":f.name,"exact":f.exact})).collect();bodies.push(serde_json::json!({"name":b.name,"volume":m.volume,"area":m.area,"bbox_min":m.bbox_min,"bbox_max":m.bbox_max,"faces":faces}));}
 println!("{}",serde_json::json!({"name":d.name,"errors":format!("{:?}",d.errors),"bodies":bodies,"features":format!("{:?}",d.features(None))}));Ok(())
}
