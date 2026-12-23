//! Who made a project and on which side it runs, for the filters of an instance's content. One
//! file for all instances, apart from their content lists: looking this up must not count as a
//! change to an instance that cloud sync has to carry over.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::modrinth::{self, InstalledItem};
use crate::error::AppResult;
use crate::{paths, store};

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Details {
    pub author: Option<String>,
    /// `client`, `server` or `both`.
    pub env: Option<String>,
}

impl Details {
    pub fn sides(client: bool, server: bool) -> Option<String> {
        match (client, server) {
            (true, true) => Some("both".into()),
            (true, false) => Some("client".into()),
            (false, true) => Some("server".into()),
            (false, false) => None,
        }
    }
}

fn file() -> PathBuf {
    paths::cache_dir().join("project-details-2.json")
}

pub fn key(provider: &str, project_id: &str) -> String {
    format!("{provider}:{project_id}")
}

/// Everything known so far, by `key`. A project nobody could tell anything about is here too.
pub fn read() -> HashMap<String, Details> {
    store::read_json(&file()).ok().flatten().unwrap_or_default()
}

/// Reads the mods of an instance, and asks the catalogs about its projects that they were never
/// asked about. True when there is something new to show.
#[tauri::command]
pub async fn look_up_projects(instance_id: String) -> AppResult<bool> {
    let id = instance_id.clone();
    let read_new = crate::blocking(move || super::mod_sides::learn(&id)).await?;
    Ok(ask_catalogs(instance_id).await? || read_new)
}

async fn ask_catalogs(instance_id: String) -> AppResult<bool> {
    let id = instance_id.clone();
    let new: Vec<InstalledItem> = crate::blocking(move || {
        let known = read();
        Ok(modrinth::installed_items(&instance_id).into_iter()
            .filter(|item| !known.contains_key(&key(&item.provider, &item.project_id))).collect())
    }).await?;
    if new.is_empty() { return Ok(false); }

    let of = |provider: &str| new.iter().filter(|item| item.provider == provider).cloned().collect::<Vec<_>>();
    let (from_modrinth, from_curseforge, from_spectra) = (of("modrinth"), of("curseforge"), of("spectra"));
    let answers = tokio::join!(
        modrinth_details(&from_modrinth),
        super::curseforge::details(&from_curseforge),
        super::spectra_content::details(&from_spectra),
    );
    let mut found = HashMap::new();
    for (provider, answer) in [("modrinth", answers.0), ("curseforge", answers.1), ("spectra", answers.2)] {
        match answer {
            Ok(list) => found.extend(list.into_iter().map(|(id, details)| (key(provider, &id), details))),
            Err(error) => log::info!("no details from {provider}: {error}"),
        }
    }
    if found.is_empty() { return Ok(false); }
    // Few authors say it on CurseForge, but the very same file is often on Modrinth too.
    let silent: Vec<&InstalledItem> = from_curseforge.iter()
        .filter(|item| item.kind == "mod" && found.get(&key("curseforge", &item.project_id)).is_some_and(|details: &Details| details.env.is_none())).collect();
    match sides_by_file(&id, &silent).await {
        Ok(sides) => for (project_id, side) in sides {
            if let Some(details) = found.get_mut(&key("curseforge", &project_id)) { details.env = Some(side); }
        },
        Err(error) => log::info!("no sides by file: {error}"),
    }
    crate::blocking(move || {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one_at_a_time = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut all = read();
        all.extend(found);
        store::write_json(&file(), &all)?;
        Ok(true)
    }).await
}

