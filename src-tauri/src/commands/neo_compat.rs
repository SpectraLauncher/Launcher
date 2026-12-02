use std::{future::Future, pin::Pin};
use lyceris::{json::version::meta::vanilla::VersionMeta, minecraft::{config::Config, emitter::Emitter, loader::{Loader, neoforge::NeoForge}}};

/// NeoForge 1.20.1 predates the neoforge Maven artifact. Keep its caches
/// distinct from Forge while preserving the processor's exact version paths.
pub struct CompatibleNeoForge(pub String);

impl Loader for CompatibleNeoForge {
    fn merge<'a>(&'a self, config: &'a Config<()>, meta: VersionMeta, emitter: Option<&'a Emitter>)
        -> Pin<Box<dyn Future<Output = lyceris::Result<VersionMeta>> + Send + 'a>> {
        Box::pin(async move {
            if config.version != "1.20.1" { return NeoForge(self.0.clone()).merge(config, meta, emitter).await; }
            let mut normalized = config.into_vanilla();
            let name = normalized.version_name.clone().unwrap_or_else(|| format!("1.20.1-neoforge-{}", self.0));
            normalized.version_name = Some(name.clone());
            let installer = std::env::temp_dir().join(format!("forge-{name}.jar"));
            if !installer.is_file() {
                let coordinate = format!("1.20.1-{}", self.0);
                lyceris::http::downloader::download(format!("https://maven.neoforged.net/releases/net/neoforged/forge/{coordinate}/forge-{coordinate}-installer.jar"),
                    &installer, emitter, config.client.as_ref()).await?;
            }
            super::forge_compat::CompatibleForge(self.0.clone()).merge(&normalized, meta, emitter).await
        })
    }
    fn get_version(&self) -> String {
        // Modern version numbers cannot collide with Forge's own numbers.
        if self.0.starts_with("47.") { format!("neoforge-{}", self.0) } else { self.0.clone() }
    }
}
