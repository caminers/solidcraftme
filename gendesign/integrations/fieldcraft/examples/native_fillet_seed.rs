//! Explore an additional fillet-adjacent partition; no mesh is generated.
use fieldcraft_engine::Session;
use serde_json::{json,Value};
use std::env;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source path required")?;let output=env::args().nth(2).ok_or("output path required")?;let mut s=Session::default();let mut events=Vec::<Value>::new();
 for (command,params) in [
  ("geometry.open",json!({"path":path})),
  ("geometry.datum",json!({"name":"x10","by":{"type":"point_normal","point":[10.,0.,0.],"normal":[1.,0.,0.]}})),
  ("geometry.partition",json!({"name":"x10","datum":"x10","bodies":["Bracket"]})),
  ("geometry.datum",json!({"name":"zminus9","by":{"type":"point_normal","point":[0.,0.,-9.],"normal":[0.,0.,1.]}})),
  ("geometry.partition",json!({"name":"zminus9","datum":"zminus9","bodies":["Bracket"]})),
  ("geometry.datum",json!({"name":"ymiddle","by":{"type":"point_normal","point":[0.,-30.,0.],"normal":[0.,1.,0.]}})),
  ("geometry.partition",json!({"name":"ymiddle","datum":"ymiddle","bodies":["Bracket"]})),
  ("geometry.datum",json!({"name":"x35","by":{"type":"point_normal","point":[35.,0.,0.],"normal":[1.,0.,0.]}})),
  ("geometry.partition",json!({"name":"x35","datum":"x35","bodies":["Bracket/b/a"]})),
  ("geometry.bodies",json!({})),
  ("geometry.check",json!({"body":"Bracket/b/a/b","size":2.5,"mark":false})),
  ("mesh.seed.edge",json!({"edges":[{"body":"Bracket/b/a/b","edge":"F2:bottom|F3:blend:F2:side:b|F2:side:c"},{"body":"Bracket/b/a/b","edge":"F3:blend:F2:side:b|F2:side:c|partition:ymiddle:a"}],"count":8,"constraint":"exact"})),
  ("mesh.hex.generate",json!({"body":"Bracket/b/a/b","size":2.5,"order":1})),
  ("mesh.quality",json!({})),
  ("mesh.quality.mark",json!({"limits":{"scaled_jacobian":0.3,"edge_ratio":10}})),
  ("mesh.check.duplicates",json!({})),
  ("file.save_as",json!({"path":output})),
 ] {match s.execute(command,&params){Ok(reply)=>events.push(json!({"command":command,"params":params,"reply":reply})),Err(e)=>{events.push(json!({"command":command,"params":params,"error":e.to_string()}));break;}}}
 println!("{}",json!({"qualification":"research_only_unqualified","events":events}));Ok(())
}
