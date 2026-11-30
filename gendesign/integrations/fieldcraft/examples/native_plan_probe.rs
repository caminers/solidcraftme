//! Inspect the native FieldCraft plan; intentionally does not apply it.
use fieldcraft_engine::Session;
use serde_json::{json,Value};
use std::env;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).ok_or("native source path required")?;let mut s=Session::default();
 let mut events=Vec::<Value>::new();
 for (command,params) in [("geometry.open",json!({"path":path})),("geometry.bodies",json!({})),("geometry.features",json!({"body":"Bracket"})),("mesh.plan",json!({"body":"Bracket","size":2.5,"layers":3})),("geometry.check",json!({"body":"Bracket","size":2.5,"mark":false}))]{
  match s.execute(command,&params){Ok(reply)=>events.push(json!({"command":command,"params":params,"reply":reply})),Err(e)=>{events.push(json!({"command":command,"params":params,"error":e.to_string()}));break;}}
 }
 println!("{}",json!({"qualification":"research_only_unqualified","events":events}));Ok(())
}
