//! Virtual serial port: a pseudo terminal (`/dev/pts/N` on Linux, `/dev/ttysNNN` on macOS) that
//! behaves like the USB serial port of a controller board. A link at `LINK` points to it, so
//! programs find it under a fixed name.
//!
//! Like a real board:
//! - opening the port restarts the controller (DTR auto-reset of Arduino and ESP32 boards) when
//!   `serial_reset_on_open` is set: the position is lost and the welcome message follows;
//! - a program that opens the port with another baud rate than the controller's only produces
//!   garbage (Linux only: macOS cannot set a baud rate on a pseudo terminal, so programs open it
//!   with baud 0 there and the check is skipped).
//!
//! Windows has no pseudo terminals; there the port is reported as unavailable.

use crate::net::Shared;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;

/// Fixed name of the virtual serial port
pub const LINK: &str = "/tmp/kizamubeam-vm.serial";

#[cfg(unix)]
pub(crate) fn start(
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
) -> Result<(String, thread::JoinHandle<()>), String> {
    imp::start(shared, stop)
}

#[cfg(not(unix))]
pub(crate) fn start(
    _shared: Arc<Shared>,
    _stop: Arc<AtomicBool>,
) -> Result<(String, thread::JoinHandle<()>), String> {
    Err("Virtual serial port only on macOS and Linux".into())
}

/// Bytes a receiver sees when the baud rates do not match: framing errors turn every byte into
/// something else, mostly 0x00/0xF8/0xFE-like values and never a clean line
pub fn garble(data: &[u8]) -> Vec<u8> {
    data.iter()
        .map(|&b| match b.rotate_left(3) ^ 0xA5 {
            b'\n' | b'\r' => 0xFE,
            x if x.is_ascii_graphic() => x | 0x80,
            x => x,
        })
        .collect()
}

#[cfg(unix)]
mod imp {
    use super::{garble, LINK};
    use crate::net::{flush, register_client, unregister_client, Shared};
    use std::ffi::CStr;
    use std::net::{Ipv4Addr, SocketAddr};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    struct Pty {
        master: i32,
        name: String,
    }

    impl Drop for Pty {
        fn drop(&mut self) {
            unsafe { libc::close(self.master) };
            remove_link(Some(&self.name));
        }
    }

    /// Remove the link if it is one (and, with `target`, still points to that device: a second VM
    /// may have taken it over)
    fn remove_link(target: Option<&str>) {
        let Ok(meta) = std::fs::symlink_metadata(LINK) else {
            return;
        };
        let ours =
            target.is_none_or(|t| std::fs::read_link(LINK).is_ok_and(|p| p.as_os_str() == t));
        if meta.file_type().is_symlink() && ours {
            let _ = std::fs::remove_file(LINK);
        }
    }

    fn open_pty(baud: u32) -> Result<(Pty, String), String> {
        let (mut master, mut slave) = (-1, -1);
        let r = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if r != 0 {
            return Err(format!("openpty: {}", std::io::Error::last_os_error()));
        }
        let name = unsafe {
            let p = libc::ttyname(slave);
            if p.is_null() {
                libc::close(slave);
                return Err("ttyname failed".into());
            }
            CStr::from_ptr(p).to_string_lossy().into_owned()
        };
        let pty = Pty {
            master,
            name: name.clone(),
        };
        unsafe {
            // raw like a serial line, so nothing is echoed or translated before a program opens it
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(slave, &mut t) == 0 {
                libc::cfmakeraw(&mut t);
                libc::tcsetattr(slave, libc::TCSANOW, &t);
            }
            set_baud(slave, baud);
            // closed again: reading the master then fails until a program opens the port, which
            // is how opening and closing are noticed
            libc::close(slave);
            let fl = libc::fcntl(master, libc::F_GETFL);
            libc::fcntl(master, libc::F_SETFL, fl | libc::O_NONBLOCK);
        }
        remove_link(None);
        std::os::unix::fs::symlink(&name, LINK).map_err(|e| format!("{LINK}: {e}"))?;
        Ok((pty, name))
    }

