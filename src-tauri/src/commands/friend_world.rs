//! Playing in a friend's world without a server. The host's launcher carries the connection to the
//! port Minecraft opened with "Open to LAN"; the guest's launcher offers it on this computer only.
//! Voice chat mods talk over UDP on a port of their own, which goes through the same tunnel.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use iroh::endpoint::{presets, Connection, QuicTransportConfig, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::timeout;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::Instance;
use crate::{paths, store, AppState};

const ALPN: &[u8] = b"spectra/friend-world/1";
const LINK: &str = "spectra://world/";
const ANSWER: Duration = Duration::from_secs(10);
const CONNECT: Duration = Duration::from_secs(12);
/// Helps the two launchers find each other, and carries the game when they cannot connect directly.
/// Set up in the website's repository, `deployment/relay`.
/// ponytail: one relay for the whole world; add more here once players far from it complain.
const RELAY: &str = "https://relay.usespectra.app";

/// Who used each invitation first. Nobody else gets in with it.
type Invites = Arc<Mutex<HashMap<Uuid, Option<EndpointId>>>>;
/// Only a protected game on Windows needs the helper.
type Tunnel = (Endpoint, Invites, Option<Arc<Helper>>);

/// A world open to LAN in a running game.
struct World {
    port: u16,
    tunnel: Option<Tunnel>,
}

/// Worlds open in the games started here, by instance.
static WORLDS: LazyLock<Mutex<HashMap<String, World>>> = LazyLock::new(Default::default);
/// Where Plasmo Voice listens in the games started here, by instance. It starts before the world is opened.
static PLASMO: LazyLock<Mutex<HashMap<String, u16>>> = LazyLock::new(Default::default);
/// Friends' worlds the games started here are playing in, by instance.
static VISITS: LazyLock<Mutex<HashMap<String, Visit>>> = LazyLock::new(Default::default);
/// The key each invitation was used with, so the same one works again after the game restarts.
static KEYS: LazyLock<Mutex<HashMap<Uuid, SecretKey>>> = LazyLock::new(Default::default);

struct Visit {
    endpoint: Endpoint,
    offer: tokio::task::JoinHandle<()>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Invite {
    host: String,
    relay: String,
    token: Uuid,
    pub name: String,
    pub mc: String,
    pub loader: String,
    /// The shared pack the host plays, which the friend can install.
    pub code: Option<String>,
}

impl Invite {
    fn link(&self) -> String {
        format!("{LINK}{}", URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).unwrap_or_default()))
    }

    fn read(link: &str) -> Option<Self> {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(link.trim().strip_prefix(LINK)?).ok()?).ok()
    }

    /// Only a relay we know: any other address would be told where this player is.
    fn address(&self, relays: &RelayMode) -> Option<EndpointAddr> {
        let relay: RelayUrl = self.relay.parse().ok()?;
        relays.relay_map().get(&relay)?;
        Some(EndpointAddr::new(self.host.parse().ok()?).with_relay_url(relay))
    }
}

#[derive(Serialize, Clone)]
struct Changed<'a> {
    instance_id: &'a str,
    open: bool,
    sharing: bool,
}

fn changed(app: &AppHandle, id: &str, open: bool, sharing: bool) {
    let _ = app.emit("world://changed", Changed { instance_id: id, open, sharing });
}

fn relays() -> RelayMode {
    // Another one to try things on, never in a released launcher.
    let other = if cfg!(debug_assertions) { std::env::var("SPECTRA_RELAY").ok() } else { None };
    RelayMode::custom(other.as_deref().unwrap_or(RELAY).parse())
}

/// A line of the game's log without its time and thread.
/// A message in the chat has its own mark in front, so nobody can open a port by writing one.
fn said(line: &str) -> Option<&str> {
    let (head, said) = line.split_once("]: ")?;
    head.starts_with('[').then(|| said.trim_end())
}

/// What the log says about the world: opened on a port, or closed.
fn news(line: &str) -> Option<Option<u16>> {
    let said = said(line)?;
    if said == "Stopping server" || said.starts_with("Unpublishing integrated server") { return Some(None) }
    ["Published LAN server on port ", "Started serving on ", "Started on "].iter()
        .find_map(|opened| said.strip_prefix(opened))
        .and_then(|port| port.parse().ok())
        .filter(|port| *port != 0)
        .map(Some)
}

