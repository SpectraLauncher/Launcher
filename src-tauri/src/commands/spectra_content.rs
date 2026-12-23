use std::collections::HashMap;

use futures_util::{stream, StreamExt};
use serde::Deserialize;
use tauri::{ipc::JavaScriptChannelId, AppHandle, Manager, Webview};

use crate::error::{AppError, AppResult};
use crate::models::Instance;

use super::modrinth::{
    self, Category, GalleryItem, InstallTarget, InstalledItem, ModUpdate, ProjectFull, ProjectInfo,
    RemotePack, SearchHit, SearchResponse, Version, VersionFile, VersionFileHashes,
};
use super::project_details::Details;
use super::spectra::SITE;

const API: &str = concat!(crate::spectra_site!(), "/api/catalog");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogProject {
    id: String,
    slug: String,
    #[serde(rename = "type")]
    kind: String,
    title: String,
    summary: String,
    #[serde(default)]
    description: String,
    icon: Option<String>,
    categories: Vec<String>,
    game_versions: Vec<String>,
    #[serde(default)]
    environment: Vec<String>,
    downloads: u64,
    follows: u64,
    owner: Option<Owner>,
    #[serde(default)]
    versions: Vec<CatalogVersion>,
}

#[derive(Deserialize)]
struct Owner {
    name: Option<String>,
    slug: Option<String>,
}

#[derive(Deserialize)]
struct ProjectDetail {
    project: CatalogProject,
    gallery: Vec<GalleryItem>,
}

#[derive(Deserialize)]
struct CatalogSearch {
    hits: Vec<CatalogProject>,
    total: u64,
    offset: u64,
    limit: u64,
}

