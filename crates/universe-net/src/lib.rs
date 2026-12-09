//! Peer-to-peer networking.
//!
//! The network runs on its own thread with a Tokio runtime, so the game loop
//! never blocks on I/O. The game talks to it through [`NetHandle`]: it sends
//! [`NetCommand`]s and polls [`NetEvent`]s once per frame. Offline play simply
//! never spawns a handle.

pub mod protocol;

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use futures::StreamExt;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::swarm::dial_opts::{DialOpts, PeerCondition};
use libp2p::swarm::{NetworkBehaviour, SwarmEvent};
use libp2p::{Multiaddr, PeerId, gossipsub, identify, mdns, noise, tcp, yamux};
use tokio::sync::mpsc as tmpsc;

pub use libp2p::{Multiaddr as Address, PeerId as Peer};

/// Gossip topic for world-state announcements.
pub const TOPIC_WORLD: &str = "universe/world/1";

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("transport setup failed: {0}")]
    Transport(String),
    #[error("behaviour setup failed: {0}")]
    Behaviour(String),
    #[error("cannot listen on {addr}: {reason}")]
    Listen { addr: Multiaddr, reason: String },
    #[error("network thread failed to start")]
    Startup,
}

/// Network configuration.
#[derive(Debug, Clone)]
pub struct NetConfig {
    /// Addresses to listen on (`/ip4/0.0.0.0/udp/0/quic-v1`, `/ip4/0.0.0.0/tcp/0`).
    pub listen: Vec<Multiaddr>,
    /// Peers to dial at startup.
    pub bootstrap: Vec<Multiaddr>,
    /// Discover peers on the local network with mDNS.
    pub mdns: bool,
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            listen: vec![
                "/ip4/0.0.0.0/udp/0/quic-v1"
                    .parse()
                    .expect("valid multiaddr"),
                "/ip4/0.0.0.0/tcp/0".parse().expect("valid multiaddr"),
            ],
            bootstrap: Vec::new(),
            mdns: true,
        }
    }
}

/// Requests from the game to the network.
#[derive(Debug, Clone)]
pub enum NetCommand {
    /// Join a topic (e.g. [`protocol::world_topic`]) to receive its messages.
    Subscribe(String),
    Publish {
        topic: String,
        data: Vec<u8>,
    },
    Dial(Multiaddr),
    Shutdown,
}

/// Notifications from the network to the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetEvent {
    Listening(Multiaddr),
    PeerConnected(PeerId),
    PeerDisconnected(PeerId),
    Message {
        topic: String,
        from: PeerId,
        data: Vec<u8>,
    },
}

#[derive(NetworkBehaviour)]
struct Behaviour {
    gossipsub: gossipsub::Behaviour,
    identify: identify::Behaviour,
    mdns: Toggle<mdns::tokio::Behaviour>,
}

/// Owner of the network thread. Dropping it shuts the network down.
#[derive(Debug)]
pub struct NetHandle {
    local_peer_id: PeerId,
    commands: tmpsc::UnboundedSender<NetCommand>,
    events: Mutex<mpsc::Receiver<NetEvent>>,
    thread: Option<JoinHandle<()>>,
}

impl NetHandle {
    /// Starts the network on a background thread.
    pub fn spawn(config: NetConfig) -> Result<Self, NetError> {
        let (cmd_tx, cmd_rx) = tmpsc::unbounded_channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<PeerId, NetError>>();

        let thread = std::thread::Builder::new()
            .name("universe-net".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(NetError::Transport(e.to_string())));
                        return;
                    }
                };
                rt.block_on(async move {
                    match build_swarm(&config) {
                        Ok(swarm) => {
                            let _ = ready_tx.send(Ok(*swarm.local_peer_id()));
                            run(swarm, config, cmd_rx, evt_tx).await;
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                        }
                    }
                });
            })
            .map_err(|_| NetError::Startup)?;

        let local_peer_id = ready_rx.recv().map_err(|_| NetError::Startup)??;
        Ok(Self {
            local_peer_id,
            commands: cmd_tx,
            events: Mutex::new(evt_rx),
            thread: Some(thread),
        })
    }

    #[must_use]
    pub fn local_peer_id(&self) -> PeerId {
        self.local_peer_id
    }

    /// Queues a command; returns `false` if the network has stopped.
    pub fn send(&self, command: NetCommand) -> bool {
        self.commands.send(command).is_ok()
    }

    /// Drains all pending events without blocking.
    pub fn poll(&self) -> Vec<NetEvent> {
        let rx = self.events.lock().expect("net event lock poisoned");
        rx.try_iter().collect()
    }

    /// Waits up to `timeout` for the next event (tests, tooling).
    pub fn recv_timeout(&self, timeout: Duration) -> Option<NetEvent> {
        let rx = self.events.lock().expect("net event lock poisoned");
        rx.recv_timeout(timeout).ok()
    }
}

