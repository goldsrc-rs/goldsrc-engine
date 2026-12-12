//! Lock-free SPSC command/event queue backed by `wire-ring`.

use goldsrc_engine_api::{EngineCommandIr, UseType};
use wire_ring::{Consumer, HeapStorage, Producer, split_ring};

/// Producer handle for pushing [`EngineCommandIr`] messages into the lock-free ring.
pub struct CommandProducer {
    inner: Producer<HeapStorage>,
}

/// Consumer handle for draining [`EngineCommandIr`] messages from the lock-free ring.
pub struct CommandConsumer {
    inner: Consumer<HeapStorage>,
}

/// Creates a bounded lock-free SPSC command queue with `capacity_bytes` backing storage.
#[must_use]
pub fn create_command_queue(capacity_bytes: usize) -> (CommandProducer, CommandConsumer) {
    let cap = capacity_bytes.max(1024).next_power_of_two();
    let (prod, cons) = split_ring(HeapStorage::new(cap));
    (
        CommandProducer { inner: prod },
        CommandConsumer { inner: cons },
    )
}

const FRAME_SIZE: usize = 36;

impl CommandProducer {
    /// Pushes an [`EngineCommandIr`] into the lock-free ring. Returns `false` if full.
    pub fn push(&mut self, cmd: &EngineCommandIr) -> bool {
        if self.inner.available_write() < FRAME_SIZE {
            return false;
        }
        let mut buf = [0u8; FRAME_SIZE];
        encode_command(cmd, &mut buf);
        self.inner.write_slice(&buf) == FRAME_SIZE
    }
}

impl CommandConsumer {
    /// Pops the next [`EngineCommandIr`] from the lock-free ring, or `None` if empty.
    pub fn pop(&mut self) -> Option<EngineCommandIr> {
        if self.inner.available_read() < FRAME_SIZE {
            return None;
        }
        let mut buf = [0u8; FRAME_SIZE];
        if self.inner.read_slice(&mut buf) != FRAME_SIZE {
            return None;
        }
        decode_command(&buf)
    }
}

fn encode_command(cmd: &EngineCommandIr, out: &mut [u8; FRAME_SIZE]) {
    match *cmd {
        EngineCommandIr::ScheduleThink {
            entity_id,
            next_think_secs,
        } => {
            out[0] = 1;
            out[4..8].copy_from_slice(&entity_id.to_le_bytes());
            out[8..16].copy_from_slice(&next_think_secs.to_le_bytes());
        }
        EngineCommandIr::ContactImpact {
            entity_a,
            entity_b,
            impact_point,
            normal,
        } => {
            out[0] = 2;
            out[4..8].copy_from_slice(&entity_a.to_le_bytes());
            out[8..12].copy_from_slice(&entity_b.to_le_bytes());
            write_vec3(&mut out[12..24], impact_point);
            write_vec3(&mut out[24..36], normal);
        }
        EngineCommandIr::Interact {
            target_id,
            activator_id,
            caller_id,
            use_type,
            value,
        } => {
            out[0] = 3;
            out[1] = use_type as u8;
            out[4..8].copy_from_slice(&target_id.to_le_bytes());
            out[8..12].copy_from_slice(&activator_id.to_le_bytes());
            out[12..16].copy_from_slice(&caller_id.to_le_bytes());
            out[16..20].copy_from_slice(&value.to_le_bytes());
        }
        EngineCommandIr::Damage {
            target_id,
            inflictor_id,
            attacker_id,
            amount,
            damage_bits,
        } => {
            out[0] = 4;
            out[4..8].copy_from_slice(&target_id.to_le_bytes());
            out[8..12].copy_from_slice(&inflictor_id.to_le_bytes());
            out[12..16].copy_from_slice(&attacker_id.to_le_bytes());
            out[16..20].copy_from_slice(&amount.to_le_bytes());
            out[20..24].copy_from_slice(&damage_bits.to_le_bytes());
        }
        EngineCommandIr::EmitSound {
            entity_id,
            channel,
            volume,
            attenuation,
            pitch,
            origin,
        } => {
            out[0] = 5;
            out[1] = channel;
            out[2] = pitch;
            out[4..8].copy_from_slice(&entity_id.to_le_bytes());
            out[8..12].copy_from_slice(&volume.to_le_bytes());
            out[12..16].copy_from_slice(&attenuation.to_le_bytes());
            write_vec3(&mut out[16..28], origin);
        }
    }
}

