//! Protocol encoding and decoding modules.

pub mod messages;
pub mod netchan;
pub mod oob;
pub mod reliable;

pub use messages::{ClcOpcode, SvcOpcode, read_cstring};
pub use netchan::{MAX_STREAMS, NetChannelHeader, STREAM_FILE, STREAM_NORMAL, StreamFragment};
pub use oob::{OOB_PREFIX, OobMessage};
pub use reliable::{
    FragmentReassembler, MAX_FRAGMENT_PAYLOAD, MAX_REASSEMBLED_BYTES, OutgoingFragment,
    ReliableSendQueue, pack_crc32c_frame, unpack_crc32c_frame,
};