#[derive(Deserialize)]
struct CatalogVersions {
    versions: Vec<CatalogVersion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogVersion {
    id: String,
    project_id: String,
    number: String,
    name: String,
    channel: String,
    loaders: Vec<String>,
    game_versions: Vec<String>,
    downloads: u64,
    created: i64,
    changelog: Option<String>,
    files: Vec<CatalogFile>,
    dependencies: Vec<CatalogDependency>,
}

#[derive(Deserialize)]
struct CatalogFile {
    id: String,
    filename: String,
    primary: bool,
    size: u64,
    hashes: VersionFileHashes,
    url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogDependency {
    kind: String,
    hosted: bool,
    slug: Option<String>,
    version_number: Option<String>,
    external: Option<ExternalDependency>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalDependency {
    source: Option<String>,
    project_id: Option<String>,
    version_id: Option<String>,
}

#[derive(Deserialize)]
struct Facets {
    categories: Vec<Facet>,
}

#[derive(Deserialize)]
struct Facet {
    value: String,
}

fn key(value: &str) -> AppResult<&str> {
    if !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Ok(value);
    }
    Err(AppError::invalid("invalid Spectra catalog identifier"))
}

fn asset_url(url: String) -> String {
    if url.starts_with('/') && !url.starts_with("//") {
        format!("{SITE}{url}")
    } else {
        url
    }
}

async fn get<T: serde::de::DeserializeOwned>(request: reqwest::RequestBuilder) -> AppResult<T> {
    let response = request
        .send()
        .await
        .map_err(|e| AppError::network(e.to_string()))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(AppError::not_found("Spectra catalog entry is unavailable"));
    }
    let response = response
        .error_for_status()
        .map_err(|e| AppError::network(e.to_string()))?;
    response
        .json()
        .await
        .map_err(|e| AppError::network(e.to_string()))
}

async fn detail(project_id: &str) -> AppResult<ProjectDetail> {
    let id = key(project_id)?;
    get(crate::http().get(format!("{API}/project/{id}"))).await
}

async fn catalog_versions(project_id: &str) -> AppResult<Vec<CatalogVersion>> {
    let id = key(project_id)?;
    let result: CatalogVersions =
        get(crate::http().get(format!("{API}/project/{id}/versions"))).await?;
    Ok(result.versions)
}

impl CatalogVersion {
    fn into_version(self) -> Version {
        Version {
            id: self.id,
            project_id: self.project_id,
            name: self.name,
            version_number: self.number,
            version_type: self.channel,
            loaders: self.loaders,
            game_versions: self.game_versions,
            downloads: self.downloads,
            date_published: chrono::DateTime::from_timestamp_millis(self.created)
                .unwrap_or_default()
                .to_rfc3339(),
            changelog: self.changelog,
            files: self
                .files
                .into_iter()
                .filter_map(|file| {
                    file.url?;
                    let id = key(&file.id).ok()?;
                    Some(VersionFile {
                        url: format!("{API}/download/{id}"),
                        filename: file.filename,
                        primary: file.primary,
                        size: file.size,
                        hashes: file.hashes,
                    })
                })
                .collect(),
            dependencies: Vec::new(),
        }
    }
}

fn matches_filter(values: &[String], filter: &[String]) -> bool {
    filter.is_empty() || values.iter().any(|v| filter.contains(v))
}

#[tauri::command]
pub async fn spectra_content_search(params: modrinth::SearchParams) -> AppResult<SearchResponse> {
    let sort = match params.index.as_str() {
        "newest" => "created",
        "updated" => "updated",
        "relevance" => "relevance",
        _ => "downloads",
    };
    let response: CatalogSearch = get(crate::http().get(format!("{API}/search")).query(&[
        ("q", params.query),
        ("type", params.project_type),
        ("loaders", params.loaders.join(",")),
        ("gameVersions", params.game_versions.join(",")),
        ("categories", params.categories.join(",")),
        ("sort", sort.to_owned()),
        ("offset", params.offset.to_string()),
        ("limit", params.limit.to_string()),
    ]))
    .await?;

    Ok(SearchResponse {
        total_hits: response.total,
        offset: response.offset,
        limit: response.limit,
        hits: response
            .hits
            .into_iter()
            .map(|p| SearchHit {
                project_id: p.id,
                slug: p.slug,
                title: p.title,
                description: p.summary,
                author: p
                    .owner
                    .and_then(|owner| owner.name.or(owner.slug))
                    .unwrap_or_default(),
                project_type: p.kind,
                downloads: p.downloads,
                follows: p.follows,
                icon_url: p.icon.map(asset_url),
                categories: p.categories,
                versions: p.game_versions,
                client_side: None,
                server_side: None,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn spectra_content_project(id: String) -> AppResult<ProjectFull> {
    let ProjectDetail {
        project,
        mut gallery,
    } = detail(&id).await?;
    for image in &mut gallery {
        image.url = asset_url(std::mem::take(&mut image.url));
    }
    Ok(ProjectFull {
        id: project.id,
        title: project.title,
        description: project.summary,
        body: project.description,
        icon_url: project.icon.map(asset_url),
        gallery,
        author: project.owner.and_then(|owner| owner.name.or(owner.slug)),
    })
}

#[tauri::command]
pub async fn spectra_content_versions(
    project_id: String,
    loaders: Option<Vec<String>>,
    game_versions: Option<Vec<String>>,
) -> AppResult<Vec<Version>> {
    let loaders = loaders.unwrap_or_default();
    let game_versions = game_versions.unwrap_or_default();
    Ok(catalog_versions(&project_id)
        .await?
        .into_iter()
        .filter(|v| {
            matches_filter(&v.loaders, &loaders) && matches_filter(&v.game_versions, &game_versions)
        })
        .map(CatalogVersion::into_version)
        .filter(|v| !v.files.is_empty())
        .collect())
}

pub(super) async fn updates(
    items: &[InstalledItem],
    loaders: &[String],
    game_versions: &[String],
    channels: Option<&[&str]>,
) -> Vec<ModUpdate> {
    let projects = items
        .iter()
        .filter(|item| item.provider == "spectra" && item.kind == "mod")
        .map(|item| (item.project_id.clone(), item.version_id.clone()))
        .collect::<Vec<_>>();
    stream::iter(projects)
        .map(|(project_id, version_id)| async move {
            let versions = catalog_versions(&project_id).await.ok()?;
            let installed = versions
                .iter()
                .find(|version| version.id == version_id);
            let latest = versions.iter().find(|version| {
                version.files.iter().any(|file| file.url.is_some())
                    && channels.is_none_or(|channels| channels.contains(&version.channel.as_str()))
                    && matches_filter(&version.loaders, loaders)
                    && matches_filter(&version.game_versions, game_versions)
            })?;
            if latest.id == version_id
                || installed.is_some_and(|version| version.created >= latest.created)
            {
                return None;
            }
            Some(ModUpdate {
                project_id,
                version_id: latest.id.clone(),
                version_number: latest.number.clone(),
            })
        })
        .buffer_unordered(6)
        .filter_map(std::future::ready)
        .collect()
        .await
}

/// Who made these projects and where they run.
pub(super) async fn details(items: &[InstalledItem]) -> AppResult<HashMap<String, Details>> {
    let ids: Vec<String> = items.iter().map(|item| item.project_id.clone()).collect();
    Ok(stream::iter(ids)
        .map(|id| async move {
            let found = match detail(&id).await {
                Ok(ProjectDetail { project, .. }) => {
                    let on = |side: &str| project.environment.iter().any(|one| one == side);
                    Details {
                        author: project.owner.and_then(|owner| owner.name.or(owner.slug)),
                        env: Details::sides(on("client"), on("server")),
                    }
                }
                Err(error) if error.code == "not_found" => Details::default(),
                Err(_) => return None,
            };
            Some((id, found))
        })
        .buffer_unordered(6)
        .filter_map(std::future::ready)
        .collect()
        .await)
}

#[tauri::command]
pub async fn spectra_content_categories(project_type: String) -> AppResult<Vec<Category>> {
    let facets: Facets = get(crate::http()
        .get(format!("{API}/facets"))
        .query(&[("type", project_type)]))
    .await?;
    Ok(facets
        .categories
        .into_iter()
        .map(|facet| Category {
            name: facet.value,
            header: "categories".into(),
        })
        .collect())
}

pub(super) async fn version_and_project(
    project_id: &str,
    version_id: &str,
) -> AppResult<(Version, ProjectInfo, Vec<CatalogDependency>)> {
    let mut p = detail(project_id).await?.project;
    let mut version = std::mem::take(&mut p.versions)
        .into_iter()
        .find(|v| v.id == version_id)
        .ok_or_else(|| {
            AppError::not_found(format!("Spectra version {version_id} is unavailable"))
        })?;
    let dependencies = std::mem::take(&mut version.dependencies);
    Ok((
        version.into_version(),
        ProjectInfo {
            id: p.id,
            title: p.title,
            icon_url: p.icon.map(asset_url),
            project_type: p.kind,
            categories: p.categories,
            client_side: None,
            server_side: None,
        },
        dependencies,
    ))
}

impl CatalogDependency {
    pub(super) async fn resolve(
        &self,
        loader: &Option<String>,
        game_version: &Option<String>,
    ) -> AppResult<Option<(String, InstallTarget)>> {
        if self.kind != "required" {
            return Ok(None);
        }
        if self.hosted {
            let slug = self
                .slug
                .as_deref()
                .ok_or("Spectra dependency has no project")?;
            let versions = catalog_versions(slug).await?;
            let version = versions
                .into_iter()
                .find(|v| {
                    !v.files.is_empty()
                        && self.version_number.as_ref().map_or_else(
                            || {
                                loader.as_ref().map_or(true, |l| v.loaders.contains(l))
                                    && game_version
                                        .as_ref()
                                        .map_or(true, |g| v.game_versions.contains(g))
                            },
                            |n| v.number == *n,
                        )
                })
                .ok_or_else(|| {
                    AppError::not_found(format!(
                        "No compatible Spectra dependency version for {slug}"
                    ))
                })?;
            let project_id = version.project_id;
            return Ok(Some((
                project_id.clone(),
                InstallTarget::spectra(project_id, version.id),
            )));
        }
        if let Some(dep) = self
            .external
            .as_ref()
            .filter(|d| d.source.as_deref() == Some("modrinth"))
        {
            let Some(project_id) = &dep.project_id else {
                return Ok(None);
            };
            let id = key(project_id)?;
            let version = match &dep.version_id {
                Some(version_id) => key(version_id)?.to_owned(),
                None => {
                    modrinth::resolve_latest_version(&modrinth::http(), id, loader, game_version)
                        .await?
                        .ok_or_else(|| {
                            AppError::not_found(format!(
                                "No compatible Modrinth dependency version for {id}"
                            ))
                        })?
                }
            };
            return Ok(Some((project_id.clone(), InstallTarget::Modrinth(version))));
        }
        Err(AppError::invalid(
            "Spectra dependency has no supported download source",
        ))
    }
}

#[tauri::command]
pub async fn spectra_content_install(
    webview: Webview,
    instance_id: String,
    project_id: String,
    version_id: String,
    game_version: Option<String>,
    loader: Option<String>,
    progress: Option<JavaScriptChannelId>,
) -> AppResult<Vec<InstalledItem>> {
    let target = InstallTarget::spectra(project_id, version_id);
    let app = webview.app_handle().clone();
    let progress = progress.map(|id| id.channel_on(webview));
    super::jobs::run(&app, "content", "", Some(&instance_id), modrinth::install_target(
        &instance_id,
        &target,
        &game_version,
        &loader,
        &Default::default(),
        progress.as_ref(),
    ))
    .await
}

#[tauri::command]
pub async fn spectra_content_install_modpack(
    app: AppHandle,
    webview: Webview,
    project_id: String,
    version_id: String,
    progress: Option<JavaScriptChannelId>,
) -> AppResult<Instance> {
    let window = webview.label().to_owned();
    let progress = progress.map(|id| id.channel_on(webview));
    install_pack(&app, &window, &project_id, &version_id, None, progress.as_ref()).await
}

pub(super) async fn install_pack(
    app: &AppHandle,
    window: &str,
    project_id: &str,
    version_id: &str,
    name: Option<String>,
    progress: Option<&tauri::ipc::Channel<super::content_progress::ContentProgress>>,
) -> AppResult<Instance> {
    let (version, project, _) = version_and_project(project_id, version_id).await?;
    if project.project_type != "modpack" {
        return Err(AppError::invalid("Spectra project is not a modpack"));
    }
    let file = modrinth::primary_file(&version).ok_or("Spectra modpack has no file")?;
    modrinth::install_remote_pack(
        app,
        window,
        RemotePack {
            url: &file.url,
            filename: &file.filename,
            size: Some(file.size),
            name_override: name,
            icon_url: project.icon_url,
            project_id: Some(project.id),
            version_id: Some(version_id.to_owned()),
            provider: Some("spectra".to_owned()),
        },
        progress,
    )
    .await
}

pub(super) async fn installed_file_url(
    item: &InstalledItem,
) -> AppResult<(String, Option<String>)> {
    let version = catalog_versions(&item.project_id)
        .await?
        .into_iter()
        .find(|version| version.id == item.version_id)
        .ok_or_else(|| {
            AppError::not_found(format!(
                "Spectra version {} is unavailable",
                item.version_id
            ))
        })?
        .into_version();
    let file = version
        .files
        .iter()
        .find(|f| f.filename == item.filename)
        .or_else(|| modrinth::primary_file(&version))
        .ok_or_else(|| AppError::not_found(format!("{} has no file to download", item.name)))?;
    Ok((file.url.clone(), file.hashes.sha1.clone()))
}
