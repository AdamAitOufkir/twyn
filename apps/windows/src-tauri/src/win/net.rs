//! Network-change events (no polling) and the Wi-Fi Direct "legacy" access point
//! used when there is no shared network at all.

use std::sync::Mutex;

use tokio::sync::mpsc::UnboundedSender;
use windows::Devices::WiFiDirect::{
    WiFiDirectAdvertisementListenStateDiscoverability, WiFiDirectAdvertisementPublisher,
    WiFiDirectAdvertisementPublisherStatus, WiFiDirectConnectionListener, WiFiDirectConnectionRequestedEventArgs,
    WiFiDirectDevice,
};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
use windows::Security::Credentials::PasswordCredential;
use windows::core::HSTRING;

/// Calls `tx` whenever Windows reports a network change. Keep the returned token alive.
pub fn watch_network(tx: UnboundedSender<()>) -> Option<i64> {
    NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
        let _ = tx.send(());
        Ok(())
    }))
    .ok()
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub enum HotspotState {
    Off,
    Starting,
    On,
    Failed(String),
}

pub struct Hotspot {
    publisher: WiFiDirectAdvertisementPublisher,
    _listener: WiFiDirectConnectionListener,
    devices: std::sync::Arc<Mutex<Vec<WiFiDirectDevice>>>,
}

impl Hotspot {
    /// Start a Wi-Fi Direct legacy AP with the paired credentials. The phone joins it
    /// with WifiNetworkSpecifier; the PC is then reachable at the AP's gateway address.
    pub fn start(ssid: &str, passphrase: &str, state: impl Fn(HotspotState) + Send + Sync + 'static) -> windows::core::Result<Self> {
        let publisher = WiFiDirectAdvertisementPublisher::new()?;
        let adv = publisher.Advertisement()?;
        adv.SetListenStateDiscoverability(WiFiDirectAdvertisementListenStateDiscoverability::Normal)?;
        let legacy = adv.LegacySettings()?;
        legacy.SetIsEnabled(true)?;
        legacy.SetSsid(&HSTRING::from(ssid))?;
        let cred = PasswordCredential::new()?;
        cred.SetPassword(&HSTRING::from(passphrase))?;
        legacy.SetPassphrase(&cred)?;

        let state = std::sync::Arc::new(state);
        let st = state.clone();
        publisher.StatusChanged(&TypedEventHandler::new(move |_, args: windows::core::Ref<'_, windows::Devices::WiFiDirect::WiFiDirectAdvertisementPublisherStatusChangedEventArgs>| {
            if let Some(a) = args.as_ref() {
                let s = match a.Status()? {
                    WiFiDirectAdvertisementPublisherStatus::Started => HotspotState::On,
                    WiFiDirectAdvertisementPublisherStatus::Created => HotspotState::Starting,
                    WiFiDirectAdvertisementPublisherStatus::Stopped => HotspotState::Off,
                    _ => HotspotState::Failed(format!("Wi-Fi Direct error {}", a.Error()?.0)),
                };
                st(s);
            }
            Ok(())
        }))?;

        // Wi-Fi Direct-aware clients ask to connect; accept them (legacy clients just join the AP).
        let listener = WiFiDirectConnectionListener::new()?;
        let devices = std::sync::Arc::new(Mutex::new(Vec::new()));
        let devs = devices.clone();
        listener.ConnectionRequested(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<'_, WiFiDirectConnectionRequestedEventArgs>| {
                if let Some(a) = args.as_ref() {
                    let req = a.GetConnectionRequest()?;
                    let id = req.DeviceInformation()?.Id()?;
                    let devs = devs.clone();
                    std::thread::spawn(move || {
                        if let Ok(op) = WiFiDirectDevice::FromIdAsync(&id)
                            && let Ok(d) = op.get() {
                                devs.lock().unwrap().push(d);
                            }
                    });
                }
                Ok(())
            },
        ))?;
        state(HotspotState::Starting);
        publisher.Start()?;
        Ok(Self { publisher, _listener: listener, devices })
    }

    pub fn stop(&self) {
        let _ = self.publisher.Stop();
        self.devices.lock().unwrap().clear();
    }
}

impl Drop for Hotspot {
    fn drop(&mut self) {
        self.stop();
    }
}
