//! Yang hanya hidup di memori: tantangan login, token, dan ruang pairing.
//!
//! Semuanya berumur menit. Kalau relay dinyalakan ulang, klien cukup login lagi.

use std::collections::HashMap;

use clip_core::ids::{DeviceId, RoomId, Time};

/// Batas tantangan yang belum dijawab, karena siapa pun boleh memintanya. Kalau penuh, yang tertua
/// mengalah: menolak yang baru berarti orang asing bisa menghalangi perangkat sah untuk login.
const MAX_CHALLENGES: usize = 1000;
/// Satu pairing butuh tepat empat pesan.
pub const ROOM_MESSAGES: usize = 4;

#[derive(Default)]
pub struct Sessions {
    challenges: HashMap<[u8; 32], Time>,
    tokens: HashMap<String, (DeviceId, Time)>,
}

impl Sessions {
    pub fn new_challenge(&mut self, now: Time, ttl: u64) -> Option<[u8; 32]> {
        self.challenges.retain(|_, expires| *expires > now);
        if self.challenges.len() >= MAX_CHALLENGES
            && let Some(oldest) = self.challenges.iter().min_by_key(|(_, expires)| **expires).map(|(c, _)| *c)
        {
            self.challenges.remove(&oldest);
        }
        let challenge = random()?;
        self.challenges.insert(challenge, after(now, ttl));
        Some(challenge)
    }

    /// Ambil dan hapus, jadi satu tantangan hanya bisa dijawab sekali.
    pub fn take_challenge(&mut self, challenge: &[u8; 32], now: Time) -> bool {
        self.challenges.remove(challenge).is_some_and(|expires| expires > now)
    }

    pub fn new_token(&mut self, device: DeviceId, now: Time, ttl: u64) -> Option<String> {
        self.tokens.retain(|_, (_, expires)| *expires > now);
        let token = data_encoding::BASE64URL_NOPAD.encode(&random()?);
        self.tokens.insert(token.clone(), (device, after(now, ttl)));
        Some(token)
    }

    pub fn device_for(&self, token: &str, now: Time) -> Option<DeviceId> {
        self.tokens.get(token).filter(|(_, expires)| *expires > now).map(|(device, _)| *device)
    }
}

pub fn after(now: Time, secs: u64) -> Time {
    Time(now.0.saturating_add(secs))
}

fn random() -> Option<[u8; 32]> {
    let mut out = [0; 32];
    getrandom::fill(&mut out).ok()?;
    Some(out)
}

struct Room {
    group: DeviceId,
    expires: Time,
    messages: [Option<Vec<u8>>; ROOM_MESSAGES],
}

#[derive(Default)]
pub struct Rooms(HashMap<RoomId, Room>);

#[derive(Debug, PartialEq, Eq)]
pub enum RoomError {
    /// Tidak pernah dibuka, atau sudah lewat dua menit.
    Closed,
    /// Tempat itu sudah terisi.
    Taken,
}

impl Rooms {
    /// Buka ruang untuk satu grup. Ruang lama milik grup itu ditutup.
    pub fn open(&mut self, id: RoomId, group: DeviceId, now: Time, ttl: u64) -> Result<(), RoomError> {
        self.0.retain(|_, room| room.expires > now);
        if self.0.contains_key(&id) {
            return Err(RoomError::Taken);
        }
        self.0.retain(|_, room| room.group != group);
        self.0.insert(id, Room { group, expires: after(now, ttl), messages: Default::default() });
        Ok(())
    }

    fn slot(&mut self, id: &RoomId, n: usize, now: Time) -> Result<&mut Option<Vec<u8>>, RoomError> {
        let room = self.0.get_mut(id).filter(|room| room.expires >= now).ok_or(RoomError::Closed)?;
        room.messages.get_mut(n).ok_or(RoomError::Closed)
    }

    pub fn put(&mut self, id: &RoomId, n: usize, now: Time, message: Vec<u8>) -> Result<(), RoomError> {
        let slot = self.slot(id, n, now)?;
        if slot.is_some() {
            return Err(RoomError::Taken);
        }
        *slot = Some(message);
        Ok(())
    }

    pub fn get(&mut self, id: &RoomId, n: usize, now: Time) -> Result<Option<Vec<u8>>, RoomError> {
        Ok(self.slot(id, n, now)?.clone())
    }
}
