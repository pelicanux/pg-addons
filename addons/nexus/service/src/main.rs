use peligames_addon_kit::{manifest::Manifest, service::serve};
use peligames_nexus_service::nxm_ipc;
use std::io;

fn main() -> io::Result<()> {
    let manifest: Manifest = serde_json::from_str(include_str!("../../manifest.native.json"))
        .expect("valid bundled Nexus manifest");
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--package-info") {
        println!(
            "{}",
            serde_json::to_string(&manifest).expect("valid package identity")
        );
        return Ok(());
    }
    if let Some(url) = nxm_cli_arg(&args) {
        if let Err(err) = nxm_ipc::send_cli_nxm(url) {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Err(err) = peligames_nexus_service::commands::nexus_downloads::refresh_nexus_handler() {
        eprintln!("{err}");
    }
    let mut service = peligames_nexus_service::native::Service::new()?;
    serve(
        io::stdin().lock(),
        io::stdout().lock(),
        &manifest,
        |method, value| service.handle(method, value),
    )
}

fn nxm_cli_arg(args: &[String]) -> Option<&str> {
    match (args.get(1).map(String::as_str), args.get(2).map(String::as_str)) {
        (Some("--nxm"), Some(url)) if !url.is_empty() => Some(url),
        (Some(url), None) if url.get(..6).is_some_and(|scheme| scheme.eq_ignore_ascii_case("nxm://")) => Some(url),
        _ => None,
    }
}
