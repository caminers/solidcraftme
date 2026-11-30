//! Apply a declared O-grid to one native partition; research only.
use fieldcraft_engine::Session;
use serde_json::{json,Value};
use std::env;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("source path required")?;let output=env::args().nth(2).ok_or("output path required")?;let mut s=Session::default();let mut events=Vec::<Value>::new();
 let operations=vec![
 ("geometry.open",json!({"path":path})),
 ("geometry.datum",json!({"name":"x10","by":{"type":"point_normal","point":[10.,0.,0.],"normal":[1.,0.,0.]}})),("geometry.partition",json!({"name":"x10","datum":"x10","bodies":["Bracket"]})),
 ("geometry.datum",json!({"name":"zminus9","by":{"type":"point_normal","point":[0.,0.,-9.],"normal":[0.,0.,1.]}})),("geometry.partition",json!({"name":"zminus9","datum":"zminus9","bodies":["Bracket"]})),
 ("geometry.datum",json!({"name":"ymiddle","by":{"type":"point_normal","point":[0.,-30.,0.],"normal":[0.,1.,0.]}})),("geometry.partition",json!({"name":"ymiddle","datum":"ymiddle","bodies":["Bracket"]})),
 ("geometry.bodies",json!({})),
 ("geometry.check",json!({"body":"Bracket/b/a","size":2.5,"mark":false})),
 ("mesh.hex.project",json!({"body":"Bracket/b/a","size":2.5,"grid":{"planes":{"x":[10.,40.],"y":[-60.,-30.],"z":[-6.,0.]}},"operations":[{"op":"o_grid","block":0,"open":[1,2],"inset":8.0/(30.0*2.0_f64.sqrt())},{"op":"remove","blocks":[0]}],"min_quality":0.3})),
 ("mesh.mirror",json!({"plane":"ymiddle","bodies":["Bracket/b/a"],"as":{"Bracket/b/a":"Bracket/b/b"}})),
 ("geometry.check",json!({"body":"Bracket/a/b/a","size":2.5,"mark":false})),
 ("mesh.hex.project",json!({"body":"Bracket/a/b/a","size":2.5,"grid":{"planes":{"x":[0.,6.,10.],"y":[-60.,-30.],"z":[-9.,-6.,0.]},"carve":[{"i":[1,1],"j":[0,0],"k":[0,0]}]},"fixed":["partition:x10:a"],"min_quality":0.3})),
 ("mesh.mirror",json!({"plane":"ymiddle","bodies":["Bracket/a/b/a"],"as":{"Bracket/a/b/a":"Bracket/a/b/b"}})),
 ("mesh.quality",json!({})),
 ("mesh.quality.mark",json!({"limits":{"scaled_jacobian":0.3,"edge_ratio":10}})),
 ("mesh.check.duplicates",json!({})),
 ("file.save_as",json!({"path":output})),
 ];
 for (command,params) in operations{match s.execute(command,&params){Ok(reply)=>events.push(json!({"command":command,"params":params,"reply":reply})),Err(e)=>{events.push(json!({"command":command,"params":params,"error":e.to_string()}));break;}}}
 println!("{}",json!({"qualification":"research_only_unqualified","events":events}));Ok(())
}