async fn sides_by_file(instance_id: &str, items: &[&InstalledItem]) -> AppResult<Vec<(String, String)>> {
    if items.is_empty() { return Ok(Vec::new()); }
    let only = items.iter().flat_map(|item| [format!("mods/{}", item.filename), format!("mods/{}.disabled", item.filename)]).collect();
    let filter = super::import::ExportFilter::new(only, ["mods", "resourcepacks", "shaderpacks"].map(str::to_owned).to_vec());
    let files = modrinth::exported_files(instance_id, &filter, true).await?;
    let on_modrinth: HashMap<&str, &String> = files.iter()
        .filter_map(|file| Some((file.rel.strip_prefix("mods/")?.trim_end_matches(".disabled"), &file.on_modrinth.as_ref()?.0.project_id))).collect();
    let projects: Vec<Project> = list("v2/projects", on_modrinth.values().copied().collect()).await?;
    Ok(items.iter().filter_map(|item| {
        let project = projects.iter().find(|project| Some(&&project.id) == on_modrinth.get(item.filename.as_str()))?;
        Some((item.project_id.clone(), modrinth::env_from_sides(project.client_side.as_deref(), project.server_side.as_deref())?))
    }).collect())
}

#[derive(Deserialize)]
struct Project {
    id: String,
    team: Option<String>,
    organization: Option<String>,
    client_side: Option<String>,
    server_side: Option<String>,
}

#[derive(Deserialize)]
struct Member {
    team_id: String,
    #[serde(default)]
    is_owner: bool,
    user: User,
}

#[derive(Deserialize)]
struct User {
    username: String,
}

#[derive(Deserialize)]
struct Organization {
    id: String,
    name: String,
}

async fn list<T: DeserializeOwned>(what: &str, ids: Vec<&String>) -> AppResult<Vec<T>> {
    let mut all = Vec::new();
    for batch in ids.chunks(100) {
        let request = modrinth::http().get(format!("https://api.modrinth.com/{what}")).query(&[("ids", serde_json::to_string(batch)?)]);
        all.extend(modrinth::send(request).await?.error_for_status()?.json::<Vec<T>>().await?);
    }
    Ok(all)
}

async fn modrinth_details(items: &[InstalledItem]) -> AppResult<HashMap<String, Details>> {
    let projects: Vec<Project> = list("v2/projects", items.iter().map(|item| &item.project_id).collect()).await?;
    // A project of an organization is signed with the organization's name.
    let (teams, organizations) = tokio::try_join!(
        list::<Vec<Member>>("v3/teams", projects.iter().filter(|project| project.organization.is_none()).filter_map(|project| project.team.as_ref()).collect()),
        list::<Organization>("v3/organizations", projects.iter().filter_map(|project| project.organization.as_ref()).collect()),
    )?;
    let mut details: HashMap<String, Details> = items.iter().map(|item| (item.project_id.clone(), Details::default())).collect();
    for project in projects {
        let author = match &project.organization {
            Some(id) => organizations.iter().find(|organization| organization.id == *id).map(|organization| organization.name.clone()),
            None => teams.iter().flatten().find(|member| member.is_owner && Some(&member.team_id) == project.team.as_ref())
                .map(|member| member.user.username.clone()),
        };
        let env = modrinth::env_from_sides(project.client_side.as_deref(), project.server_side.as_deref());
        details.insert(project.id, Details { author, env });
    }
    Ok(details)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(provider: &str, project_id: &str, version_id: &str) -> InstalledItem {
        InstalledItem { provider: provider.into(), project_id: project_id.into(), version_id: version_id.into(), kind: "mod".into(), ..Default::default() }
    }

    /// Needs the internet: cargo test -- --ignored catalogs_say_who_made_a_mod
    #[tokio::test]
    #[ignore]
    async fn catalogs_say_who_made_a_mod() {
        let from_modrinth = modrinth_details(&[item("modrinth", "AANobbMI", ""), item("modrinth", "P7dR8mSH", ""), item("modrinth", "zzzzzzzz", "")]).await.unwrap();
        let said = |author: &str, env: &str| Details { author: Some(author.into()), env: Some(env.into()) };
        assert_eq!(from_modrinth["AANobbMI"], said("CaffeineMC", "client"));
        assert_eq!(from_modrinth["P7dR8mSH"], said("modmuss50", "both"));
        assert_eq!(from_modrinth["zzzzzzzz"], Details::default());
        let jei = super::super::curseforge::details(&[item("curseforge", "238222", "10467788")]).await.unwrap();
        assert_eq!(jei["238222"], said("mezz", "both"));
    }
}
