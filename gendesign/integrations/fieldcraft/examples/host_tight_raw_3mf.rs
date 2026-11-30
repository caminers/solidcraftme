//! Raw tight tagged 3MF research diagnostic; omits the host's tagged weld.
use solidcraft_doc::{Model,world_state};
use solidcraft_io::{MeshObject,write_3mf};
use std::{env,fs,io::Write};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let src=env::args().nth(1).ok_or("source required")?;let dest=env::args().nth(2).ok_or("destination required")?;
 let doc=solidcraft_io::read_design(&fs::read(src)?)?;let mut model=Model::new();model.evaluate(&doc);
 if model.results.iter().any(|r|!r.skipped && r.error.is_some()){return Err("feature failure".into());}
 let state=world_state(&doc,&model.state());if state.bodies.len()!=1{return Err("unexpected body count".into());}
 let body=&state.bodies[0];let m=body.body.tessellate(0.00025)?;
 if m.triangles.len()!=m.tri_face.len(){return Err("missing tags".into());}
 let obj=MeshObject{name:body.name.clone(),positions:m.positions,triangles:m.triangles,tri_faces:m.tri_face,faces:body.body.face_count() as u32,..Default::default()};
 let vertices=obj.positions.len();let triangles=obj.triangles.len();let face_count=obj.faces;let bytes=write_3mf(&[obj])?;
 let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;file.write_all(&bytes)?;file.sync_all()?;
 println!("{}",serde_json::json!({"tolerance_mm":0.00025,"raw_vertices":vertices,"raw_triangles":triangles,"face_count":face_count,"bytes":bytes.len(),"qualification":"research_only_unqualified","tagged_weld":"not_applied"}));Ok(())
}
