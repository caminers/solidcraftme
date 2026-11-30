//! Render a 3MF (first object) to a PNG from the iso view, for looking at
//! generation previews: `render_preview IN.3mf OUT.png`.
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("usage: render_preview IN.3mf OUT.png".into());
    };
    let objects = gendesign_meshops::threemf::read_file(std::path::Path::new(input))?;
    let mesh = &objects.first().ok_or("3MF_EMPTY")?.mesh;
    gendesign_topopt::render::render_png(
        mesh,
        &gendesign_topopt::render::ISO_FRONT,
        900,
        700,
        None,
        std::path::Path::new(output),
    )
}