/// The port Plasmo Voice says it took: the world's, unless the player set another.
fn plasmo(line: &str) -> Option<u16> {
    let said = said(line)?;
    let said = said.strip_prefix("[PlasmoVoice] ").unwrap_or(said);
    let address = ["", "NioDatagramChannel ", "EpollDatagramChannel "].iter()
        .find_map(|kind| said.strip_prefix(kind)?.strip_prefix("UDP server is started on "))
        .or_else(|| Some(said.strip_prefix("Bound ")?.split_once("DatagramChannel UDP server instances with SO_REUSEPORT on ")?.1))?;
    address.rsplit_once(':')?.1.parse().ok().filter(|port| *port != 0)
}

/// Where voice chat mods listen in this game. They move to the number of the world's port.
fn voice_ports(id: &str, world: u16) -> Vec<u16> {
    let plasmo = PLASMO.lock().ok().and_then(|ports| ports.get(id).copied()).filter(|port| *port != world);
    std::iter::once(world).chain(plasmo).collect()
}

/// Follows what the game prints.
pub fn watch(app: &AppHandle, id: &str, line: &str) {
    if let (Some(port), Ok(mut ports)) = (plasmo(line), PLASMO.lock()) { ports.insert(id.into(), port); }
    match news(line) {
        Some(Some(port)) => {
            log::info!("{id} opened its world to LAN");
            let before = WORLDS.lock().ok().and_then(|mut worlds| worlds.insert(id.into(), World { port, tunnel: None }));
            shut(before);
            changed(app, id, true, false);
        }
        Some(None) => close(app, id),
        None => {}
    }
}

fn shut(world: Option<World>) {
    if let Some((endpoint, ..)) = world.and_then(|w| w.tunnel) {
        tauri::async_runtime::spawn(async move { endpoint.close().await });
    }
}

fn close(app: &AppHandle, id: &str) {
    let world = WORLDS.lock().ok().and_then(|mut worlds| worlds.remove(id));
    if world.is_some() { changed(app, id, false, false); }
    shut(world);
}

/// The game is over: its world is closed, and so is the way into a friend's.
pub fn game_ended(app: &AppHandle, id: &str) {
    if let Ok(mut ports) = PLASMO.lock() { ports.remove(id); }
    close(app, id);
    leave(id);
}

/// Forgets the way into a friend's world.
pub fn leave(id: &str) {
    if let Some(visit) = VISITS.lock().ok().and_then(|mut visits| visits.remove(id)) {
        visit.offer.abort();
        tauri::async_runtime::spawn(async move { visit.endpoint.close().await });
    }
}

/// Closing the launcher now would throw somebody out of the game.
pub fn in_use() -> bool {
    VISITS.lock().is_ok_and(|v| !v.is_empty()) || WORLDS.lock().is_ok_and(|w| w.values().any(|w| w.tunnel.is_some()))
}

async fn endpoint(key: SecretKey, relays: RelayMode, hidden: bool) -> AppResult<Endpoint> {
    // On a slow connection old voice packets make room for new ones, instead of coming late.
    let transport = QuicTransportConfig::builder().datagram_send_buffer_size(16 << 10).build();
    let builder = Endpoint::builder(presets::Minimal).secret_key(key).alpns(vec![ALPN.to_vec()]).relay_mode(relays).transport_config(transport);
    let builder = if hidden { builder.clear_ip_transports() } else { builder };
    builder.bind().await.map_err(|e| AppError::network(format!("tunnel: {e}")))
}

fn admit(invites: &Invites, token: Uuid, guest: EndpointId) -> bool {
    let Ok(mut invites) = invites.lock() else { return false };
    let Some(first) = invites.get_mut(&token) else { return false };
    *first.get_or_insert(guest) == guest
}

/// Windows lets nobody connect to a game in the sandbox. A small program beside the game, in
/// `resources/world-helper`, calls the launcher from there and is told which port each call is for.
struct Helper {
    calls: TcpListener,
    /// Nobody else on this computer can pretend to be the world.
    key: String,
}

impl Helper {
    async fn new() -> AppResult<Self> {
        Ok(Self { calls: TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?, key: Uuid::new_v4().simple().to_string() })
    }

    /// The program ends by itself once nobody listens to its calls.
    async fn start(java_home: &Path) -> AppResult<Self> {
        let helper = Self::new().await?;
        let mut program = super::sandbox::world_helper(java_home, helper.calls.local_addr()?.port(), &helper.key).await?;
        tokio::spawn(async move { log::info!("the world helper ended: {:?}", program.wait().await.map(|status| status.success())) });
        Ok(helper)
    }