impl Drop for NetHandle {
    fn drop(&mut self) {
        let _ = self.commands.send(NetCommand::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn build_swarm(config: &NetConfig) -> Result<libp2p::Swarm<Behaviour>, NetError> {
    let mdns_enabled = config.mdns;
    let swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_tcp(
            tcp::Config::default(),
            noise::Config::new,
            yamux::Config::default,
        )
        .map_err(|e| NetError::Transport(e.to_string()))?
        .with_quic()
        .with_behaviour(|key| {
            let mut gossipsub = gossipsub::Behaviour::new(
                gossipsub::MessageAuthenticity::Signed(key.clone()),
                gossipsub::Config::default(),
            )?;
            // Peer scoring lets gossipsub prune and graylist misbehaving peers.
            gossipsub.with_peer_score(
                gossipsub::PeerScoreParams::default(),
                gossipsub::PeerScoreThresholds::default(),
            )?;
            let identify = identify::Behaviour::new(identify::Config::new(
                format!("/universe/{}", universe_core::PROTOCOL_VERSION),
                key.public(),
            ));
            let mdns = if mdns_enabled {
                Some(mdns::tokio::Behaviour::new(
                    mdns::Config::default(),
                    key.public().to_peer_id(),
                )?)
            } else {
                None
            };
            Ok(Behaviour {
                gossipsub,
                identify,
                mdns: Toggle::from(mdns),
            })
        })
        .map_err(|e| NetError::Behaviour(e.to_string()))?
        .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_mins(1)))
        .build();
    Ok(swarm)
}

async fn run(
    mut swarm: libp2p::Swarm<Behaviour>,
    config: NetConfig,
    mut commands: tmpsc::UnboundedReceiver<NetCommand>,
    events: mpsc::Sender<NetEvent>,
) {
    let world = gossipsub::IdentTopic::new(TOPIC_WORLD);
    if let Err(e) = swarm.behaviour_mut().gossipsub.subscribe(&world) {
        tracing::warn!("gossipsub subscribe failed: {e}");
    }
    for addr in &config.listen {
        if let Err(e) = swarm.listen_on(addr.clone()) {
            tracing::warn!("cannot listen on {addr}: {e}");
        }
    }
    for addr in &config.bootstrap {
        if let Err(e) = swarm.dial(addr.clone()) {
            tracing::warn!("cannot dial {addr}: {e}");
        }
    }

    loop {
        tokio::select! {
            cmd = commands.recv() => match cmd {
                None | Some(NetCommand::Shutdown) => break,
                Some(NetCommand::Dial(addr)) => {
                    if let Err(e) = swarm.dial(addr.clone()) {
                        tracing::warn!("cannot dial {addr}: {e}");
                    }
                }
                Some(NetCommand::Subscribe(topic)) => {
                    let topic = gossipsub::IdentTopic::new(topic);
                    if let Err(e) = swarm.behaviour_mut().gossipsub.subscribe(&topic) {
                        tracing::warn!("gossipsub subscribe failed: {e}");
                    }
                }
                Some(NetCommand::Publish { topic, data }) => {
                    let topic = gossipsub::IdentTopic::new(topic);
                    if let Err(e) = swarm.behaviour_mut().gossipsub.publish(topic, data) {
                        tracing::debug!("publish failed: {e}");
                    }
                }
            },
            event = swarm.select_next_some() => {
                if let Some(e) = translate(&mut swarm, event) && events.send(e).is_err() {
                    break;
                }
            }
        }
    }
}

fn translate(
    swarm: &mut libp2p::Swarm<Behaviour>,
    event: SwarmEvent<BehaviourEvent>,
) -> Option<NetEvent> {
    match event {
        SwarmEvent::NewListenAddr { address, .. } => Some(NetEvent::Listening(address)),
        // The mesh is left to gossipsub: explicit peers would bypass its scoring.
        SwarmEvent::ConnectionEstablished { peer_id, .. } => Some(NetEvent::PeerConnected(peer_id)),
        SwarmEvent::ConnectionClosed {
            peer_id,
            num_established: 0,
            ..
        } => Some(NetEvent::PeerDisconnected(peer_id)),
        SwarmEvent::Behaviour(BehaviourEvent::Mdns(mdns::Event::Discovered(peers))) => {
            // mDNS answers are unauthenticated: dial only same-LAN addresses, by
            // peer id, and only peers we are not already connected to or dialing.
            let mut by_peer: HashMap<PeerId, Vec<Multiaddr>> = HashMap::new();
            for (peer, addr) in peers {
                if is_lan_address(&addr) {
                    by_peer.entry(peer).or_default().push(addr);
                }
            }
            for (peer, addrs) in by_peer {
                let opts = DialOpts::peer_id(peer)
                    .condition(PeerCondition::DisconnectedAndNotDialing)
                    .addresses(addrs)
                    .build();
                let _ = swarm.dial(opts);
            }
            None
        }
        SwarmEvent::Behaviour(BehaviourEvent::Gossipsub(gossipsub::Event::Message {
            message,
            ..
        })) => Some(NetEvent::Message {
            topic: message.topic.into_string(),
            from: message.source?,
            data: message.data,
        }),
        _ => None,
    }
}

/// True for private or link-local addresses: what a genuine LAN peer announces.
/// Loopback, unspecified and public addresses are rejected.
fn is_lan_address(addr: &Multiaddr) -> bool {
    match addr.iter().next() {
        Some(Protocol::Ip4(ip)) => ip.is_private() || ip.is_link_local(),
        Some(Protocol::Ip6(ip)) => {
            let first = ip.segments()[0];
            // fc00::/7 unique local, fe80::/10 link local
            (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_only() -> NetConfig {
        NetConfig {
            listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()],
            bootstrap: Vec::new(),
            mdns: false,
        }
    }

    fn wait_for(handle: &NetHandle, pred: impl Fn(&NetEvent) -> bool) -> Option<NetEvent> {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if let Some(e) = handle.recv_timeout(Duration::from_millis(200))
                && pred(&e)
            {
                return Some(e);
            }
        }
        None
    }

    #[test]
    fn mdns_dials_only_lan_addresses() {
        let lan = |s: &str| is_lan_address(&s.parse().unwrap());
        assert!(lan("/ip4/192.168.1.20/udp/4001/quic-v1"));
        assert!(lan("/ip4/10.0.0.5/tcp/4001"));
        assert!(lan("/ip6/fe80::1/tcp/4001"));
        assert!(!lan("/ip4/127.0.0.1/tcp/4001"));
        assert!(!lan("/ip4/0.0.0.0/tcp/4001"));
        assert!(!lan("/ip4/8.8.8.8/tcp/4001"));
        assert!(!lan("/ip6/::1/tcp/4001"));
        assert!(!lan("/dns4/example.com/tcp/4001"));
    }

    #[test]
    fn two_peers_connect_over_loopback() {
        let a = NetHandle::spawn(local_only()).unwrap();
        let Some(NetEvent::Listening(addr)) = wait_for(&a, |e| matches!(e, NetEvent::Listening(_)))
        else {
            panic!("node a never listened");
        };
        let b = NetHandle::spawn(NetConfig {
            bootstrap: vec![addr],
            ..local_only()
        })
        .unwrap();
        let b_id = b.local_peer_id();
        assert!(wait_for(&a, |e| *e == NetEvent::PeerConnected(b_id)).is_some());
    }

    #[test]
    fn peers_in_the_same_world_exchange_messages() {
        let topic = protocol::world_topic(7, 1);
        let a = NetHandle::spawn(local_only()).unwrap();
        let Some(NetEvent::Listening(addr)) = wait_for(&a, |e| matches!(e, NetEvent::Listening(_)))
        else {
            panic!("node a never listened");
        };
        let b = NetHandle::spawn(NetConfig {
            bootstrap: vec![addr],
            ..local_only()
        })
        .unwrap();
        a.send(NetCommand::Subscribe(topic.clone()));
        b.send(NetCommand::Subscribe(topic.clone()));
        let hello = protocol::GameMessage::Chat("hello".into()).encode();
        // Gossipsub needs a heartbeat to graft the mesh: publish until heard.
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut heard = false;
        while !heard && std::time::Instant::now() < deadline {
            b.send(NetCommand::Publish {
                topic: topic.clone(),
                data: hello.clone(),
            });
            heard = std::iter::from_fn(|| a.recv_timeout(Duration::from_millis(300)))
                .take(10)
                .any(|e| matches!(&e, NetEvent::Message { topic: t, data, .. } if *t == topic && *data == hello));
        }
        assert!(heard, "a never received b's message");
    }
}
