//! Preview a lower bracket cell against a saved four-cell research mesh.
use fieldcraft_engine::Session;
use serde_json::{json,Value};
use std::env;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let input=env::args().nth(1).ok_or("input path required")?;let mut s=Session::default();let mut events=Vec::<Value>::new();
 for (command,params) in [
  ("file.open",json!({"path":input})),
  ("geometry.check",json!({"body":"Bracket/a/a/a","size":2.5,"mark":false})),
  ("mesh.hex.project",json!({"body":"Bracket/a/a/a","size":2.5,"grid":{"planes":{"x":[0.,6.],"y":[-60.,-30.],"z":[-30.,-9.]}},"preview":true})),
 ] {match s.execute(command,&params){Ok(reply)=>events.push(json!({"command":command,"params":params,"reply":reply})),Err(e)=>{events.push(json!({"command":command,"params":params,"error":e.to_string()}));break;}}}
 println!("{}",json!({"qualification":"research_only_unqualified","events":events}));Ok(())
}
