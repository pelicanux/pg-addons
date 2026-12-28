//! Known reasons for refusing or stopping an operation. They travel through the `String` errors
//! of this crate as stable codes, which the interface catalogs translate with what to do next.

macro_rules! failures {
    ($($name:ident => $code:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Failure { $($name),+ }

        impl Failure {
            pub const ALL: &'static [Failure] = &[$(Failure::$name),+];

            pub const fn code(self) -> &'static str {
                match self { $(Failure::$name => $code),+ }
            }
        }
    };
}

failures! {
    Busy => "failure.busy",
    Running => "failure.running",
    Loaded => "failure.loaded",
    Platform => "failure.platform",
    Network => "failure.network",
    Catalog => "failure.catalog",
    CatalogChanged => "failure.catalog_changed",
    Package => "failure.package",
    HostOutdated => "failure.host_outdated",
    Version => "failure.version",
    CurrentVersion => "failure.current_version",
    InUse => "failure.in_use",
    RuntimeMissing => "failure.runtime_missing",
    Folder => "failure.folder",
    Extract => "failure.extract",
    ComponentFolder => "failure.component_folder",
    Settings => "failure.settings",
    Profile => "failure.profile",
    ProfileUnreadable => "failure.profile_unreadable",
    NotEnabled => "failure.not_enabled",
    Directory => "failure.directory",
    Dll => "failure.dll",
    OptiScaler => "failure.optiscaler",
    Options => "failure.options",
    FlatpakLauncher => "failure.flatpak_launcher",
}

impl Failure {
    pub fn parse(error: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|known| known.code() == error)
    }
}

impl From<Failure> for String {
    fn from(failure: Failure) -> Self {
        failure.code().into()
    }
}
