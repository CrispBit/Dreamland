//! WebRTC on a web page: the browser's own.

use super::News;
use crate::How;
use crate::code::Code;
use async_channel::Sender;
use std::future::Future;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    MessageEvent, RtcConfiguration, RtcDataChannel, RtcDataChannelInit, RtcDataChannelType, RtcIceCandidateInit, RtcIceGatheringState,
    RtcIceServer, RtcPeerConnection, RtcPeerConnectionState, RtcSdpType, RtcSessionDescriptionInit,
};

pub fn spawn(f: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(f);
}

fn say(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>()
        .map_or_else(|| format!("{e:?}"), |e| String::from(e.message()))
}

pub struct Peer {
    pc: RtcPeerConnection,
    /// Sure, fast.
    ways: Vec<RtcDataChannel>,
    /// The browser calls these for as long as they are here.
    ears: Vec<Closure<dyn FnMut()>>,
    _mail: Vec<Closure<dyn FnMut(MessageEvent)>>,
}

impl Peer {
    pub async fn new(stun: Option<&str>, tell: Sender<News>) -> Result<Self, String> {
        let config = RtcConfiguration::new();
        if let Some(s) = stun {
            let server = RtcIceServer::new();
            server.set_urls(&s.into());
            config.set_ice_servers(&js_sys::Array::of1(&server));
        }
        let pc = RtcPeerConnection::new_with_configuration(&config).map_err(say)?;
        let (mut ways, mut ears, mut mail) = (vec![], vec![], vec![]);
        for (id, how) in [How::Sure, How::Fast].into_iter().enumerate() {
            let init = RtcDataChannelInit::new();
            init.set_negotiated(true);
            init.set_id(id as u16);
            init.set_ordered(how == How::Sure);
            if how == How::Fast {
                init.set_max_retransmits(0);
            }
            let way = pc.create_data_channel_with_data_channel_dict(if how == How::Sure { "sure" } else { "fast" }, &init);
            way.set_binary_type(RtcDataChannelType::Arraybuffer);
            let t = tell.clone();
            let opened = Closure::<dyn FnMut()>::new(move || drop(t.try_send(News::Open)));
            way.set_onopen(Some(opened.as_ref().unchecked_ref()));
            let t = tell.clone();
            let gone = Closure::<dyn FnMut()>::new(move || drop(t.try_send(News::Gone)));
            way.set_onclose(Some(gone.as_ref().unchecked_ref()));
            let t = tell.clone();
            let came = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
                if let Ok(data) = e.data().dyn_into::<js_sys::ArrayBuffer>() {
                    let _ = t.try_send(News::Come(how, js_sys::Uint8Array::new(&data).to_vec()));
                }
            });
            way.set_onmessage(Some(came.as_ref().unchecked_ref()));
            ears.extend([opened, gone]);
            mail.push(came);
            ways.push(way);
        }
        let (t, p) = (tell.clone(), pc.clone());
        let looked = Closure::<dyn FnMut()>::new(move || {
            if p.ice_gathering_state() == RtcIceGatheringState::Complete {
                let _ = t.try_send(News::Looked);
            }
        });
        pc.set_onicegatheringstatechange(Some(looked.as_ref().unchecked_ref()));
        let p = pc.clone();
        let changed = Closure::<dyn FnMut()>::new(move || {
            let state = p.connection_state();
            log::debug!("connection {state:?}");
            if matches!(state, RtcPeerConnectionState::Failed | RtcPeerConnectionState::Closed) {
                let _ = tell.try_send(News::Gone);
            }
        });
        pc.set_onconnectionstatechange(Some(changed.as_ref().unchecked_ref()));
        // Leaving the page, or reloading it: tell the other side at once.
        let p = pc.clone();
        let leave = Closure::<dyn FnMut()>::new(move || p.close());
        if let Some(w) = web_sys::window() {
            let _ = w.add_event_listener_with_callback("pagehide", leave.as_ref().unchecked_ref());
        }
        ears.extend([looked, changed, leave]);
        Ok(Self {
            pc,
            ways,
            ears,
            _mail: mail,
        })
    }

    async fn set(&self, ours: bool, kind: RtcSdpType, sdp: &str) -> Result<(), String> {
        let d = RtcSessionDescriptionInit::new(kind);
        d.set_sdp(sdp);
        let done = if ours {
            self.pc.set_local_description(&d)
        } else {
            self.pc.set_remote_description(&d)
        };
        JsFuture::from(done).await.map(drop).map_err(say)
    }

    /// Make an offer, or answer this one, and start looking for our addresses.
    pub async fn begin(&self, offer: Option<String>) -> Result<(), String> {
        let (kind, made) = match offer {
            None => (RtcSdpType::Offer, self.pc.create_offer()),
            Some(sdp) => {
                self.set(false, RtcSdpType::Offer, &sdp).await?;
                (RtcSdpType::Answer, self.pc.create_answer())
            }
        };
        let made = JsFuture::from(made).await.map_err(say)?;
        let sdp = js_sys::Reflect::get(&made, &"sdp".into()).map_err(say)?;
        self.set(true, kind, &sdp.as_string().ok_or("no description")?).await
    }

    /// Our description, with all the addresses found so far.
    pub async fn described(&self) -> Option<String> {
        self.pc.local_description().map(|d| d.sdp())
    }

    pub async fn accept(&self, answer: &str) -> Result<(), String> {
        self.set(false, RtcSdpType::Answer, answer).await
    }

    /// A browser stops knocking at an address after some seconds, and starts again if it is told the
    /// address again. Whoever invited keeps its door open by itself.
    pub async fn remind(&self, invitation: Option<&Code>) {
        for c in invitation.iter().flat_map(|c| c.candidates()) {
            let init = RtcIceCandidateInit::new(&c);
            init.set_sdp_mid(Some("0"));
            init.set_sdp_m_line_index(Some(0));
            if let Err(e) = JsFuture::from(self.pc.add_ice_candidate_with_opt_rtc_ice_candidate_init(Some(&init))).await {
                log::debug!("could not try {c} again: {}", say(e));
            }
        }
    }

    pub async fn send(&self, how: How, data: Vec<u8>) {
        if let Err(e) = self.ways[usize::from(how == How::Fast)].send_with_u8_array(&data) {
            log::debug!("not sent: {}", say(e));
        }
    }

    pub async fn close(&self) {
        self.pc.close();
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        for w in &self.ways {
            w.set_onopen(None);
            w.set_onclose(None);
            w.set_onmessage(None);
        }
        self.pc.set_onicegatheringstatechange(None);
        self.pc.set_onconnectionstatechange(None);
        if let (Some(w), Some(leave)) = (web_sys::window(), self.ears.last()) {
            let _ = w.remove_event_listener_with_callback("pagehide", leave.as_ref().unchecked_ref());
        }
        self.pc.close();
    }
}
