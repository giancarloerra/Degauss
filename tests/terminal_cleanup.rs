#![cfg(unix)]

use std::fs::{self, File};
use std::io::Write;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

#[test]
fn launcher_discards_pending_input_after_signal_exit_without_changing_the_exit_status() {
    let root = (0..)
        .map(|n| std::env::temp_dir().join(format!("degauss-tty-{}-{n}", std::process::id())))
        .find(|p| match fs::create_dir(p) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
            Err(e) => panic!("{e}"),
        })
        .unwrap();
    let shim = root.join("degauss.sh");
    fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/deploy/Scripts/degauss.sh"),
        &shim,
    )
    .unwrap();
    let dir = root.join(".config/degauss");
    fs::create_dir_all(&dir).unwrap();
    let child = dir.join("degauss");
    // The fixture returns the shell's signal-exit status. Cleanup itself
    // is the real executable operating on a fresh, isolated pseudo-terminal.
    fs::write(&child,b"#!/bin/sh\nif [ \"$1\" = --clear-frontend-input ]; then exec \"$REAL_FRONTEND\" \"$@\"; fi\nexit \"$CHILD_STATUS\"\n").unwrap();
    fs::set_permissions(&child, fs::Permissions::from_mode(0o755)).unwrap();
    for status in [0, 42, 137] {
        let (mut m, mut s) = (-1, -1);
        // SAFETY: openpty fills both fds; optional arguments are unused.
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut m,
                    &mut s,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            },
            0
        );
        // SAFETY: the two newly opened descriptors each have one owner.
        let (mut master, slave) = unsafe { (File::from_raw_fd(m), File::from_raw_fd(s)) };
        master.write_all(b"keyboard-test\n").unwrap();
        let mut ready = libc::pollfd {
            fd: slave.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one initialized pollfd is supplied.
        assert_eq!(unsafe { libc::poll(&mut ready, 1, 2000) }, 1);
        let run = Command::new("bash")
            .arg(&shim)
            .env("CHILD_STATUS", status.to_string())
            .env("REAL_FRONTEND", env!("CARGO_BIN_EXE_degauss"))
            .env("DEGAUSS_NATIVE_SCRIPTS", "1")
            .stdin(slave.try_clone().unwrap())
            .stdout(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(status), "{:?}", run.stderr);
        assert!(run.stderr.is_empty(), "{:?}", run.stderr);
        ready.revents = 0;
        assert_eq!(
            unsafe { libc::poll(&mut ready, 1, 0) },
            i32::from(status != 137),
            "normal exits and native script handover must not start an extra cleanup process"
        );
    }
    let no_tty = Command::new(env!("CARGO_BIN_EXE_degauss"))
        .arg("--clear-frontend-input")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        !no_tty.status.success()
            && String::from_utf8_lossy(&no_tty.stderr).contains("clearing frontend terminal input")
    );
    fs::remove_dir_all(root).unwrap();
}
