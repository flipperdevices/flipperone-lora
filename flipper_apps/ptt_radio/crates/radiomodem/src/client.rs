//! Request/response RPC with asynchronous events.
//!
//! One reader thread (inside [`SerialTransport`]) parses frames; this layer turns
//! them into responses matched by request id and events handed to a listener. A
//! request blocks its caller until its response arrives or the timeout expires,
//! which is fine for a voice link: the audio clock lives on its own threads and
//! never waits for a control call.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use prost::Message;

use crate::proto::{
    self, event, request, response, DeviceInfo, Event, Frame, RadioConfig, RadioStats, Request,
    Response, SendRequest, SetRadioConfigRequest, SetStatsPeriodRequest,
};
use crate::transport::{SerialTransport, TransportError};

/// A request the device answered with a non-OK status.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct DeviceError {
    /// The status code the device answered with, kept for a log line.
    pub status: String,
    /// The device's own sentence. This is what a person reads, so it is what the
    /// error displays: the status name is an enum variant blown into text and says
    /// nothing the sentence does not.
    pub message: String,
}

/// Everything a call can fail at.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("device refused the request: {0}")]
    Device(#[from] DeviceError),
    #[error("timeout waiting for response id {0}")]
    Timeout(u32),
    #[error("the device sent a frame that is not a protobuf message")]
    BadFrame,
}

type Listener = Box<dyn FnMut(&Event) + Send>;

struct Shared {
    responses: Mutex<HashMap<u32, Response>>,
    cond: Condvar,
    listener: Mutex<Option<Listener>>,
    next_id: AtomicU32,
}

/// The device's RPC endpoint.
pub struct RadioModemClient {
    transport: Arc<SerialTransport>,
    shared: Arc<Shared>,
}

impl RadioModemClient {
    /// Open a port; `find_port` in this crate resolves the RPC interface.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ClientError> {
        let shared = Arc::new(Shared {
            responses: Mutex::new(HashMap::new()),
            cond: Condvar::new(),
            listener: Mutex::new(None),
            next_id: AtomicU32::new(1),
        });

        let dispatch = Arc::clone(&shared);
        let transport = Arc::new(SerialTransport::open(
            path,
            Box::new(move |payload| dispatch_frame(&dispatch, payload)),
        )?);

