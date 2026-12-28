use peligames_addon_kit::{manifest::Manifest, service::serve};
use std::io;

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let entry = args.next();
    let entry = entry.as_deref().and_then(std::ffi::OsStr::to_str);
    if entry == Some("--peligames-launch") {
        return peligames_afmf_service::launcher::run(args).map_err(io::Error::other);
    }
    #[cfg(feature = "native-ui")]
    let descriptor = include_str!("../../manifest.native.json");
    #[cfg(not(feature = "native-ui"))]
    let descriptor = include_str!("../../manifest.json");
    let manifest: Manifest =
        serde_json::from_str(descriptor).expect("valid AFMF integration manifest");
    if entry == Some("--package-info") {
        println!("{}", serde_json::to_string(&manifest)?);
        return Ok(());
    }
    let service = peligames_afmf_service::Service::new()?;
    serve(
        io::stdin().lock(),
        io::stdout().lock(),
        &manifest,
        |method, params| service.handle(method, params),
    )
}
