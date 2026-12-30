//! Other computers running Lueur on the network, and the bulbs each drives.
//!
//! A thread of its own broadcasts this instance's claims to the LAN on
//! [`PORT`] (see `lueur_core::device::lease`): at once when they change,
//! then every second while it drives any bulb; an instance that drives
//! nothing keeps quiet. It hears the others' at the same port. What it
//! hears decides which bulbs the effects leave alone, and each time that
//! changes the window is told, so it shows who drives which light.
//!
//! A bulb the user sets by hand is claimed the same way, with what it was
//! set to, for a few seconds, and so is one Lueur sets by itself while
//! nobody else holds it (a light put back after an effect, the natural
//! light). A second thread follows what the others set: the effect playing
//! here on that light stops there, and the state is recorded, so every
//! computer shows the room alike (`lights::follow_set`). An instance that
//! starts or wakes asks the others what each bulb was last set to, and
//! records what is newer than what it knows, so it does not show a room
//! that changed while it was away.
//!
//! The same thread carries the messages of the Share page (`share.rs`), on
//! the same port: a computer saying it is visible, the bulbs offered to it,
//! its answer.
//!
//! Only announcements from a private or link-local address are read, at
//! most `lease::MAX_DATAGRAM` bytes of them, and nothing they say is ever
//! sent to a bulb as it is heard: the worst a forged one can do is make a
//! light wait or stop its effect, and change what the window says the
//! light was set to, which the user's next change overrides.

use crate::lights;
use crate::share::{self, Target};
use crate::state::AppState;
use crate::{Event, Shell};
use lueur_core::device::common::{broadcast_targets, is_lan};
use lueur_core::device::lease::{self, Announce, Heard};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

/// The port every instance listens and broadcasts on.
pub const PORT: u16 = 47_474;
/// How long the thread waits for an announcement before looking at its own.
const POLL: Duration = Duration::from_millis(100);
/// How often the broadcast addresses are worked out again (the PC may
/// change networks).
const RETARGET: Duration = Duration::from_secs(30);
/// The interface hears that another computer took or let go of a bulb at
/// most this often, however many announcements arrive.
const NOTIFY_GAP: Duration = Duration::from_millis(250);
/// What another computer set the lights to reaches the disk once nothing
/// more was heard for this long: a slider dragged there is heard several
/// times a second.
const SAVE_AFTER: Duration = Duration::from_secs(1);
/// The most changes heard from other computers that wait to be followed.
/// Following one may wait on the bulbs, and a flood of forged claims, each
/// a new change, must not pile up in memory meanwhile: past this, what is
/// heard is dropped, and the next change of that light brings it level.
const MAX_WAITING: usize = 1024;

/// Talk with the other instances for as long as the app runs.
pub fn spawn(shell: &Arc<Shell>) {
    // Following a light another computer set may stop an effect here, which
    // waits on the bulbs: on a thread of its own, so the claims keep going
    // out and coming in meanwhile.
    let (sets, heard) = mpsc::sync_channel(MAX_WAITING);
    let follower = Arc::clone(shell);
    let _ = std::thread::Builder::new()
        .name("lueur-peers-follow".into())
        .spawn(move || follow(&follower, &heard));
    let shell = Arc::clone(shell);
    let _ = std::thread::Builder::new()
        .name("lueur-peers".into())
        .spawn(move || run(&shell, &sets));
}

/// Follow what the other computers set by hand, as it is heard.
fn follow(shell: &Shell, heard: &Receiver<Heard>) {
    let mut unsaved = false;
    loop {
        match heard.recv_timeout(SAVE_AFTER) {
            Ok(h) => {
                let mut changed = lights::follow_set(shell, &h);
                // Everything heard meanwhile, before the window is told once.
                while let Ok(h) = heard.try_recv() {
                    changed |= lights::follow_set(shell, &h);
                }
                if changed {
                    unsaved = true;
                    shell.emit(Event::EffectChanged(None));
                    shell.emit(Event::LightsChanged);
                    shell.tray_sync();
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if std::mem::take(&mut unsaved)
                    && let Err(e) = shell.persist()
                {
                    log::warn!("cannot save what another computer set the lights to: {e}");
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The socket announcements go out of and come in on. Another program on
/// the port only costs hearing the others: this instance still tells them.
fn bind() -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT)).or_else(|e| {
        log::warn!("cannot listen for other computers running Lueur: {e}");
        UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))
    })?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(POLL))?;
    #[cfg(target_os = "macos")]
    allow_large(&socket);
    Ok(socket)
}