    /// A connection to a port of the game. With `voice`, a port of the launcher, packets go
    /// between the two instead for as long as the call lasts.
    async fn call(&self, port: u16, voice: u16) -> Option<TcpStream> {
        timeout(ANSWER, async {
            loop {
                let (mut call, _) = self.calls.accept().await.ok()?;
                let mut key = [0; 32];
                let known = timeout(Duration::from_secs(1), call.read_exact(&mut key)).await.is_ok_and(|read| read.is_ok()) && key == self.key.as_bytes();
                if known && call.write_all(&[port.to_be_bytes(), voice.to_be_bytes()].concat()).await.is_ok() { return Some(call) }
            }
        }).await.ok().flatten()
    }
}

/// Connects to the host's game.
async fn reach(helper: Option<&Helper>, port: u16) -> Option<TcpStream> {
    match helper {
        Some(helper) => helper.call(port, 0).await,
        None => TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok(),
    }
}

async fn host(endpoint: Endpoint, id: String, port: u16, invites: Invites, helper: Option<Arc<Helper>>) {
    while let Some(incoming) = endpoint.accept().await {
        let (id, invites, helper) = (id.clone(), invites.clone(), helper.clone());
        tokio::spawn(async move {
            if let Ok(Ok(guest)) = timeout(ANSWER, async { incoming.await }).await {
                let _ = receive(guest, &id, port, invites, helper).await;
            }
        });
    }
}

/// The first stream carries the invitation and the answer, with the ports of the voice chat.
/// Every later one is a connection to the game.
async fn receive(guest: Connection, id: &str, port: u16, invites: Invites, helper: Option<Arc<Helper>>) -> Option<()> {
    let (mut send, mut recv) = timeout(ANSWER, guest.accept_bi()).await.ok()?.ok()?;
    let mut token = [0u8; 16];
    timeout(ANSWER, recv.read_exact(&mut token)).await.ok()?.ok()?;
    let welcome = admit(&invites, Uuid::from_bytes(token), guest.remote_id());
    let voice = if welcome { voice_ports(id, port) } else { Vec::new() };
    let answer: Vec<u8> = std::iter::once(welcome as u8).chain(voice.iter().flat_map(|port| port.to_be_bytes())).collect();
    send.write_all(&answer).await.ok()?;
    send.finish().ok()?;
    if !welcome {
        let _ = timeout(ANSWER, guest.closed()).await;
        return None;
    }
    tokio::spawn(talk(guest.clone(), voice, Side::Host(helper.clone())));
    while let Ok((send, recv)) = guest.accept_bi().await {
        let helper = helper.clone();
        tokio::spawn(async move {
            if let Some(game) = reach(helper.as_deref(), port).await { carry(game, send, recv).await }
        });
    }
    Some(())
}

async fn carry(mut game: TcpStream, send: SendStream, recv: RecvStream) {
    let _ = game.set_nodelay(true);
    let _ = tokio::io::copy_bidirectional(&mut game, &mut tokio::io::join(recv, send)).await;
}

/// One port of the voice chat, and who in the game talks through it.
struct Voice {
    port: u16,
    socket: UdpSocket,
    game: Mutex<Option<SocketAddr>>,
    /// Keeps the helper passing the packets.
    _call: Option<TcpStream>,
}

enum Side {
    Host(Option<Arc<Helper>>),
    /// The address the guest's game joined: its voice chat looks for the host's port numbers there.
    Guest(IpAddr),
}

async fn voice(port: u16, side: &Side) -> std::io::Result<Voice> {
    let own = match side { Side::Guest(here) => (*here, port), Side::Host(_) => (Ipv4Addr::LOCALHOST.into(), 0) };
    let socket = UdpSocket::bind(own).await?;
    let (game, call) = match side {
        Side::Guest(_) => (None, None),
        Side::Host(None) => (Some((Ipv4Addr::LOCALHOST, port).into()), None),
        Side::Host(Some(helper)) => {
            let call = helper.call(port, socket.local_addr()?.port()).await.ok_or(std::io::ErrorKind::TimedOut)?;
            // It speaks first, and that shows where to send.
            let (_, there) = timeout(ANSWER, socket.recv_from(&mut [0; 1])).await??;
            (Some(there), Some(call))
        }
    };
    Ok(Voice { port, socket, game: Mutex::new(game), _call: call })
}

