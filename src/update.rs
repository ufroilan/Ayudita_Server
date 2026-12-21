//! Aviso de versión nueva: pregunta a GitHub cuál es el último release y lo compara con esta.
//! No instala nada: la ventana enseña un aviso con el enlace al paquete de este sistema.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::state::Shared;

const LATEST_URL: &str = "https://api.github.com/repos/ufroilan/Ayudita_Server/releases/latest";
/// Lo único que se abre en el navegador: nunca otra dirección, diga lo que diga la respuesta.
const RELEASES_PREFIX: &str = "https://github.com/ufroilan/Ayudita_Server/releases/";

const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);

/// Cómo termina el paquete de este sistema (ver «Publicar una versión» en el README).
const ASSET_SUFFIX: &str = if cfg!(target_os = "macos") {
    "-macos.dmg"
} else if cfg!(windows) {
    "-windows.exe"
} else {
    "-linux.tar.gz"
};

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Mira al arrancar y cada 6 horas (la app pasa días abierta). Sin red, reintenta antes.
pub async fn run(shared: Arc<Shared>) {
    let url = std::env::var("AYUDITA_ACTUALIZACIONES").unwrap_or_else(|_| LATEST_URL.into());
    let http = match reqwest::Client::builder()
        .user_agent(concat!("AyuditaComandas/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(25))
        .build()
    {
        Ok(http) => http,
        Err(e) => {
            log::warn!("No se pueden buscar actualizaciones: {e}");
            return;
        }
    };
    loop {
        let wait = match latest(&http, &url).await {
            Ok(release) => {
                let update = newer(&release, env!("CARGO_PKG_VERSION"), ASSET_SUFFIX);
                if let Some(u) = &update {
                    log::info!("Hay una versión nueva: {}", u.version);
                }
                shared.status().update = update;
                shared.repaint();
                CHECK_EVERY
            }
            Err(e) => {
                log::warn!("No se pudo buscar actualizaciones: {e}");
                RETRY_AFTER
            }
        };
        tokio::time::sleep(wait).await;
    }
}

async fn latest(http: &reqwest::Client, url: &str) -> reqwest::Result<Release> {
    http.get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
}

/// El release, si es posterior a `current` y trae paquete para este sistema.
fn newer(release: &Release, current: &str, suffix: &str) -> Option<Update> {
    if parse(&release.tag_name)? <= parse(current)? {
        return None;
    }
    let asset = release.assets.iter().find(|a| {
        a.name.ends_with(suffix) && a.browser_download_url.starts_with(RELEASES_PREFIX)
    })?;
    Some(Update {
        version: release.tag_name.trim_start_matches('v').to_string(),
        url: asset.browser_download_url.clone(),
    })
}

/// «v1.2.3» → (1, 2, 3). Cualquier otra forma no se compara.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, base: &str) -> Release {
        let name = format!("ayudita-comandas-{}-macos.dmg", &tag[1..]);
        serde_json::from_value(serde_json::json!({
            "tag_name": tag,
            "assets": [{ "browser_download_url": format!("{base}download/{tag}/{name}"), "name": name }]
        }))
        .unwrap()
    }

    #[test]
    fn only_later_versions_count() {
        let found = |tag| newer(&release(tag, RELEASES_PREFIX), "0.1.9", "-macos.dmg");
        // Por números, no por texto: 0.1.10 es posterior a 0.1.9.
        assert_eq!(found("v0.1.10").unwrap().version, "0.1.10");
        assert!(found("v1.0.0").is_some());
        assert!(found("v0.1.9").is_none());
        assert!(found("v0.1.8").is_none());
        assert!(found("vprueba").is_none());
    }

    #[test]
    fn needs_a_package_for_this_system_from_our_releases() {
        let ours = release("v9.0.0", RELEASES_PREFIX);
        assert!(newer(&ours, "0.1.0", "-windows.exe").is_none());
        let other = release("v9.0.0", "https://example.com/");
        assert!(newer(&other, "0.1.0", "-macos.dmg").is_none());
    }
}
