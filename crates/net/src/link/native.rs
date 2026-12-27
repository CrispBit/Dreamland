//! WebRTC on the desktop, with the `webrtc` crate.

use super::News;
use crate::How;
use crate::code::Code;
use async_channel::Sender;
use async_trait::async_trait;
use bytes::BytesMut;
use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use webrtc::data_channel::{DataChannel, DataChannelEvent, RTCDataChannelInit};
use webrtc::peer_connection::{
    PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder, RTCIceGatheringState, RTCIceServer,
    RTCPeerConnectionState, RTCSessionDescription, SettingEngineBuilder,
};
use webrtc::runtime::{Runtime, SmolRuntime};

pub fn spawn(f: impl Future<Output = ()> + Send + 'static) {
    // Dropping the handle lets it run on.
    drop(SmolRuntime.spawn(Box::pin(f)));
}

struct Ear(Sender<News>);

#[async_trait]
impl PeerConnectionEventHandler for Ear {
    async fn on_ice_gathering_state_change(&self, state: RTCIceGatheringState) {
        if state == RTCIceGatheringState::Complete {
            let _ = self.0.try_send(News::Looked);
        }
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        log::debug!("connection {state}");
        if matches!(state, RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed) {
            let _ = self.0.try_send(News::Gone);
        }
    }
}

pub struct Peer {
    pc: Arc<dyn PeerConnection>,
    /// Sure, fast.
    ways: [Arc<dyn DataChannel>; 2],
    /// The invitation, exactly as it was made.
    offer: OnceLock<RTCSessionDescription>,
}

impl Peer {
    pub async fn new(stun: Option<&str>, tell: Sender<News>) -> Result<Self, String> {
        let e = |e: webrtc::error::Error| e.to_string();
        let servers = stun.map(|s| RTCIceServer {
            urls: vec![s.into()],
            ..Default::default()
        });
        let settings = SettingEngineBuilder::new()
            // People take minutes to swap codes, so never give up by itself.
            .with_ice_timeouts(Some(Duration::from_secs(5)), Some(Duration::ZERO), Some(Duration::from_secs(2)))
            .with_ice_connection_attempts(Some(Duration::from_millis(200)), Some(u16::MAX))
            // Networks between programs on this machine lead nowhere, and make codes longer.
            .with_interface_filter(Box::new(|name: &str| {
                !["docker", "br-", "veth", "virbr", "vnet"].iter().any(|n| name.starts_with(n))
            }))
            .build();
        let pc = PeerConnectionBuilder::new()
            .with_configuration(
                RTCConfigurationBuilder::new()
                    .with_ice_servers(servers.into_iter().collect())
                    .build(),
            )
            .with_setting_engine(settings)
            .with_runtime(Arc::new(SmolRuntime))
            .with_handler(Arc::new(Ear(tell.clone())))
            .with_udp_addrs(vec!["0.0.0.0:0", "[::]:0"])
            .build()
            .await
            .map_err(e)?;
        let pc: Arc<dyn PeerConnection> = Arc::new(pc);
        let mut ways = vec![];
        for (id, how) in [How::Sure, How::Fast].into_iter().enumerate() {
            let sure = how == How::Sure;
            let init = RTCDataChannelInit {
                ordered: sure,
                max_retransmits: (!sure).then_some(0),
                negotiated: Some(id as u16),
                ..Default::default()
            };
            let way = pc
                .create_data_channel(if sure { "sure" } else { "fast" }, Some(init))
                .await
                .map_err(e)?;
            let (ear, tell) = (way.clone(), tell.clone());
            spawn(async move {
                while let Some(event) = ear.poll().await {
                    let news = match event {
                        DataChannelEvent::OnOpen => News::Open,
                        DataChannelEvent::OnMessage(m) => News::Come(how, m.data.to_vec()),
                        DataChannelEvent::OnClose => News::Gone,
                        _ => continue,
                    };
                    if tell.try_send(news).is_err() {
                        break;
                    }
                }
            });
            ways.push(way);
        }
        let ways = ways.try_into().map_err(|_| "two channels")?;
        Ok(Self {
            pc,
            ways,
            offer: OnceLock::new(),
        })
    }

    /// Make an offer, or answer this one, and start looking for our addresses.
    pub async fn begin(&self, offer: Option<String>) -> Result<(), String> {
        let ours = match offer {
            None => self.pc.create_offer(None).await,
            Some(sdp) => {
                let theirs = RTCSessionDescription::offer(sdp).map_err(|e| e.to_string())?;
                self.pc.set_remote_description(theirs).await.map_err(|e| e.to_string())?;
                self.pc.create_answer(None).await
            }
        };
        let ours = ours.map_err(|e| e.to_string())?;
        let _ = self.offer.set(ours.clone());
        self.pc.set_local_description(ours).await.map_err(|e| e.to_string())
    }

    /// Our description, with all the addresses found so far.
    pub async fn described(&self) -> Option<String> {
        self.pc.local_description().await.map(|d| d.sdp)
    }

    pub async fn accept(&self, answer: &str) -> Result<(), String> {
        let theirs = RTCSessionDescription::answer(answer.into()).map_err(|e| e.to_string())?;
        self.pc.set_remote_description(theirs).await.map_err(|e| e.to_string())
    }

    /// Whoever joined keeps knocking by itself. Whoever invited has nobody to knock at yet, so it asks
    /// for its address again, which keeps the same door open in its router.
    pub async fn remind(&self, invitation: Option<&Code>) {
        if invitation.is_none()
            && self.pc.pending_local_description().await.is_some()
            && let Some(ours) = self.offer.get()
            && let Err(e) = self.pc.set_local_description(ours.clone()).await
        {
            log::debug!("could not look again: {e}");
        }
    }

    pub async fn send(&self, how: How, data: Vec<u8>) {
        let way = &self.ways[usize::from(how == How::Fast)];
        if let Err(e) = way.send(BytesMut::from(&data[..])).await {
            log::debug!("not sent: {e}");
        }
    }

    pub async fn close(&self) {
        let _ = self.pc.close().await;
    }
}
