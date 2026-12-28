#[cfg(test)]
mod fixture;
#[cfg(feature = "native-ui")]
mod native;
mod recorder;
mod rpc;
mod service;
mod shortcuts;

use peligames_addon_kit::manifest::Manifest;

fn main() -> std::io::Result<()> {
    #[cfg(feature = "native-ui")]
    let descriptor = include_str!("../../manifest.native.json");
    #[cfg(not(feature = "native-ui"))]
    let descriptor = include_str!("../../manifest.json");
    let manifest: Manifest = serde_json::from_str(descriptor).expect("valid recorder recipe");
    if std::env::args().nth(1).as_deref() == Some("--package-info") {
        println!("{}", serde_json::to_string(&manifest)?);
        return Ok(());
    }
    let service = service::Service::new();
    peligames_addon_kit::service::serve(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        &manifest,
        |method, params| service.handle(method, params),
    )
}
