//! VTK ImageData (.vti, ASCII) writer for cell fields, for ParaView.
use crate::grid::StructuredGrid;
use std::fmt::Write as _;

pub enum CellField<'a> {
    F32(&'a str, &'a [f64]),
    U8(&'a str, &'a [u8]),
}

/// `origin_mm` is the grid origin as it should appear (printer frame).
pub fn write(
    path: &std::path::Path,
    grid: &StructuredGrid,
    origin_mm: [f64; 3],
    fields: &[CellField],
) -> Result<(), String> {
    let mut s = String::new();
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    let h = grid.h_mm;
    let scalars = match fields.first() {
        Some(CellField::F32(n, _)) | Some(CellField::U8(n, _)) => *n,
        None => "",
    };
    let _ = writeln!(s, "<?xml version=\"1.0\"?>");
    let _ = writeln!(
        s,
        "<VTKFile type=\"ImageData\" version=\"1.0\" byte_order=\"LittleEndian\">"
    );
    let _ = writeln!(
        s,
        "<ImageData WholeExtent=\"0 {nx} 0 {ny} 0 {nz}\" Origin=\"{} {} {}\" Spacing=\"{h} {h} {h}\">",
        origin_mm[0], origin_mm[1], origin_mm[2]
    );
    let _ = writeln!(s, "<Piece Extent=\"0 {nx} 0 {ny} 0 {nz}\">");
    let _ = writeln!(s, "<CellData Scalars=\"{scalars}\">");
    for f in fields {
        match f {
            CellField::F32(name, v) => {
                if v.len() != grid.cells() {
                    return Err(format!("VTI_FIELD_SIZE: {name}"));
                }
                let _ = writeln!(
                    s,
                    "<DataArray type=\"Float32\" Name=\"{name}\" format=\"ascii\">"
                );
                for chunk in v.chunks(12) {
                    let line: Vec<String> =
                        chunk.iter().map(|x| format!("{}", *x as f32)).collect();
                    let _ = writeln!(s, "{}", line.join(" "));
                }
            }
            CellField::U8(name, v) => {
                if v.len() != grid.cells() {
                    return Err(format!("VTI_FIELD_SIZE: {name}"));
                }
                let _ = writeln!(
                    s,
                    "<DataArray type=\"UInt8\" Name=\"{name}\" format=\"ascii\">"
                );
                for chunk in v.chunks(32) {
                    let line: Vec<String> = chunk.iter().map(|x| x.to_string()).collect();
                    let _ = writeln!(s, "{}", line.join(" "));
                }
            }
        }
        let _ = writeln!(s, "</DataArray>");
    }
    let _ = writeln!(s, "</CellData>\n</Piece>\n</ImageData>\n</VTKFile>");
    std::fs::write(path, s).map_err(|e| format!("VTI_WRITE: {e}"))
}