/// Carries the voice chat's packets, each with its port in front.
async fn talk(tunnel: Connection, ports: Vec<u16>, side: Side) {
    let mut voices = Vec::new();
    for port in ports {
        match voice(port, &side).await {
            Ok(voice) => voices.push(voice),
            Err(e) => log::warn!("no voice chat with the friend's world, port {port}: {e}"),
        }
    }
    let voices = Arc::new(voices);
    let mut from_game = tokio::task::JoinSet::new();
    for n in 0..voices.len() {
        let (tunnel, voices) = (tunnel.clone(), voices.clone());
        from_game.spawn(async move {
            let voice = &voices[n];
            let mut packet = vec![0; 2 + (64 << 10)];
            packet[..2].copy_from_slice(&voice.port.to_be_bytes());
            loop {
                match voice.socket.recv_from(&mut packet[2..]).await {
                    Ok((size, game)) => {
                        if let Ok(mut last) = voice.game.lock() { *last = Some(game); }
                        // One that does not fit is lost, and voice chats are made for that.
                        let _ = tunnel.send_datagram(packet[..2 + size].to_vec().into());
                    }
                    // Windows reports here that nobody listened to an earlier packet.
                    Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
                }
            }
        });
    }
    while let Ok(packet) = tunnel.read_datagram().await {
        let Some((port, sound)) = packet.split_first_chunk() else { continue };
        let Some(voice) = voices.iter().find(|voice| voice.port == u16::from_be_bytes(*port)) else { continue };
        let game = voice.game.lock().ok().and_then(|game| *game);
        if let Some(game) = game { let _ = voice.socket.send_to(sound, game).await; }
    }
}

/// Reaches the host, shows the invitation and learns the ports of the voice chat.
async fn enter(endpoint: &Endpoint, address: &EndpointAddr, token: Uuid) -> AppResult<(Connection, Vec<u16>)> {
    let closed = |_| AppError::new("world_closed", "the friend's world did not answer");
    let connection = timeout(CONNECT, endpoint.connect(address.clone(), ALPN)).await
        .map_err(|e| closed(e.to_string()))?.map_err(|e| closed(e.to_string()))?;
    let answer = timeout(ANSWER, async {
        let (mut send, mut recv) = connection.open_bi().await.ok()?;
        send.write_all(token.as_bytes()).await.ok()?;
        recv.read_to_end(16).await.ok()
    }).await.ok().flatten().ok_or_else(|| closed(String::new()))?;
    if answer.first() != Some(&1) {
        connection.close(0u8.into(), b"");
        return Err(AppError::new("world_invite_used", "this invitation is not valid any more"));
    }
    Ok((connection, answer[1..].chunks_exact(2).map(|port| u16::from_be_bytes([port[0], port[1]])).collect()))
}

/// Gives the game a port on this computer that leads to the friend's world.
async fn offer(listener: TcpListener, endpoint: Endpoint, address: EndpointAddr, token: Uuid, (mut world, voice): (Connection, Vec<u16>)) {
    let here = listener.local_addr().map_or(Ipv4Addr::LOCALHOST.into(), |address| address.ip());
    tokio::spawn(talk(world.clone(), voice, Side::Guest(here)));
    while let Ok((game, _)) = listener.accept().await {
        // Lost for a moment, and the player is joining again.
        if world.close_reason().is_some() {
            let Ok((again, voice)) = enter(&endpoint, &address, token).await else { continue };
            world = again;
            tokio::spawn(talk(world.clone(), voice, Side::Guest(here)));
        }
        let Ok((send, recv)) = world.open_bi().await else { continue };
        tokio::spawn(carry(game, send, recv));
    }
}

async fn visit(invite: &Invite, relays: RelayMode, hidden: bool) -> AppResult<(u16, Visit)> {
    let address = invite.address(&relays).ok_or_else(|| AppError::invalid("this invitation can not be read"))?;
    let key = KEYS.lock().map_err(|e| e.to_string())?.entry(invite.token).or_insert_with(SecretKey::generate).clone();
    let endpoint = endpoint(key, relays, hidden).await?;
    let ready = async {
        let world = enter(&endpoint, &address, invite.token).await?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        Ok((listener.local_addr()?.port(), listener, world))
    }.await;
    match ready {
        Ok((port, listener, world)) => {
            let offer = tokio::spawn(offer(listener, endpoint.clone(), address, invite.token, world));
            Ok((port, Visit { endpoint, offer }))
        }
        Err(e) => {
            endpoint.close().await;
            Err(e)
        }
    }
}

/// A protected game whose network the player turned off.
fn out_of_reach() -> AppError {
    AppError::new("world_sandbox", "the sandbox does not let this game reach the launcher")
}

#[derive(Serialize)]
pub struct OpenWorld {
    instance_id: String,
    sharing: bool,
}

#[tauri::command]
pub fn open_worlds() -> Vec<OpenWorld> {
    WORLDS.lock().map(|worlds| worlds.iter()
        .map(|(id, w)| OpenWorld { instance_id: id.clone(), sharing: w.tunnel.is_some() }).collect()).unwrap_or_default()
}