/// macOS refuses to send a datagram over 9 KiB until the send buffer is made
/// larger, and an offer of many bulbs with their credentials is.
#[cfg(target_os = "macos")]
fn allow_large(socket: &UdpSocket) {
    use std::os::fd::AsRawFd;
    let size = share::MAX_DATAGRAM as libc::c_int;
    // SAFETY: the descriptor is the socket's, open for the call, and the
    // value is a c_int of the length given.
    let done = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_SNDBUF,
            (&raw const size).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    };
    if done != 0 {
        let e = io::Error::last_os_error();
        log::warn!("cannot send large offers to other computers: {e}");
    }
}

fn send(socket: &UdpSocket, targets: &[Ipv4Addr], bytes: &[u8]) {
    for ip in targets {
        send_to(socket, SocketAddrV4::new(*ip, PORT), bytes);
    }
}

fn send_to(socket: &UdpSocket, to: SocketAddrV4, bytes: &[u8]) {
    if let Err(e) = socket.send_to(bytes, to) {
        log::debug!("cannot tell the other computers running Lueur: {e}");
    }
}

fn run(shell: &Shell, sets: &SyncSender<Heard>) {
    let leases = Arc::clone(&shell.leases);
    let shares = &shell.share;
    let socket = match bind() {
        Ok(s) => s,
        Err(e) => {
            log::error!("cannot talk with other computers running Lueur: {e}");
            return;
        }
    };
    // Room for the largest share message; an announcement is still held to
    // its own, smaller limit by `Announce::decode`.
    let mut buf = vec![0u8; lease::MAX_DATAGRAM.max(share::MAX_DATAGRAM) + 1];
    let mut targets: Vec<Ipv4Addr> = Vec::new();
    let mut targeted: Option<Instant> = None;
    let mut seen = leases.version();
    let mut notified: Option<Instant> = None;
    let mut shared = shares.version();
    let mut told: Option<Instant> = None;
    loop {
        match socket.recv_from(&mut buf) {
            Ok((n, SocketAddr::V4(from))) if n < buf.len() && is_lan(*from.ip()) => {
                let bytes = &buf[..n];
                if let Some(a) = Announce::decode(bytes) {
                    leases.hear(a);
                    for set in leases.heard_sets() {
                        let _ = sets.try_send(set);
                    }
                } else {
                    shares.hear(bytes, from);
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            // Windows reports this way an earlier send nobody received.
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
            Err(e) => {
                log::debug!("listening for other computers running Lueur: {e}");
                std::thread::sleep(POLL);
            }
        }
        leases.tick();
        shares.tick();
        let claims = leases.outgoing();
        let sharing = shares.outgoing();
        let broadcasts = claims.is_some() || sharing.iter().any(|(t, _)| *t == Target::Broadcast);
        if broadcasts && targeted.is_none_or(|t| t.elapsed() >= RETARGET) {
            targets = broadcast_targets();
            targeted = Some(Instant::now());
        }
        if let Some(a) = claims {
            send(&socket, &targets, &a.encode());
        }
        for (target, bytes) in sharing {
            match target {
                Target::Broadcast => send(&socket, &targets, &bytes),
                Target::To(to) => send_to(&socket, to, &bytes),
            }
        }
        let version = leases.version();
        // A change held back by the gap goes out on a later pass.
        if version != seen && notified.is_none_or(|t| t.elapsed() >= NOTIFY_GAP) {
            seen = version;
            notified = Some(Instant::now());
            shell.emit(Event::EffectChanged(None));
        }
        let version = shares.version();
        if version != shared && told.is_none_or(|t| t.elapsed() >= NOTIFY_GAP) {
            shared = version;
            told = Some(Instant::now());
            shell.emit(Event::ShareChanged);
        }
    }
}

/// Tell the others at once that this instance lets go of every bulb, and
/// that it is no longer visible to share bulbs with, as it quits, rather
/// than leave them waiting for its claims to run out.
pub fn leave(state: &AppState) {
    state.leases.leave();
    let claims = state.leases.outgoing();
    let hidden = state.share.leave();
    if claims.is_none() && hidden.is_none() {
        return;
    }
    if let Ok(socket) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))
        && socket.set_broadcast(true).is_ok()
    {
        let targets = broadcast_targets();
        if let Some(a) = claims {
            send(&socket, &targets, &a.encode());
        }
        if let Some(bytes) = hidden {
            send(&socket, &targets, &bytes);
        }
    }
}

/// This computer's name, as the others show it.
pub fn host_name() -> String {
    let name = system_name().unwrap_or_default();
    // A Mac's is `Name.local`, a Linux box's may be fully qualified.
    let short = name.split('.').next().unwrap_or_default();
    lease::clean_host(short)
}

#[cfg(windows)]
fn system_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(unix)]
fn system_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its whole length, which is what the
    // call is told; it writes a NUL-terminated name into it, or fails.
    let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if r != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_and_kept_short() {
        let name = host_name();
        assert!(!name.contains('.'), "{name}");
        assert!(name.chars().count() <= 48);
    }
}
