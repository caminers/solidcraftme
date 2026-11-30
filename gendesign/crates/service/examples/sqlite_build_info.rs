//! Local SQLite build identity diagnostic; not a vulnerability assessment.
use rusqlite::Connection;
use serde_json::json;
fn run() -> Result<(), String> {
    let db = Connection::open_in_memory().map_err(|e| e.to_string())?;
    let version: String = db
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let source: String = db
        .query_row("SELECT sqlite_source_id()", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let mut stmt = db
        .prepare("PRAGMA compile_options")
        .map_err(|e| e.to_string())?;
    let options = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    println!(
        "{}",
        json!({"sqlite_version":version,"sqlite_source_id":source,"compile_options":options})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