    /// Start with the controller's baud rate, so a program that does not set one gets clean data
    fn set_baud(fd: i32, baud: u32) {
        #[cfg(all(
            target_os = "linux",
            not(any(target_arch = "powerpc", target_arch = "powerpc64"))
        ))]
        unsafe {
            let mut t: libc::termios2 = std::mem::zeroed();
            if libc::ioctl(fd, libc::TCGETS2 as _, &mut t) == 0 {
                t.c_cflag &= !libc::CBAUD;
                t.c_cflag |= libc::BOTHER;
                t.c_ispeed = baud;
                t.c_ospeed = baud;
                libc::ioctl(fd, libc::TCSETS2 as _, &t);
            }
        }
        #[cfg(not(all(
            target_os = "linux",
            not(any(target_arch = "powerpc", target_arch = "powerpc64"))
        )))]
        let _ = (fd, baud);
    }

    /// Baud rate the program set on the port; None = unknown (macOS) or 0
    fn client_baud(master: i32) -> Option<u32> {
        #[cfg(all(
            target_os = "linux",
            not(any(target_arch = "powerpc", target_arch = "powerpc64"))
        ))]
        unsafe {
            let mut t: libc::termios2 = std::mem::zeroed();
            if libc::ioctl(master, libc::TCGETS2 as _, &mut t) == 0 && t.c_ospeed > 0 {
                return Some(t.c_ospeed);
            }
            None
        }
        #[cfg(not(all(
            target_os = "linux",
            not(any(target_arch = "powerpc", target_arch = "powerpc64"))
        )))]
        {
            let _ = master;
            None
        }
    }

    enum Read {
        Data(Vec<u8>),
        /// the port is open, nothing to read
        Open,
        /// no program has the port open
        Closed,
    }

    fn read(master: i32) -> Read {
        let mut buf = [0u8; 4096];
        let n = unsafe { libc::read(master, buf.as_mut_ptr() as *mut _, buf.len()) };
        if n > 0 {
            return Read::Data(buf[..n as usize].to_vec());
        }
        if n == 0 {
            return Read::Closed;
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EAGAIN) => Read::Open,
            _ => Read::Closed,
        }
    }

    fn write_all(master: i32, mut data: &[u8]) {
        let mut tries = 0;
        while !data.is_empty() && tries < 200 {
            let n = unsafe { libc::write(master, data.as_ptr() as *const _, data.len()) };
            if n > 0 {
                data = &data[n as usize..];
            } else {
                tries += 1;
                thread::sleep(Duration::from_millis(1));
            }
        }
    }

    pub(super) fn start(
        shared: Arc<Shared>,
        stop: Arc<AtomicBool>,
    ) -> Result<(String, thread::JoinHandle<()>), String> {
        let baud = shared.machine.lock().unwrap().cfg.serial_baud;
        let (pty, name) = open_pty(baud)?;
        let handle = thread::spawn(move || serve(pty, shared, stop));
        Ok((format!("{LINK} → {name}"), handle))
    }

    fn serve(pty: Pty, s: Arc<Shared>, stop: Arc<AtomicBool>) {
        let m = pty.master;
        // connection of the program that has the port open
        let mut conn: Option<(u32, std::sync::mpsc::Receiver<String>, Arc<AtomicBool>)> = None;
        let mut warned = false;
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        while !stop.load(Ordering::SeqCst) && !s.stop.load(Ordering::SeqCst) {
            let r = read(m);
            match (&r, conn.is_some()) {
                (Read::Closed, true) => {
                    let (id, _, _) = conn.take().unwrap();
                    unregister_client(&s, id);
                }
                (Read::Data(_) | Read::Open, false) => {
                    let (id, rx, closed) = register_client(&s, "serial", addr);
                    {
                        let mut mach = s.machine.lock().unwrap();
                        let lossy = mach.cfg.serial_drop_overflow;
                        mach.set_lossy(id, lossy);
                        if mach.cfg.serial_reset_on_open {
                            mach.power_cycle();
                        }
                    }
                    flush(&s);
                    warned = false;
                    conn = Some((id, rx, closed));
                }
                _ => {}
            }
            let Some((id, rx, closed)) = &conn else {
                thread::sleep(Duration::from_millis(20));
                continue;
            };
            if closed.load(Ordering::SeqCst) {
                // servers restarted: forget the program, it has to open the port again
                unregister_client(&s, *id);
                conn = None;
                continue;
            }
            // the program sets its baud rate just after opening, so look again whenever data flows
            let mut garbled = || {
                let want = s.machine.lock().unwrap().cfg.serial_baud;
                let bad = client_baud(m).is_some_and(|b| b != want);
                if bad && !warned {
                    warned = true;
                    s.machine.lock().unwrap().report("baudMismatch", Some(*id));
                }
                bad
            };
            if let Read::Data(d) = r {
                let d = if garbled() { garble(&d) } else { d };
                s.machine.lock().unwrap().input(*id, &d);
                flush(&s);
            }
            while let Ok(line) = rx.try_recv() {
                let out = format!("{line}\r\n").into_bytes();
                write_all(m, &if garbled() { garble(&out) } else { out });
            }
            thread::sleep(Duration::from_millis(2));
        }
        if let Some((id, _, _)) = conn {
            unregister_client(&s, id);
        }
        drop(pty);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use crate::{Config, Runner};
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    fn read_until(f: &mut std::fs::File, want: &str) -> String {
        let t0 = Instant::now();
        let mut got = String::new();
        let mut buf = [0u8; 1024];
        while t0.elapsed() < Duration::from_secs(3) && !got.contains(want) {
            match f.read(&mut buf) {
                Ok(n) if n > 0 => got.push_str(&String::from_utf8_lossy(&buf[..n])),
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        got
    }

    fn open_raw(path: &str) -> std::fs::File {
        use std::os::unix::fs::OpenOptionsExt;
        use std::os::unix::io::AsRawFd;
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(path)
            .unwrap();
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            libc::tcgetattr(f.as_raw_fd(), &mut t);
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(f.as_raw_fd(), libc::TCSANOW, &t);
        }
        f
    }

    #[test]
    fn serial_port_answers_and_resets_on_open() {
        let r = Runner::start(Config {
            telnet_enabled: false,
            ws_enabled: false,
            camera_enabled: false,
            ruida_enabled: false,
            serial_enabled: true,
            ..Config::default()
        });
        let info = r.info().serial.expect("serial on").expect("pty created");
        assert!(info.starts_with(super::LINK), "{info}");
        // the device itself: other tests' machines may take over the shared link meanwhile
        let dev = info.rsplit(' ').next().unwrap().to_string();
        // move, then open the port: the board restarts and position 0 is where the head stands
        r.send_local(b"G0 X20\n");
        std::thread::sleep(Duration::from_millis(600));
        let mut f = open_raw(&dev);
        let hello = read_until(&mut f, "for help]");
        assert!(hello.contains("Grbl"), "{hello:?}");
        let snap = r.snapshot();
        assert_eq!(snap.mpos[0], 0.0);
        assert!((snap.head[0] - 20.0).abs() < 1e-6);
        f.write_all(b"$I\n").unwrap();
        let ans = read_until(&mut f, "ok");
        assert!(ans.contains("[VER:"), "{ans:?}");
        assert_eq!(r.clients().iter().filter(|c| c.kind == "serial").count(), 1);
        drop(f);
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(2) && !r.clients().is_empty() {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            r.clients().is_empty(),
            "closing the port ends the connection"
        );
    }

    #[test]
    fn garble_never_yields_a_line() {
        let g = super::garble(b"ok\r\n$I\n");
        assert!(!g.contains(&b'\n') && !g.windows(2).any(|w| w == b"ok"));
    }
}
