use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

pub const START: &str = "System/syncthing/start.sh";
pub const GUI_PORT: u16 = 8384;
const STOP_GRACE: Duration = Duration::from_secs(5);
pub const RETRY: Duration = Duration::from_secs(30);

pub struct Syncthing {
    child: Child,
    asked_to_stop: Option<Instant>,
    reaped: bool,
}

impl Syncthing {
    pub fn start(root: &Path) -> Option<std::io::Result<Syncthing>> {
        let script = root.join(START);
        if !script.is_file() {
            return None;
        }
        close_on_exec();
        let child = Command::new("/bin/sh")
            .arg(script)
            .env("SLOT_ROOT", root)
            .current_dir(root)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        Some(child.map(|child| {
            eprintln!("slot: syncthing: started as {}", child.id());
            Syncthing {
                child,
                asked_to_stop: None,
                reaped: false,
            }
        }))
    }

    pub fn stop(&mut self) {
        if self.asked_to_stop.is_some() || self.reaped {
            return;
        }
        eprintln!("slot: syncthing: asking {} to quit", self.child.id());
        self.signal(libc::SIGTERM);
        self.asked_to_stop = Some(Instant::now());
    }

    pub fn stopping(&self) -> bool {
        self.asked_to_stop.is_some()
    }

    pub fn poll(&mut self) -> Option<ExitStatus> {
        if self.reaped {
            return None;
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                self.reaped = true;
                self.signal(libc::SIGKILL);
                Some(status)
            }
            Ok(None) => {
                if self
                    .asked_to_stop
                    .is_some_and(|at| at.elapsed() >= STOP_GRACE)
                {
                    eprintln!(
                        "slot: syncthing: {} did not quit, killing it",
                        self.child.id()
                    );
                    self.signal(libc::SIGKILL);
                    self.asked_to_stop = Some(Instant::now());
                }
                None
            }
            Err(e) => {
                eprintln!("slot: syncthing: {e}");
                None
            }
        }
    }

    pub fn end(&mut self, wait: Duration) {
        if self.reaped {
            return;
        }
        self.signal(libc::SIGTERM);
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if let Ok(Some(_)) = self.child.try_wait() {
                self.reaped = true;
                self.signal(libc::SIGKILL);
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.signal(libc::SIGKILL);
        let _ = self.child.wait();
        self.reaped = true;
    }

    // The whole group is signalled so the programs Syncthing starts quit with it.
    fn signal(&self, sig: libc::c_int) {
        unsafe {
            libc::kill(-(self.child.id() as libc::pid_t), sig);
        }
    }
}

impl Drop for Syncthing {
    fn drop(&mut self) {
        self.end(Duration::from_secs(2));
    }
}

#[derive(Default)]
pub struct Runner {
    syncthing: Option<Syncthing>,
    failed: Option<Instant>,
}

impl Runner {
    pub fn sync(&mut self, root: &Path, wanted: bool) -> bool {
        if let Some(syncthing) = &mut self.syncthing {
            if !wanted {
                syncthing.stop();
            }
            if let Some(status) = syncthing.poll() {
                eprintln!("slot: syncthing: ended, {status}");
                if !syncthing.stopping() {
                    self.failed = Some(Instant::now());
                }
                self.syncthing = None;
            }
        } else if wanted && self.failed.is_none_or(|at| at.elapsed() >= RETRY) {
            match Syncthing::start(root) {
                Some(Ok(syncthing)) => self.syncthing = Some(syncthing),
                Some(Err(e)) => {
                    eprintln!("slot: syncthing: could not start: {e}");
                    self.failed = Some(Instant::now());
                }
                None => self.failed = Some(Instant::now()),
            }
        }
        self.syncthing.as_ref().is_some_and(|s| !s.stopping())
    }

    pub fn end(&mut self) {
        if let Some(mut syncthing) = self.syncthing.take() {
            syncthing.end(Duration::from_secs(3));
        }
    }
}