fn decode_command(buf: &[u8; FRAME_SIZE]) -> Option<EngineCommandIr> {
    match buf[0] {
        1 => Some(EngineCommandIr::ScheduleThink {
            entity_id: u32::from_le_bytes(buf[4..8].try_into().ok()?),
            next_think_secs: f64::from_le_bytes(buf[8..16].try_into().ok()?),
        }),
        2 => Some(EngineCommandIr::ContactImpact {
            entity_a: u32::from_le_bytes(buf[4..8].try_into().ok()?),
            entity_b: u32::from_le_bytes(buf[8..12].try_into().ok()?),
            impact_point: read_vec3(&buf[12..24]),
            normal: read_vec3(&buf[24..36]),
        }),
        3 => {
            let use_type = match buf[1] {
                0 => UseType::Off,
                1 => UseType::On,
                2 => UseType::Set,
                3 => UseType::Toggle,
                _ => return None,
            };
            Some(EngineCommandIr::Interact {
                target_id: u32::from_le_bytes(buf[4..8].try_into().ok()?),
                activator_id: u32::from_le_bytes(buf[8..12].try_into().ok()?),
                caller_id: u32::from_le_bytes(buf[12..16].try_into().ok()?),
                use_type,
                value: f32::from_le_bytes(buf[16..20].try_into().ok()?),
            })
        }
        4 => Some(EngineCommandIr::Damage {
            target_id: u32::from_le_bytes(buf[4..8].try_into().ok()?),
            inflictor_id: u32::from_le_bytes(buf[8..12].try_into().ok()?),
            attacker_id: u32::from_le_bytes(buf[12..16].try_into().ok()?),
            amount: f32::from_le_bytes(buf[16..20].try_into().ok()?),
            damage_bits: u32::from_le_bytes(buf[20..24].try_into().ok()?),
        }),
        5 => Some(EngineCommandIr::EmitSound {
            entity_id: u32::from_le_bytes(buf[4..8].try_into().ok()?),
            channel: buf[1],
            volume: f32::from_le_bytes(buf[8..12].try_into().ok()?),
            attenuation: f32::from_le_bytes(buf[12..16].try_into().ok()?),
            pitch: buf[2],
            origin: read_vec3(&buf[16..28]),
        }),
        _ => None,
    }
}

fn write_vec3(dst: &mut [u8], v: [f32; 3]) {
    dst[0..4].copy_from_slice(&v[0].to_le_bytes());
    dst[4..8].copy_from_slice(&v[1].to_le_bytes());
    dst[8..12].copy_from_slice(&v[2].to_le_bytes());
}

fn read_vec3(src: &[u8]) -> [f32; 3] {
    [
        f32::from_le_bytes([src[0], src[1], src[2], src[3]]),
        f32::from_le_bytes([src[4], src[5], src[6], src[7]]),
        f32::from_le_bytes([src[8], src[9], src[10], src[11]]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lock_free_command_queue_roundtrip() {
        let (mut tx, mut rx) = create_command_queue(4096);
        let cmd = EngineCommandIr::Damage {
            target_id: 7,
            inflictor_id: 2,
            attacker_id: 1,
            amount: 42.5,
            damage_bits: 0x10,
        };
        assert!(tx.push(&cmd));
        assert_eq!(rx.pop(), Some(cmd));
        assert_eq!(rx.pop(), None);
    }
}
