// Tiga perangkat dengan kunci tetap, dibuat sekali per proses.

use std::sync::LazyLock;

use clip_core::ids::{DeviceId, RelayUrl, Time};
use clip_core::keys::Identity;
use clip_core::list::{Device, DeviceList};
use clip_core::names::DeviceName;
use clip_core::pairing::Welcome;
use clip_core::state::State;

pub struct Dev {
    pub id: DeviceId,
    pub keys: Identity,
}

fn dev(n: u8) -> Dev {
    let secret = [b"CLK1".as_slice(), &[n; 32], &[n ^ 0x80; 32]].concat();
    Dev { id: DeviceId([n; 16]), keys: Identity::from_secret_bytes(&secret).unwrap() }
}

pub static MAC: LazyLock<Dev> = LazyLock::new(|| dev(1));
pub static ME: LazyLock<Dev> = LazyLock::new(|| dev(2));
pub static OTHER: LazyLock<Dev> = LazyLock::new(|| dev(3));

pub static LIST: LazyLock<DeviceList> = LazyLock::new(|| {
    let entry = |d: &Dev, name: &str| {
        let public = d.keys.public();
        Device { id: d.id, name: DeviceName::clean(name), sign_pk: public.sign_pk, kem_pk: public.kem_pk }
    };
    DeviceList::new(entry(&MAC, "mac")).with(entry(&ME, "aku")).unwrap().with(entry(&OTHER, "lain")).unwrap()
});

pub static STATE: LazyLock<State> = LazyLock::new(|| {
    let relay = RelayUrl::parse("https://relay.example").unwrap();
    State::joined(relay, Welcome { id: ME.id, list: LIST.clone() }, true)
});

pub const NOW: Time = Time(1_798_500_000);