fn close_on_exec() {
    let Ok(fds) = std::fs::read_dir("/proc/self/fd") else {
        return;
    };
    let fds: Vec<libc::c_int> = fds
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(|fd| *fd > 2)
        .collect();
    for fd in fds {
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOPS: &str = "trap 'exit 0' TERM\nwhile :; do sleep 0.05; done\n";

    fn card(script: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write_script(dir.path(), script);
        dir
    }

    fn write_script(root: &Path, script: &str) {
        std::fs::create_dir_all(root.join("System/syncthing")).unwrap();
        std::fs::write(root.join(START), script).unwrap();
    }

    fn wait_for_end(s: &mut Syncthing) -> Option<ExitStatus> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = s.poll() {
                return Some(status);
            }
            if Instant::now() > until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn sync_until_ended(runner: &mut Runner, root: &Path, wanted: bool) {
        let until = Instant::now() + Duration::from_secs(5);
        while runner.syncthing.is_some() {
            runner.sync(root, wanted);
            assert!(Instant::now() < until, "it never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn gone(pid: libc::pid_t) -> bool {
        unsafe { libc::kill(pid, 0) != 0 }
    }

    #[test]
    fn a_card_without_the_script_starts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Syncthing::start(dir.path()).is_none());
    }

    #[test]
    fn it_starts_from_the_card_and_quits_with_its_children_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let pids = root.join("pids");
        write_script(
            root,
            &format!(
                "sleep 30 &\necho $! > '{}'\n[ \"$SLOT_ROOT\" = \"$PWD\" ] || exit 3\ntrap 'exit 0' TERM\nwhile :; do sleep 0.05; done\n",
                pids.display()
            ),
        );
        let mut s = Syncthing::start(root).unwrap().unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while !pids.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(s.poll().is_none(), "it keeps running until asked");
        let helper: libc::pid_t = std::fs::read_to_string(&pids)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        s.stop();
        assert!(s.stopping());
        let status = wait_for_end(&mut s);
        assert!(status.is_some_and(|s| s.success()), "{status:?}");
        std::thread::sleep(Duration::from_millis(100));
        let helper_alive = !gone(helper)
            && !std::fs::read_to_string(format!("/proc/{helper}/stat"))
                .is_ok_and(|s| s.split_whitespace().nth(2) == Some("Z"));
        assert!(!helper_alive, "the program it started quits with it");
    }

    #[test]
    fn a_script_that_ignores_the_request_is_killed_on_drop() {
        let dir = card("trap '' TERM\nwhile :; do sleep 0.05; done\n");
        let s = Syncthing::start(dir.path()).unwrap().unwrap();
        let pid = s.child.id() as libc::pid_t;
        let at = Instant::now();
        drop(s);
        assert!(at.elapsed() < Duration::from_secs(4));
        assert!(gone(pid), "it is gone");
    }

    #[test]
    fn a_runner_on_a_card_without_the_script_waits_before_looking_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut runner = Runner::default();
        assert!(!runner.sync(root, true));
        write_script(root, LOOPS);
        for _ in 0..5 {
            assert!(!runner.sync(root, true));
        }
        assert!(runner.syncthing.is_none(), "it waits before trying again");
        runner.failed = Instant::now().checked_sub(RETRY);
        assert!(runner.sync(root, true), "it tries again after the wait");
        runner.end();
        assert!(runner.syncthing.is_none());
    }

    #[test]
    fn a_script_that_ends_by_itself_is_started_again_only_after_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let runs = root.join("runs");
        write_script(root, &format!("echo run >> '{}'\n", runs.display()));
        let count = || {
            std::fs::read_to_string(&runs)
                .map(|s| s.lines().count())
                .unwrap_or(0)
        };
        let mut runner = Runner::default();
        assert!(runner.sync(root, true));
        sync_until_ended(&mut runner, root, true);
        assert!(!runner.sync(root, true), "it reports the end");
        for _ in 0..20 {
            assert!(!runner.sync(root, true));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(count(), 1, "nothing starts during the wait");
        runner.failed = Instant::now().checked_sub(RETRY);
        assert!(runner.sync(root, true), "it starts again after the wait");
        sync_until_ended(&mut runner, root, true);
        assert_eq!(count(), 2);
    }

    #[test]
    fn a_runner_told_it_is_not_wanted_stops_the_script() {
        let dir = card(LOOPS);
        let root = dir.path();
        let mut runner = Runner::default();
        assert!(runner.sync(root, true));
        let pid = runner.syncthing.as_ref().unwrap().child.id() as libc::pid_t;
        std::thread::sleep(Duration::from_millis(100));
        assert!(runner.sync(root, true), "it keeps running while wanted");
        assert!(!runner.sync(root, false), "it reports the stop at once");
        sync_until_ended(&mut runner, root, false);
        assert!(gone(pid), "it is gone");
        assert!(
            runner.failed.is_none(),
            "a stop slot asked for is no failure"
        );
        assert!(!runner.sync(root, false));
        assert!(runner.sync(root, true), "it starts again when wanted");
        runner.end();
        assert!(runner.syncthing.is_none());
    }
}
