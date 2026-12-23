use std::{future::Future, pin::Pin};
use lyceris::{json::version::meta::vanilla::VersionMeta, minecraft::{config::Config, emitter::Emitter, loader::{Loader, quilt::Quilt}}};

/// Fabric and Quilt number their loaders alike, and instances share version files.
pub struct NamedQuilt(pub String);

impl Loader for NamedQuilt {
    fn merge<'a>(&'a self, config: &'a Config<()>, meta: VersionMeta, emitter: Option<&'a Emitter>)
        -> Pin<Box<dyn Future<Output = lyceris::Result<VersionMeta>> + Send + 'a>> {
        Box::pin(async move { Quilt(self.0.clone()).merge(config, meta, emitter).await })
    }
    fn get_version(&self) -> String { format!("quilt-{}", self.0) }
}
