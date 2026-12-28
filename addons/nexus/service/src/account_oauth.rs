//! OAuth account access, request throttling and private credential storage.
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
static REQUEST_TIMING: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);
static COOLDOWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub async fn before_request() -> Result<(), String> {
    if COOLDOWN.load(std::sync::atomic::Ordering::Relaxed) > epoch() {
        return Err(
            "Limite de consultas Nexus atingido. Aguarde antes de tentar novamente.".into(),
        );
    }
    let mut previous = REQUEST_TIMING.lock().await;
    if let Some(last) = *previous {
        let delay = Duration::from_millis(200).saturating_sub(last.elapsed());
        tokio::time::sleep(delay).await;
    }
    *previous = Some(Instant::now());
    Ok(())
}
pub fn observe_response(response: &reqwest::Response) {
    let headers = response.headers();
    let exhausted = ["x-rl-hourly-remaining", "x-rl-daily-remaining"]
        .iter()
        .any(|key| headers.get(*key).and_then(|v| v.to_str().ok()) == Some("0"));
    if response.status().as_u16() == 429 || exhausted {
        let delay = headers
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(60)
            .max(1);
        COOLDOWN.fetch_max(
            epoch().saturating_add(delay),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}
pub static ACCOUNT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// Dropping a download future must not drop the lock halfway through token
// rotation. The worker owns both the operation and its lock until persistence
// finishes; logout and account changes wait for that same worker.
pub async fn with_account<T, F>(operation: F) -> Result<T, String>
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T, String>> + Send + 'static,
{
    tokio::task::spawn(async move {
        let _lock = ACCOUNT_LOCK.lock().await;
        operation.await
    })
    .await
    .map_err(|_| "Não foi possível concluir a operação da conta Nexus.".to_string())?
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NexusAccount {
    pub user_id: u64,
    pub name: String,
    #[serde(default)]
    pub is_premium: bool,
    #[serde(default)]
    pub is_supporter: bool,
}

static LEGACY_CLEARED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// Pass secrets on stdin, never as process arguments. Only our own item is queried.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

#[derive(Default)]
struct CredStore {
    temporary: bool,
    used: BTreeSet<String>,
    values: BTreeMap<String, String>,
}
static CRED_STORE: Mutex<CredStore> = Mutex::new(CredStore {
    temporary: false,
    used: BTreeSet::new(),
    values: BTreeMap::new(),
});

pub fn is_temporary() -> Result<bool, String> {
    Ok(CRED_STORE
        .lock()
        .map_err(|_| "Armazenamento de sessões indisponível.")?
        .temporary)
}
pub fn storage_in_use() -> Result<bool, String> {
    Ok(!CRED_STORE
        .lock()
        .map_err(|_| "Armazenamento de sessões indisponível.")?
        .used
        .is_empty())
}
pub fn set_temporary(temporary: bool) -> Result<(), String> {
    let changed = {
        let mut store = CRED_STORE
            .lock()
            .map_err(|_| "Armazenamento de sessões indisponível.")?;
        if store.temporary != temporary && !store.used.is_empty() {
            return Err("Desconecte esta conta antes de alterar como a sessão é guardada.".into());
        }
        let changed = store.temporary != temporary;
        if changed {
            store.values.clear();
        }
        store.temporary = temporary;
        changed
    };
    if changed {
        LEGACY_CLEARED.store(false, std::sync::atomic::Ordering::Release);
        crate::oauth::invalidate_account_cache();
    }
    Ok(())
}

pub fn credential_for(
    action: &str,
    key: Option<&str>,
    service: &str,
    label: &str,
) -> Result<Option<String>, String> {
    if service == "nexusmods-personal-api" && action != "clear" {
        return Err("A conexão Nexus usa somente autorização pelo navegador.".into());
    }
    let mut store = CRED_STORE
        .lock()
        .map_err(|_| "Armazenamento de sessões indisponível.")?;
    let result = if store.temporary {
        match action {
            "lookup" => store.values.get(service).cloned(),
            "store" => {
                store
                    .values
                    .insert(service.into(), key.ok_or("Chave ausente.")?.into());
                None
            }
            "clear" => {
                store.values.remove(service);
                None
            }
            _ => return Err("Operação inválida.".into()),
        }
    } else {
        system_credential_for(action, key, service, label)?
    };
    if action == "store" || (action == "lookup" && result.is_some()) {
        store.used.insert(service.into());
    }
    if action == "clear" {
        store.used.remove(service);
    }
    Ok(result)
}
fn system_credential_for(
    action: &str,
    key: Option<&str>,
    service: &str,
    label: &str,
) -> Result<Option<String>, String> {
    let mut command = Command::new("secret-tool");
    command.arg(action);
    // The system helper must use system libraries even when launched from AppImage.
    command
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("LD_PRELOAD");
    if action == "store" {
        command.arg(format!("--label={label}"));
    }
    command
        .args([
            "application",
            crate::core::paths::APP_IDENTIFIER,
            "service",
            service,
        ])
        .stdin(if key.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|_| "Não foi possível acessar o chaveiro. Instale secret-tool (libsecret-tools no Debian/Ubuntu ou libsecret no Fedora) e habilite um serviço de chaveiro compatível.")?;
    if let Some(key) = key {
        let written = child
            .stdin
            .take()
            .ok_or("Chaveiro indisponível.")?
            .write_all(key.as_bytes());
        if written.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Não foi possível enviar a chave ao chaveiro.".into());
        }
    }
    let stdout = child.stdout.take().ok_or("Chaveiro indisponível.")?;
    let output_task = std::thread::spawn(move || {
        let mut output = String::new();
        stdout
            .take(65537)
            .read_to_string(&mut output)
            .map(|_| output)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < Duration::from_secs(60) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(
                    "O chaveiro não respondeu. Desbloqueie o chaveiro e tente novamente.".into(),
                );
            }
        }
    };
    let output = output_task
        .join()
        .map_err(|_| "Não foi possível ler o chaveiro.")?
        .map_err(|_| "Não foi possível ler o chaveiro.")?;
    if output.len() > 65536 {
        return Err("Credencial excedeu o limite do chaveiro.".into());
    }
    let mut diagnostic = Vec::new();
    if let Some(stderr) = child.stderr.take() {
        let _ = stderr.take(4096).read_to_end(&mut diagnostic);
    }
    credential_result(action, status.code(), output, &diagnostic)
}
pub fn credential_result(
    action: &str,
    code: Option<i32>,
    output: String,
    diagnostic: &[u8],
) -> Result<Option<String>, String> {
    if code != Some(0) {
        // Both lookup and clear return 1 without diagnostics for a missing item.
        // Clearing an already absent credential is successful (idempotent).
        if matches!(action, "lookup" | "clear")
            && code == Some(1)
            && output.is_empty()
            && diagnostic.is_empty()
        {
            return Ok(None);
        }
        return Err("Não foi possível concluir a operação no chaveiro. Verifique se ele está disponível e desbloqueado.".into());
    }
    if action == "lookup" {
        Ok(Some(output.trim().to_string()))
    } else {
        Ok(None)
    }
}
// Migration only: an old personal key is never read, validated or sent to Nexus.
pub async fn clear_legacy_key() -> Result<(), String> {
    tokio::task::spawn_blocking(|| {
        credential_for(
            "clear",
            None,
            "nexusmods-personal-api",
            "PeliGames — Nexus Mods",
        )
    })
    .await
    .map_err(|_| "Falha ao remover a credencial antiga Nexus.".to_string())??;
    Ok(())
}
pub(crate) async fn ensure_legacy_cleared() -> Result<(), String> {
    if !is_temporary()? && !LEGACY_CLEARED.load(std::sync::atomic::Ordering::Acquire) {
        clear_legacy_key().await?;
        LEGACY_CLEARED.store(true, std::sync::atomic::Ordering::Release);
    }
    Ok(())
}

pub async fn load_nexus_account() -> Result<Option<NexusAccount>, String> {
    with_account(async {
        ensure_legacy_cleared().await?;
        crate::oauth::load_account().await
    })
    .await
}

pub async fn refresh_nexus_account() -> Result<Option<NexusAccount>, String> {
    crate::oauth::invalidate_account_cache();
    with_account(async {
        if !is_temporary()? {
            clear_legacy_key().await?;
            LEGACY_CLEARED.store(true, std::sync::atomic::Ordering::Release);
        }
        crate::oauth::load_account_fresh().await
    })
    .await
}

pub async fn disconnect_nexus_account() -> Result<(), String> {
    crate::oauth::cancel_nexus_oauth().await;
    with_account(async {
        crate::oauth::invalidate_account_cache();
        // Try both removals even when one service reports an actual failure.
        let oauth = crate::oauth::clear().await;
        let personal = clear_legacy_key().await;
        oauth?;
        personal?;
        Ok(())
    })
    .await
}
