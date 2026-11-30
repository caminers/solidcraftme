//! Isolated diagnostic using the pinned host's unchanged tagged weld implementation.
use solidcraft_io::{IoError,Result,MeshObject,write_3mf};
use solidcraft_doc::{Model,world_state};
use std::{env,fs,io::Write};
#[allow(dead_code)]
#[path="support/host_threemf.rs"]
mod host_threemf;
fn run()->std::result::Result<(),Box<dyn std::error::Error>>{
 let src=env::args().nth(1).ok_or("source required")?;let dest=env::args().nth(2).ok_or("destination required")?;
 let doc=solidcraft_io::read_design(&fs::read(src)?)?;let mut model=Model::new();model.evaluate(&doc);
 if model.results.iter().any(|r|!r.skipped&&r.error.is_some()){return Err("feature failure".into());}
 let state=world_state(&doc,&model.state());if state.bodies.len()!=1{return Err("unexpected body count".into());}
 let body=&state.bodies[0];let mesh=body.body.tessellate(0.00025)?;
 if mesh.triangles.len()!=mesh.tri_face.len(){return Err("missing tags".into());}
 let raw_count=mesh.triangles.len();let eps=(body.body.size()*1e-6).max(1e-7);
 let (positions,triangles,tags)=host_threemf::weld_tagged(&mesh.positions,&mesh.triangles,&mesh.tri_face,eps);
 let count=triangles.len();if count!=tags.len(){return Err("tag count mismatch".into());}
 let obj=MeshObject{name:body.name.clone(),positions,triangles,tri_faces:tags,faces:body.body.face_count() as u32,..Default::default()};
 let vertices=obj.positions.len();let bytes=write_3mf(&[obj])?;let mut file=fs::OpenOptions::new().write(true).create_new(true).open(dest)?;file.write_all(&bytes)?;file.sync_all()?;
 println!("{}",serde_json::json!({"tolerance_mm":0.00025,"weld_tolerance_mm":eps,"raw_triangles":raw_count,"welded_triangles":count,"welded_vertices":vertices,"bytes":bytes.len(),"qualification":"research_only_unqualified"}));Ok(())
}
fn main(){if let Err(e)=run(){eprintln!("{e}");std::process::exit(1)}}
