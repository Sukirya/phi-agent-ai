pub mod client;
pub mod hub;
pub mod identity;
pub mod invite;
pub mod protocol;
pub mod server;
pub mod store;
pub mod tls;
pub mod token;

pub use client::{AttachConnection, AttachError, ClientStore, PairedServer, pair};
pub use hub::AttachHub;
pub use invite::{InviteLink, request_invite};
pub use protocol::{
    ClientFrame, Command, CommandOutcome, DeviceInfo, PROTOCOL_VERSION, PairingInfo, PeerRole,
    ServerFrame,
};
pub use server::{ATTACH_PATH, AttachServer, AttachServerConfig, server_info};
pub use store::{
    InviteAck, InviteRequest, ServerInfo, invite_ack_path, invites_dir, read_server_info,
    write_server_info,
};
pub use token::PairingLink;
