//! Bridges the p2p network thread into the ECS.

use bevy::prelude::*;
use universe_net::protocol::{GameMessage, world_topic};
use universe_net::{NetCommand, NetConfig, NetEvent, NetHandle};

use crate::session::Session;
use crate::settings::Settings;

#[derive(Debug)]
pub struct NetworkPlugin {
    config: NetConfig,
}

impl NetworkPlugin {
    pub fn new(settings: &Settings) -> Self {
        let mut config = NetConfig::default();
        for peer in &settings.peers {
            match peer.parse() {
                Ok(addr) => config.bootstrap.push(addr),
                Err(e) => warn!("ignoring peer {peer}: {e}"),
            }
        }
        Self { config }
    }
}

/// Live network connection and peer count.
#[derive(Resource, Debug)]
pub struct Network {
    pub handle: NetHandle,
    pub peers: usize,
}

/// Game messages to publish on the world topic (dropped when offline).
#[derive(Resource, Debug, Default)]
pub struct Outbox(pub Vec<GameMessage>);

/// Valid game messages received this frame, with the sender's peer id.
#[derive(Resource, Debug, Default)]
pub struct Inbox(pub Vec<(String, GameMessage)>);

impl Network {
    pub fn publish(&self, topic: &str, data: Vec<u8>) {
        self.handle.send(NetCommand::Publish {
            topic: topic.to_owned(),
            data,
        });
    }
}

/// How to connect, kept until a world is chosen online.
#[derive(Resource, Debug, Clone)]
struct Config(NetConfig);

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Config(self.config.clone()))
            .init_resource::<Outbox>()
            .init_resource::<Inbox>()
            .add_systems(
                Update,
                (
                    connect.run_if(resource_added::<Session>),
                    poll_network.run_if(resource_exists::<Network>),
                ),
            )
            .add_systems(Last, flush);
    }
}

/// Joins the network when an online session starts, on the world's topic.
fn connect(mut commands: Commands, session: Res<Session>, config: Res<Config>) {
    if !session.online {
        return;
    }
    match NetHandle::spawn(config.0.clone()) {
        Ok(handle) => {
            info!("p2p online as {}", handle.local_peer_id());
            handle.send(NetCommand::Subscribe(world_topic(
                session.seed,
                session.generation,
            )));
            commands.insert_resource(Network { handle, peers: 0 });
        }
        Err(e) => warn!("p2p unavailable, playing offline: {e}"),
    }
}

/// Publishes queued messages; offline, they are dropped.
fn flush(net: Option<Res<Network>>, session: Option<Res<Session>>, mut outbox: ResMut<Outbox>) {
    let messages = std::mem::take(&mut outbox.0);
    let (Some(net), Some(session)) = (net, session) else {
        return;
    };
    let topic = world_topic(session.seed, session.generation);
    for m in messages {
        net.publish(&topic, m.encode());
    }
}

fn poll_network(mut net: ResMut<Network>, mut inbox: ResMut<Inbox>, session: Res<Session>) {
    inbox.0.clear();
    let ours = world_topic(session.seed, session.generation);
    for event in net.handle.poll() {
        match event {
            NetEvent::Listening(addr) => info!("listening on {addr}"),
            NetEvent::PeerConnected(peer) => {
                net.peers += 1;
                info!("peer connected: {peer}");
            }
            NetEvent::PeerDisconnected(peer) => {
                net.peers = net.peers.saturating_sub(1);
                info!("peer left: {peer}");
            }
            NetEvent::Message { topic, from, .. } if topic != ours => {
                debug!("ignored a message on {topic} from {from}");
            }
            NetEvent::Message { topic, from, data } => match GameMessage::decode(&data) {
                Ok(m) => inbox.0.push((from.to_string(), m)),
                Err(e) => debug!("dropped {} bytes on {topic} from {from}: {e}", data.len()),
            },
        }
    }
}
