#![cfg(unix)]

use std::fs::{self, File};
use std::io::Write;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

#[test]
fn launcher_recovers_an_unreleased_terminal_without_changing_the_exit_status() {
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
    // The fixture can exit normally or die after claiming the terminal.
    // Cleanup uses the real executable on a fresh, isolated pseudo-terminal.
    fs::write(
        &child,
        br#"#!/bin/sh
if [ "$1" = --clear-frontend-input ]; then exec "$REAL_FRONTEND" "$@"; fi
[ "$DEGAUSS_TTY_NOTICE_PARENT" = "$PPID" ] || exit 70
case "$TTY_CLAIM" in active) printf 1 >&3;; released) printf 0 >&3;; esac
if [ "$TOUCH_TTY" = yes ]; then
    stty -echo -icanon -isig min 0 time 0 || exit 71
    if [ "$CHILD_STATUS" = 137 ]; then kill -KILL "$$"; fi
fi
exit "$CHILD_STATUS"
"#,
    )
    .unwrap();
    fs::set_permissions(&child, fs::Permissions::from_mode(0o755)).unwrap();
    for (status, args, quiet, claim, discarded, change_mode) in [
        (0, &[][..], true, "active", true, false),
        (0, &[][..], false, "active", true, true),
        (0, &[][..], false, "released", false, false),
        (42, &[][..], true, "active", true, false),
        (137, &[][..], true, "active", true, false),
        (137, &[][..], false, "active", true, true),
        (137, &[][..], true, "none", false, false),
        (137, &[][..], true, "released", false, false),
        (137, &[][..], false, "none", false, false),
        (137, &["--audit"][..], false, "none", false, false),
        (137, &["--audit"][..], true, "none", false, false),
        (
            137,
            &["--validate-catalogue", "unused.toml"][..],
            true,
            "none",
            false,
            false,
        ),
    ] {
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
        if quiet {
            // SAFETY: initialize fields that the kernel's TCGETS need not fill.
            let mut state: libc::termios = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { libc::tcgetattr(s, &mut state) }, 0);
            state.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
            state.c_cc[libc::VMIN] = 0;
            state.c_cc[libc::VTIME] = 0;
            assert_eq!(unsafe { libc::tcsetattr(s, libc::TCSANOW, &state) }, 0);
        }
        // SAFETY: both initialized structs are destination buffers for the same PTY.
        let mut initial: libc::termios = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::tcgetattr(s, &mut initial) }, 0);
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
            .args(args)
            .env("CHILD_STATUS", status.to_string())
            .env("TTY_CLAIM", claim)
            .env("TOUCH_TTY", if change_mode { "yes" } else { "no" })
            .env("REAL_FRONTEND", env!("CARGO_BIN_EXE_degauss"))
            .env("DEGAUSS_NATIVE_SCRIPTS", "1")
            .stdin(slave.try_clone().unwrap())
            .stdout(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(status), "{:?}", run.stderr);
        if !change_mode {
            assert!(run.stderr.is_empty(), "{:?}", run.stderr);
        }
        let mut restored: libc::termios = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::tcgetattr(s, &mut restored) }, 0);
        assert_eq!(restored.c_lflag, initial.c_lflag);
        assert_eq!(restored.c_cc, initial.c_cc);
        let mut available: libc::c_int = 0;
        // SAFETY: FIONREAD writes an integer count, not the input contents.
        assert_eq!(unsafe { libc::ioctl(s, libc::FIONREAD, &mut available) }, 0);
        assert_eq!(
            available == 0,
            discarded,
            "status={status} args={args:?} quiet={quiet}"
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
    let conflict = Command::new(env!("CARGO_BIN_EXE_degauss"))
        .args(["--clear-frontend-input", "--version"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    assert!(conflict.stdout.is_empty());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("cannot be combined"));
    fs::remove_dir_all(root).unwrap();
}