/// A new invitation for one friend, as a link that goes into a message.
#[tauri::command]
pub async fn invite_to_world(app: AppHandle, state: State<'_, AppState>, id: String, code: Option<String>) -> AppResult<String> {
    // One at a time, so two quick clicks do not start two tunnels.
    static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = STARTING.lock().await;
    let not_open = || AppError::new("world_closed", "the world is not open to LAN");

    let (port, tunnel) = WORLDS.lock().map_err(|e| e.to_string())?.get(&id)
        .map(|w| (w.port, w.tunnel.clone())).ok_or_else(not_open)?;
    let protected = state.sandboxed.lock().map_err(|e| e.to_string())?.get(&id).cloned();
    let unreachable = || if protected.is_some() { out_of_reach() } else { not_open() };
    let helper = match (&tunnel, &protected) {
        (Some((.., helper)), _) => helper.clone(),
        (None, Some(java_home)) if cfg!(windows) => Some(Arc::new(Helper::start(java_home).await.map_err(|e| {
            log::warn!("world helper: {e}");
            out_of_reach()
        })?)),
        _ => None,
    };
    // The port came from the log: make sure it is Minecraft before letting anybody at it.
    let world = reach(helper.as_deref(), port).await.ok_or_else(unreachable)?;
    timeout(Duration::from_secs(3), super::ping::do_ping(world, &Ipv4Addr::LOCALHOST.to_string(), port)).await
        .ok().and_then(Result::ok).ok_or_else(unreachable)?;

    let (endpoint, invites, _) = match tunnel {
        Some(tunnel) => tunnel,
        None => {
            let endpoint = endpoint(SecretKey::generate(), relays(), super::settings::load()?.hide_address).await?;
            let invites = Invites::default();
            let mut worlds = WORLDS.lock().map_err(|e| e.to_string())?;
            let Some(world) = worlds.get_mut(&id).filter(|w| w.port == port) else {
                shut(Some(World { port, tunnel: Some((endpoint, invites, helper)) }));
                return Err(not_open());
            };
            world.tunnel = Some((endpoint.clone(), invites.clone(), helper.clone()));
            drop(worlds);
            tokio::spawn(host(endpoint.clone(), id.clone(), port, invites.clone(), helper.clone()));
            changed(&app, &id, true, true);
            (endpoint, invites, helper)
        }
    };
    timeout(CONNECT, endpoint.online()).await.map_err(|_| AppError::network("the relay did not answer"))?;
    let relay = endpoint.addr().relay_urls().next().ok_or_else(|| AppError::network("no relay"))?.to_string();

    let instance: Instance = store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let token = Uuid::new_v4();
    invites.lock().map_err(|e| e.to_string())?.insert(token, None);
    Ok(Invite {
        host: endpoint.id().to_string(),
        relay,
        token,
        name: instance.name,
        mc: instance.mc_version,
        loader: serde_json::to_value(&instance.loader).ok().and_then(|l| l["type"].as_str().map(str::to_string)).unwrap_or_default(),
        code,
    }.link())
}

/// Friends lose the way in; the world stays open to LAN.
#[tauri::command]
pub fn stop_sharing_world(app: AppHandle, id: String) {
    let tunnel = WORLDS.lock().ok().and_then(|mut worlds| worlds.get_mut(&id).and_then(|w| w.tunnel.take()));
    if tunnel.is_some() { changed(&app, &id, true, false); }
    shut(Some(World { port: 0, tunnel }));
}

