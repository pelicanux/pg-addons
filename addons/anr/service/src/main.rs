use peligames_addon_kit::{manifest::Manifest, service::serve};
use std::io;

fn main() -> io::Result<()> {
    let manifest: Manifest = serde_json::from_str(include_str!("../../manifest.native.json"))
        .expect("valid bundled ANR manifest");
    if std::env::args().nth(1).as_deref() == Some("--package-info") {
        println!("{}", serde_json::to_string(&manifest)?);
        return Ok(());
    }
    let mut service = anr_service::Service::new()?;
    serve(
        io::stdin().lock(),
        io::stdout().lock(),
        &manifest,
        |method, value| service.handle(method, value),
    )
}
