use peligames_addon_kit::{manifest::Manifest, service::serve};
fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    if mode.as_deref() == Some(std::ffi::OsStr::new("--peligames-launch")) {
        return peligames_mako_service::launcher::run(args).map_err(std::io::Error::other);
    }
    let manifest: Manifest = serde_json::from_str(include_str!("../../manifest.native.json"))
        .expect("valid MAKO recipe");
    if mode.as_deref() == Some(std::ffi::OsStr::new("--package-info")) {
        println!("{}", serde_json::to_string(&manifest)?);
        return Ok(());
    }
    let service = peligames_mako_service::Service::new()?;
    serve(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        &manifest,
        |method, params| service.handle(method, params),
    )
}
