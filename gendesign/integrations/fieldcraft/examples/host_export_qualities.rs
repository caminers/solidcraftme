//! Export the same native design at each host quality, research-only.
use solidcraft_doc::{Metadata,Model,world_state};
use solidcraft_io::{Format,MeshQuality};
use std::{env,fs,path::Path};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let source=env::args().nth(1).ok_or("source path required")?;let dest=env::args().nth(2).ok_or("output directory required")?;
 let doc=solidcraft_io::read_design(&fs::read(source)?)?;let mut model=Model::new();model.evaluate(&doc);
 let errors:Vec<_>=model.results.iter().filter(|r|!r.skipped).filter_map(|r|r.error.as_ref()).collect();if !errors.is_empty(){return Err(format!("feature errors: {errors:?}").into());}
 let state=world_state(&doc,&model.state());if state.bodies.len()!=1{return Err("unexpected body count".into());}
 let mut records=Vec::new();for (name,q) in [("standard",MeshQuality::Standard),("fine",MeshQuality::Fine),("finest",MeshQuality::Finest)]{
  let bytes=solidcraft_io::export_with_quality(&state,&[],Format::ThreeMfTagged,"study",&Metadata::default(),q)?;
  let path=Path::new(&dest).join(format!("host-quality-{name}.3mf"));let mut opts=fs::OpenOptions::new();opts.write(true).create_new(true);use std::io::Write;let mut f=opts.open(&path)?;f.write_all(&bytes)?;f.sync_all()?;
  records.push(serde_json::json!({"quality":name,"bytes":bytes.len(),"path":path}));
 }
 println!("{}",serde_json::json!({"feature_errors":0,"bodies":state.bodies.len(),"exports":records,"qualification":"research_only_unqualified"}));Ok(())
}