        Ok(Self { transport, shared })
    }

    /// Install (or clear) the callback every event is delivered to.
    ///
    /// It runs on the reader thread, so it must not block: a voice link hands the
    /// event to a channel and returns.
    pub fn set_listener(&self, listener: Option<Listener>) {
        *self
            .shared
            .listener
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = listener;
    }

    pub fn path(&self) -> &Path {
        self.transport.path()
    }

    pub fn transport(&self) -> &Arc<SerialTransport> {
        &self.transport
    }

    // ---------------------------------------------------------------- plumbing

    fn send(&self, request: Request, timeout: Duration) -> Result<Response, ClientError> {
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        let id = if id == 0 { 1 } else { id };
        let request = Request {
            id,
            request: request.request,
        };

        let frame = Frame {
            frame: Some(proto::pb::flipperone::radio_modem::frame::Frame::Request(
                request,
            )),
        };
        self.transport.send(&frame.encode_to_vec())?;

        let deadline = Instant::now() + timeout;
        let mut responses = self
            .shared
            .responses
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(response) = responses.remove(&id) {
                return check_status(response);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(ClientError::Timeout(id));
            }
            let (guard, _) = self
                .shared
                .cond
                .wait_timeout(responses, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            responses = guard;
        }
    }

    fn simple(
        &self,
        request: request::Request,
        timeout: Duration,
    ) -> Result<Response, ClientError> {
        self.send(
            Request {
                id: 0,
                request: Some(request),
            },
            timeout,
        )
    }

    // ------------------------------------------------------------------- calls

    pub fn ping(&self, payload: &[u8], timeout: Duration) -> Result<Vec<u8>, ClientError> {
        let response = self.simple(
            request::Request::Ping(proto::PingRequest {
                payload: payload.to_vec(),
            }),
            timeout,
        )?;
        match response.response {
            Some(response::Response::Ping(pong)) => Ok(pong.payload),
            _ => Err(ClientError::BadFrame),
        }
    }

    pub fn get_device_info(&self, timeout: Duration) -> Result<DeviceInfo, ClientError> {
        let response = self.simple(
            request::Request::GetDeviceInfo(proto::GetDeviceInfoRequest {}),
            timeout,
        )?;
        match response.response {
            Some(response::Response::DeviceInfo(info)) => Ok(info),
            _ => Err(ClientError::BadFrame),
        }
    }

    pub fn get_radio_config(&self, timeout: Duration) -> Result<RadioConfig, ClientError> {
        let response = self.simple(
            request::Request::GetRadioConfig(proto::GetRadioConfigRequest {}),
            timeout,
        )?;
        match response.response {
            Some(response::Response::RadioConfig(config)) => Ok(config.config.unwrap_or_default()),
            _ => Err(ClientError::BadFrame),
        }
    }

    /// Apply a configuration; returns what the device holds afterwards.
    ///
    /// The firmware clears the TX queue and stops reception when a configuration
    /// arrives, so callers re-arm Rx themselves (`Radio` in `pttradio-core` does).
    pub fn set_radio_config(
        &self,
        config: RadioConfig,
        timeout: Duration,
    ) -> Result<RadioConfig, ClientError> {
        self.simple(
            request::Request::SetRadioConfig(SetRadioConfigRequest {
                config: Some(config),
            }),
            timeout,
        )?;
        self.get_radio_config(timeout)
    }

    /// Queue a payload; returns the device's queue depth after the push.
    pub fn send_packet(
        &self,
        data: &[u8],
        tx_id: u32,
        timeout_ms: u32,
        timeout: Duration,
    ) -> Result<u32, ClientError> {
        let response = self.simple(
            request::Request::Send(SendRequest {
                data: data.to_vec(),
                tx_id,
                timeout: timeout_ms,
            }),
            timeout,
        )?;
        match response.response {
            Some(response::Response::Send(sent)) => Ok(sent.queue_depth),
            _ => Err(ClientError::BadFrame),
        }
    }

    pub fn rx_start(
        &self,
        timeout_ms: u32,
        single: bool,
        timeout: Duration,
    ) -> Result<(), ClientError> {
        self.simple(
            request::Request::RxStart(proto::RxStartRequest {
                timeout: timeout_ms,
                single,
            }),
            timeout,
        )?;
        Ok(())
    }

    pub fn rx_stop(&self, timeout: Duration) -> Result<(), ClientError> {
        self.simple(request::Request::RxStop(proto::RxStopRequest {}), timeout)?;
        Ok(())
    }

    pub fn get_stats(&self, timeout: Duration) -> Result<RadioStats, ClientError> {
        let response = self.simple(
            request::Request::GetStats(proto::GetStatsRequest {}),
            timeout,
        )?;
        match response.response {
            Some(response::Response::Stats(stats)) => Ok(stats),
            _ => Err(ClientError::BadFrame),
        }
    }

    pub fn reset_stats(&self, timeout: Duration) -> Result<(), ClientError> {
        self.simple(
            request::Request::ResetStats(proto::ResetStatsRequest {}),
            timeout,
        )?;
        Ok(())
    }

    /// Set the periodic `Event.stats` push period; 0 turns it off.
    pub fn set_stats_period(&self, period_ms: u32, timeout: Duration) -> Result<u32, ClientError> {
        let response = self.simple(
            request::Request::SetStatsPeriod(SetStatsPeriodRequest { period_ms }),
            timeout,
        )?;
        match response.response {
            Some(response::Response::StatsPeriod(applied)) => Ok(applied.period_ms),
            _ => Err(ClientError::BadFrame),
        }
    }

    pub fn register_read(
        &self,
        address: u32,
        length: u32,
        timeout: Duration,
    ) -> Result<Vec<u8>, ClientError> {
        let response = self.simple(
            request::Request::RegisterRead(proto::RegisterReadRequest { address, length }),
            timeout,
        )?;
        match response.response {
            Some(response::Response::RegisterRead(read)) => Ok(read.data),
            _ => Err(ClientError::BadFrame),
        }
    }

    pub fn reset_radio(&self, timeout: Duration) -> Result<(), ClientError> {
        self.simple(
            request::Request::ResetRadio(proto::ResetRadioRequest {}),
            timeout,
        )?;
        Ok(())
    }

    pub fn sleep(&self, timeout: Duration) -> Result<(), ClientError> {
        self.simple(request::Request::Sleep(proto::SleepRequest {}), timeout)?;
        Ok(())
    }

    /// Reboot the device into its USB bootloader.
    pub fn bootloader(&self, timeout: Duration) -> Result<(), ClientError> {
        self.simple(
            request::Request::Bootloader(proto::BootloaderRequest {}),
            timeout,
        )?;
        Ok(())
    }

    pub fn counters(&self) -> (u64, u64, u64) {
        self.transport.counters()
    }

    pub fn is_healthy(&self) -> bool {
        self.transport.is_healthy()
    }
}

fn check_status(response: Response) -> Result<Response, ClientError> {
    if response.status == proto::STATUS_OK {
        return Ok(response);
    }
    let status = proto::status_name(response.status);
    Err(ClientError::Device(DeviceError {
        status,
        message: response.error,
    }))
}

/// Route one frame: a response to the waiter, an event to the listener.
fn dispatch_frame(shared: &Arc<Shared>, payload: Vec<u8>) {
    let Ok(frame) = Frame::decode(&payload[..]) else {
        return;
    };
    match frame.frame {
        Some(proto::pb::flipperone::radio_modem::frame::Frame::Response(response)) => {
            let mut responses = shared.responses.lock().unwrap_or_else(|e| e.into_inner());
            responses.insert(response.id, response);
            drop(responses);
            shared.cond.notify_all();
        }
        Some(proto::pb::flipperone::radio_modem::frame::Frame::Event(event)) => {
            let mut listener = shared.listener.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(listener) = listener.as_mut() {
                listener(&event);
            }
        }
        _ => {}
    }
}

/// The kind of an event, for call sites that only match on it.
pub fn event_kind(event: &Event) -> Option<&event::Event> {
    event.event.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_ok_status_becomes_a_device_error() {
        let response = Response {
            id: 1,
            status: proto::Status::InvalidParameter as i32,
            error: "bad bandwidth".to_owned(),
            response: None,
        };
        match check_status(response) {
            Err(ClientError::Device(err)) => {
                assert!(err.status.contains("INVALID_PARAMETER"), "{}", err.status);
                assert_eq!(err.message, "bad bandwidth");
            }
            other => panic!("expected a device error, got {other:?}"),
        }
    }

    #[test]
    fn an_ok_status_passes_through() {
        let response = Response {
            id: 7,
            status: proto::STATUS_OK,
            error: String::new(),
            response: None,
        };
        assert_eq!(check_status(response).unwrap().id, 7);
    }
}
