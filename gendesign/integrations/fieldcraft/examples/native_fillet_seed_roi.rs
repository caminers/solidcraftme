//! Mark stricter quality findings on a saved candidate cell.
use fieldcraft_engine::Session;
use serde_json::{json,Value};
use std::env;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let input=env::args().nth(1).ok_or("model path required")?;let mut s=Session::default();let mut events=Vec::<Value>::new();
 for (command,params) in [("file.open",json!({"path":input})),("mesh.quality.mark",json!({"limits":{"scaled_jacobian":0.5,"edge_ratio":10}}))] {
  match s.execute(command,&params){Ok(reply)=>events.push(json!({"command":command,"params":params,"reply":reply})),Err(e)=>{events.push(json!({"command":command,"params":params,"error":e.to_string()}));break;}}
 }
 println!("{}",json!({"qualification":"research_only_unqualified","events":events}));Ok(())
}
