//! Perangkat buatan untuk test. Kuncinya acak sungguhan; hanya nomornya yang mudah dibaca.
#![allow(dead_code)]

use clip_core::ids::{DeviceId, Time};
use clip_core::keys::Identity;
use clip_core::list::{Device, DeviceList};
use clip_core::names::DeviceName;

pub const NOW: Time = Time(1_798_500_000);

pub struct Dev {
    pub id: DeviceId,
    pub keys: Identity,
    pub name: &'static str,
}

impl Dev {
    pub fn new(n: u8, name: &'static str) -> Dev {
        Dev { id: DeviceId([n; 16]), keys: Identity::generate().unwrap(), name }
    }

    pub fn entry(&self) -> Device {
        let public = self.keys.public();
        Device { id: self.id, name: DeviceName::clean(self.name), sign_pk: public.sign_pk, kem_pk: public.kem_pk }
    }
}

/// Mac, iPhone, dan MatePad.
pub fn trio() -> (Dev, Dev, Dev) {
    (Dev::new(1, "macbook"), Dev::new(2, "iphone"), Dev::new(3, "matepad"))
}

/// Daftar berisi `mac` lalu `others`. Tiap perangkat menaikkan versi satu, mulai dari 1.
pub fn list_of(mac: &Dev, others: &[&Dev]) -> DeviceList {
    others.iter().fold(DeviceList::new(mac.entry()), |list, d| list.with(d.entry()).unwrap())
}