/// Connects to the friend's world and returns the port the game should join.
#[tauri::command]
pub async fn join_world(state: State<'_, AppState>, id: String, invite: String, without_sandbox: bool) -> AppResult<u16> {
    if state.running.lock().is_ok_and(|running| running.contains(&id)) {
        return Err(AppError::busy("instance is already running"));
    }
    let invite = Invite::read(&invite).ok_or_else(|| AppError::invalid("this invitation can not be read"))?;
    let instance: Instance = store::read_json(&paths::instance_config_file(&id))?.ok_or("instance not found")?;
    let settings = super::settings::load()?;
    let sandbox = instance.sandbox.as_ref().unwrap_or(&settings.sandbox);
    if sandbox.enabled && !without_sandbox && !sandbox.network { return Err(out_of_reach()) }

    leave(&id);
    let (port, visit) = visit(&invite, relays(), settings.hide_address).await?;
    if let Ok(mut visits) = VISITS.lock() { visits.insert(id, visit); }
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_tells_when_the_world_opens() {
        for (line, port) in [
            ("[06:28:36] [Server thread/INFO]: Started on 51234", 51234),
            ("[06:28:36] [Server thread/INFO]: Started serving on 51234\r", 51234),
            ("[06:28:36] [Render thread/INFO] [minecraft/IntegratedServer]: Started serving on 25565", 25565),
            ("[23gru2026 06:28:21.835] [Render thread/INFO] [net.minecraft.client.server.IntegratedServer/]: Started serving on 7", 7),
            ("[06:28:36] [Render thread/INFO]: Published LAN server on port 40000", 40000),
        ] {
            assert_eq!(news(line), Some(Some(port)), "{line}");
        }
        assert_eq!(news("[06:28:36] [Server thread/INFO]: Stopping server"), Some(None));
        assert_eq!(news("[06:28:36] [Server thread/INFO]: Unpublishing integrated server (was on port 40000)"), Some(None));
        for line in [
            "[06:28:36] [Render thread/INFO]: [CHAT] Started serving on 22",
            "[06:28:36] [Render thread/INFO]: [CHAT] x]: Started serving on 22",
            "[06:28:36] [Server thread/INFO]: <Eve> Started serving on 22",
            "[06:28:36] [Server thread/INFO]: [Not Secure] <Eve> x]: Published LAN server on port 22",
            "[06:28:36] [Server thread/INFO]: <Eve> Stopping server",
            "[06:28:36] [Server thread/INFO]: Started serving on 22 and more",
            "[06:28:36] [Server thread/INFO]: Started serving on 99999",
            "[06:28:36] [Render thread/INFO]: Published LAN server on port 0",
            "[06:28:36] [Server thread/INFO]: System chat: Started serving on 22",
            "Eve]: Started serving on 22",
            "Started serving on 22",
        ] {
            assert_eq!(news(line), None, "{line}");
        }
    }

    #[test]
    fn the_log_tells_where_plasmo_voice_listens() {
        for line in [
            "[18:45:25] [Server thread/INFO]: [PlasmoVoice] NioDatagramChannel UDP server is started on /[0:0:0:0:0:0:0:0]:53480",
            "[18:45:25] [Server thread/INFO] [PlasmoVoice/]: NioDatagramChannel UDP server is started on /0.0.0.0:53480\r",
            "[18:45:25] [Server thread/INFO]: [PlasmoVoice] UDP server is started on /0.0.0.0:53480",
            "[18:45:25] [Server thread/INFO]: [PlasmoVoice] Bound 16 EpollDatagramChannel UDP server instances with SO_REUSEPORT on /0.0.0.0:53480",
        ] {
            assert_eq!(plasmo(line), Some(53480), "{line}");
        }
        for line in [
            "[18:45:25] [Server thread/INFO]: <Eve> NioDatagramChannel UDP server is started on /0.0.0.0:22",
            "[18:45:25] [Server thread/INFO]: [Not Secure] [PlasmoVoice] UDP server is started on /0.0.0.0:22",
            "[18:45:25] [Render thread/INFO]: [CHAT] UDP server is started on /0.0.0.0:22",
            "[18:45:25] [Server thread/INFO]: System chat: [PlasmoVoice] UDP server is started on /0.0.0.0:22",
            "[18:45:25] [Server thread/INFO]: [PlasmoVoice] UDP server is started on /0.0.0.0:0",
            "[18:45:25] [Server thread/INFO]: [PlasmoVoice] UDP server is stopped",
        ] {
            assert_eq!(plasmo(line), None, "{line}");
        }
    }

    fn invite(host: &str, relay: &str) -> Invite {
        Invite { host: host.into(), relay: relay.into(), token: Uuid::new_v4(), name: "Zażółć".into(), mc: "1.21.1".into(), loader: "fabric".into(), code: None }
    }

    #[test]
    fn an_invitation_reads_back_and_trusts_only_known_relays() {
        let ours = relays().relay_map().urls::<Vec<_>>()[0].to_string();
        let host = SecretKey::generate().public().to_string();
        let good = invite(&host, &ours);
        assert_eq!(Invite::read(&good.link()), Some(good.clone()));
        assert!(good.address(&relays()).is_some());
        assert!(invite(&host, "https://evil.example").address(&relays()).is_none());
        assert!(invite("nonsense", &ours).address(&relays()).is_none());
        for link in ["", "spectra://world/", "spectra://world/%%%", "spectra://world/e30", "https://usespectra.app/x"] {
            assert!(Invite::read(link).is_none(), "{link}");
        }
    }

    #[test]
    fn an_invitation_belongs_to_whoever_used_it_first() {
        let (first, second) = (SecretKey::generate().public(), SecretKey::generate().public());
        let token = Uuid::new_v4();
        let invites: Invites = Arc::new(Mutex::new(HashMap::from([(token, None)])));
        assert!(!admit(&invites, Uuid::new_v4(), first));
        assert!(admit(&invites, token, first));
        assert!(admit(&invites, token, first));
        assert!(!admit(&invites, token, second));
    }

    /// Stands in for the game: sends everything back.
    async fn echo() -> u16 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut game, _)) = listener.accept().await {
                tokio::spawn(async move { let (mut r, mut w) = game.split(); let _ = tokio::io::copy(&mut r, &mut w).await; });
            }
        });
        port
    }

    async fn there_and_back(port: u16, size: usize) -> std::io::Result<Duration> {
        let started = std::time::Instant::now();
        let mut game = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        let sent: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let (mut r, mut w) = game.split();
        let mut got = vec![0; size];
        let (_, read) = tokio::join!(async { w.write_all(&sent).await }, r.read_exact(&mut got));
        read?;
        assert!(got == sent);
        Ok(started.elapsed())
    }

    /// Stands in for a voice chat: says everything back to whoever spoke.
    async fn voice_echo() -> u16 {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = socket.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut packet = [0; 2048];
            loop { if let Ok((size, from)) = socket.recv_from(&mut packet).await { let _ = socket.send_to(&packet[..size], from).await; } }
        });
        port
    }

    /// A game that starts talking, and what it hears back.
    async fn heard(here: Ipv4Addr, port: u16, size: usize) -> Option<Duration> {
        let game = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let (sound, mut back) = (vec![port as u8; size], [0; 2048]);
        for _ in 0..10 {
            let started = std::time::Instant::now();
            game.send_to(&sound, (here, port)).await.unwrap();
            if let Ok(Ok((size, _))) = timeout(Duration::from_millis(300), game.recv_from(&mut back)).await {
                assert_eq!(back[..size], sound);
                return Some(started.elapsed());
            }
        }
        None
    }

    /// The friend's computer is 127.0.0.2 here, since both sides use the same port numbers.
    #[tokio::test]
    #[cfg(not(target_os = "macos"))]
    async fn voices_go_through_the_tunnel_next_to_the_game() {
        let near = |key: SecretKey| Endpoint::builder(presets::Minimal).secret_key(key).alpns(vec![ALPN.to_vec()])
            .relay_mode(RelayMode::Disabled).clear_ip_transports().bind_addr((Ipv4Addr::LOCALHOST, 0)).unwrap().bind();
        let (simple, plasmo, other) = (voice_echo().await, voice_echo().await, voice_echo().await);
        PLASMO.lock().unwrap().insert("voices".into(), plasmo);
        let home = near(SecretKey::generate()).await.unwrap();
        let token = Uuid::new_v4();
        tokio::spawn(host(home.clone(), "voices".into(), simple, Arc::new(Mutex::new(HashMap::from([(token, None)]))), None));

        let address = EndpointAddr::new(home.id()).with_ip_addr(home.bound_sockets()[0]);
        let guest = near(SecretKey::generate()).await.unwrap();
        let (tunnel, mut ports) = enter(&guest, &address, token).await.unwrap();
        assert_eq!(ports, [simple, plasmo]);
        ports.push(other);
        let here = Ipv4Addr::new(127, 0, 0, 2);
        tokio::spawn(talk(tunnel, ports, Side::Guest(here.into())));
        for (port, size) in [(simple, 1), (plasmo, 300), (simple, 1100)] {
            assert!(heard(here, port, size).await.is_some(), "{size} bytes");
        }
        assert!(heard(here, other, 1).await.is_none(), "only the voice chat is let in");
    }

    /// As in the sandbox, but the helper runs like any other program here.
    #[tokio::test]
    #[cfg(not(target_os = "macos"))]
    async fn the_helper_carries_the_game_and_its_voices() {
        let folder = std::env::temp_dir().join(format!("spectra-world-helper-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("WorldHelper.class"), super::super::sandbox::WORLD_HELPER).unwrap();
        let helper = Helper::new().await.unwrap();
        let calls = helper.calls.local_addr().unwrap();
        // Somebody else calls first and is not listened to.
        let mut stranger = TcpStream::connect(calls).await.unwrap();
        stranger.write_all(&[b'x'; 32]).await.unwrap();
        let mut program = tokio::process::Command::new("java").arg("-cp").arg(&folder).arg("WorldHelper")
            .arg(calls.port().to_string()).arg(&helper.key).kill_on_drop(true).spawn().unwrap();

        everything_gets_through(helper).await;
        assert!(stranger.read(&mut [0; 4]).await.is_ok_and(|told| told == 0) || stranger.write_all(b"x").await.is_err());
        assert!(timeout(ANSWER, program.wait()).await.expect("it ends when nobody shares the world").unwrap().success());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    #[cfg(windows)]
    #[ignore = "starts a real sandbox; set SPECTRA_DATA_DIR and SPECTRA_SMOKE_JAVA, needs target/debug/app.exe"]
    async fn the_helper_works_in_the_sandbox() {
        assert!(std::env::var_os("SPECTRA_DATA_DIR").is_some(), "never run this on the player's own data");
        everything_gets_through(Helper::start(Path::new(&std::env::var_os("SPECTRA_SMOKE_JAVA").unwrap())).await.unwrap()).await;
    }

    #[cfg(not(target_os = "macos"))]
    async fn everything_gets_through(helper: Helper) {
        let (game, voices) = (echo().await, voice_echo().await);
        let bytes: Vec<u8> = (0..3u32 << 20).map(|n| (n % 251) as u8).collect();
        // Two at once, and each one ends when its side says so.
        let there_and_back = || async {
            let (mut back, mut there) = reach(Some(&helper), game).await.unwrap().into_split();
            let mut heard = Vec::new();
            let (sent, _) = tokio::join!(async { there.write_all(&bytes).await?; there.shutdown().await }, back.read_to_end(&mut heard));
            sent.unwrap();
            heard == bytes
        };
        assert_eq!(timeout(CONNECT, async { tokio::join!(there_and_back(), there_and_back()) }).await, Ok((true, true)));
        // Nobody listens there, and the helper goes on.
        let mut closed = reach(Some(&helper), 1).await.unwrap();
        assert!(!matches!(timeout(ANSWER, closed.read(&mut [0; 1])).await.unwrap(), Ok(1)));

        let near = |key: SecretKey| Endpoint::builder(presets::Minimal).secret_key(key).alpns(vec![ALPN.to_vec()])
            .relay_mode(RelayMode::Disabled).clear_ip_transports().bind_addr((Ipv4Addr::LOCALHOST, 0)).unwrap().bind();
        let (home, guest) = (near(SecretKey::generate()).await.unwrap(), near(SecretKey::generate()).await.unwrap());
        let token = Uuid::new_v4();
        let hosting = tokio::spawn(host(home.clone(), "helped".into(), voices, Arc::new(Mutex::new(HashMap::from([(token, None)]))), Some(Arc::new(helper))));
        let (tunnel, ports) = enter(&guest, &EndpointAddr::new(home.id()).with_ip_addr(home.bound_sockets()[0]), token).await.unwrap();
        let here = Ipv4Addr::new(127, 0, 0, 3);
        tokio::spawn(talk(tunnel, ports, Side::Guest(here.into())));
        for size in [1, 1100] { assert!(heard(here, voices, size).await.is_some(), "{size} bytes"); }
        home.close().await;
        hosting.await.unwrap();
    }

    /// Two launchers over the real relays, once directly and once with the address hidden.
    #[tokio::test]
    #[ignore = "uses the relay; SPECTRA_RELAY names another one"]
    async fn a_friend_reaches_the_game_through_the_tunnel() {
        for hidden in [false, true] {
            let game = echo().await;
            let home = endpoint(SecretKey::generate(), relays(), hidden).await.unwrap();
            timeout(CONNECT, home.online()).await.unwrap();
            let relay = home.addr().relay_urls().next().unwrap().to_string();
            let invites = Invites::default();
            tokio::spawn(host(home.clone(), String::new(), game, invites.clone(), None));

            let good = invite(&home.id().to_string(), &relay);
            assert_eq!(visit(&good, relays(), hidden).await.err().unwrap().code, "world_invite_used");
            invites.lock().unwrap().insert(good.token, None);
            let started = std::time::Instant::now();
            let (port, guest) = visit(&good, relays(), hidden).await.unwrap();
            let connected = started.elapsed();
            let small = there_and_back(port, 64).await.unwrap();
            let size = if hidden { 256 << 10 } else { 4 << 20 };
            let big = there_and_back(port, size).await.unwrap();
            println!("hidden {hidden}: connected in {connected:?}, 64 B in {small:?}, {} KB there and back in {big:?}", size >> 10);

            // Somebody who copied the invitation is turned away.
            KEYS.lock().unwrap().remove(&good.token);
            assert_eq!(visit(&good, relays(), hidden).await.err().unwrap().code, "world_invite_used");

            home.close().await;
            assert!(there_and_back(port, 64).await.is_err());
            guest.offer.abort();
            guest.endpoint.close().await;
            assert_eq!(visit(&good, relays(), hidden).await.err().unwrap().code, "world_closed");
        }
    }
}
