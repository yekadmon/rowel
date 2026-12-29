//! The process-wide listener and browser registration change independently.

use std::io;

use rowel_broker::actions::ClientAccess;
use rowel_broker::manifest::CustomBrowser;
use rowel_broker::server::Lock;

/// The browser manifest state that was last applied: KeePassXC compatibility
/// plus the configured custom browser paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Registration {
    pub compat: bool,
    pub custom: Vec<CustomBrowser>,
}

/// One of the process's two sockets: the shared one the CLI, agents and
/// extension proxies connect to, or the SSH agent's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Socket {
    Shared,
    Ssh,
}

// A bound listener lives for the process, alongside the one-broker lock,
// which is taken before the first of them binds. With its switches off a
// listener refuses new streams and the broker ends existing connections at
// their next request. Re-enabling reuses it.
pub(super) struct Runtime {
    lock: Option<Lock>,
    shared: bool,
    ssh: bool,
    // None until manifests have been requested, then the applied registration.
    registration: Option<Registration>,
    #[cfg(target_os = "macos")]
    pub(super) safari_started: bool,
}

impl Runtime {
    pub(super) const fn new() -> Self {
        Self {
            lock: None,
            shared: false,
            ssh: false,
            registration: None,
            #[cfg(target_os = "macos")]
            safari_started: false,
        }
    }

    pub(super) fn apply(
        &mut self,
        access: ClientAccess,
        ssh: bool,
        desired: Registration,
        register: impl FnOnce(Option<&Registration>, Option<&Registration>),
        lock: impl FnOnce() -> io::Result<Lock>,
        mut listen: impl FnMut(Socket) -> io::Result<()>,
    ) -> io::Result<()> {
        // Repair manifests on launch when enabled; never install them for an
        // agent, nor change them as a side effect of an agent preference.
        let registration = access.extensions.then_some(desired);
        if self.registration != registration {
            register(self.registration.as_ref(), registration.as_ref());
            self.registration = registration;
        }
        let shared = access.listening() && !self.shared;
        let ssh = ssh && !self.ssh;
        if !shared && !ssh {
            return Ok(());
        }
        // Never take over a live `rowel serve`. The next settings change can
        // retry a failed lock, bind or spawn, but never start a second
        // listener on a socket. One socket failing does not keep the other
        // from being tried.
        if self.lock.is_none() {
            self.lock = Some(lock()?);
        }
        let mut start = |socket, wanted: bool, started: &mut bool| {
            if wanted {
                listen(socket)?;
                *started = true;
            }
            Ok(())
        };
        let shared = start(Socket::Shared, shared, &mut self.shared);
        let ssh = start(Socket::Ssh, ssh, &mut self.ssh);
        shared.and(ssh)
    }
}

#[cfg(test)]
mod tests {
    use super::{io, ClientAccess, CustomBrowser, Lock, Registration, Runtime, Socket};
    use rowel_broker::manifest::Family;

    #[test]
    fn one_listener_across_switches_and_only_autofill_writes_manifests() {
        for first in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut runtime = Runtime::new();
            let mut registrations = Vec::new();
            let mut locks = 0;
            let mut started = Vec::new();
            // Each client family can be the first to start the broker.
            // Neither enabling the second nor continuing alone rebinds it.
            for (extensions, agents, compat) in [
                (false, false, true),
                (first, !first, true),
                (true, true, true),
                (true, true, false),
                (false, true, false),
                (false, false, true),
                (false, true, true),
            ] {
                runtime
                    .apply(
                        ClientAccess { extensions, agents },
                        false,
                        Registration {
                            compat,
                            custom: Vec::new(),
                        },
                        |_prev, registration| {
                            registrations.push(registration.map(|r| r.compat));
                        },
                        || {
                            locks += 1;
                            Lock::take(root.path()).map_err(io::Error::other)
                        },
                        |socket| {
                            started.push(socket);
                            Ok(())
                        },
                    )
                    .unwrap();
                assert_eq!(locks, usize::from(runtime.lock.is_some()));
                assert_eq!(started.len(), locks);
                if extensions || agents {
                    assert!(runtime.lock.is_some());
                }
                assert_eq!(
                    runtime.registration,
                    extensions.then_some(Registration {
                        compat,
                        custom: Vec::new()
                    })
                );
            }
            assert_eq!(started, [Socket::Shared]);
            assert_eq!(registrations, [Some(true), Some(false), None]);
        }
    }

    #[test]
    fn custom_browser_changes_trigger_registration_only_while_autofill_is_on() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = Runtime::new();
        let mut changes = Vec::new();
        let ardia = CustomBrowser {
            path: "/home/me/.local/share/ardia-uspro/Chromium".into(),
            label: "Ardia".into(),
            family: Family::Chromium,
        };
        let firefox = CustomBrowser {
            path: "/home/me/.librewolf".into(),
            label: String::new(),
            family: Family::Firefox,
        };
        let lock = || Lock::take(root.path()).map_err(io::Error::other);

        // Adding while autofill is off does not touch manifests.
        runtime
            .apply(
                ClientAccess {
                    extensions: false,
                    agents: false,
                },
                false,
                Registration {
                    compat: true,
                    custom: vec![ardia.clone()],
                },
                |_prev, _next| panic!("must not register while autofill is off"),
                lock,
                |_| Ok(()),
            )
            .unwrap();

        // Turning autofill on registers with [ardia].
        for custom in [
            vec![ardia.clone()],
            vec![ardia.clone(), firefox.clone()],
            vec![firefox.clone()],
        ] {
            runtime
                .apply(
                    ClientAccess {
                        extensions: true,
                        agents: false,
                    },
                    false,
                    Registration {
                        compat: true,
                        custom,
                    },
                    |prev, next| {
                        changes.push((
                            prev.map(|r| r.custom.clone()),
                            next.map(|r| r.custom.clone()),
                        ));
                    },
                    lock,
                    |_| Ok(()),
                )
                .unwrap();
        }
        // Unchanged custom list with agents toggled does not re-register.
        runtime
            .apply(
                ClientAccess {
                    extensions: true,
                    agents: true,
                },
                false,
                Registration {
                    compat: true,
                    custom: vec![firefox.clone()],
                },
                |_, _| panic!("unchanged registration must not re-run"),
                lock,
                |_| Ok(()),
            )
            .unwrap();
        // Turning autofill off hands previous custom list to unregister.
        runtime
            .apply(
                ClientAccess {
                    extensions: false,
                    agents: false,
                },
                false,
                Registration {
                    compat: true,
                    custom: vec![firefox.clone()],
                },
                |prev, next| {
                    changes.push((
                        prev.map(|r| r.custom.clone()),
                        next.map(|r| r.custom.clone()),
                    ));
                },
                lock,
                |_| Ok(()),
            )
            .unwrap();

        assert_eq!(
            changes,
            vec![
                (None, Some(vec![ardia.clone()])),
                (
                    Some(vec![ardia.clone()]),
                    Some(vec![ardia, firefox.clone()])
                ),
                (
                    Some(vec![
                        CustomBrowser {
                            path: "/home/me/.local/share/ardia-uspro/Chromium".into(),
                            label: "Ardia".into(),
                            family: Family::Chromium,
                        },
                        firefox.clone()
                    ]),
                    Some(vec![firefox.clone()])
                ),
                (Some(vec![firefox]), None),
            ]
        );
    }

    // The SSH agent's socket is its own: bound when its switch is first on,
    // whichever socket came first, under the one lock, and never twice.
    #[test]
    fn the_ssh_socket_starts_with_its_own_switch_under_the_one_lock() {
        let off = ClientAccess {
            extensions: false,
            agents: false,
        };
        let agents = ClientAccess {
            extensions: false,
            agents: true,
        };
        for order in [
            [(off, true), (agents, true)],
            [(agents, false), (agents, true)],
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut runtime = Runtime::new();
            let mut locks = 0;
            let mut started = Vec::new();
            for (access, ssh) in order.into_iter().chain([(off, false), (agents, true)]) {
                runtime
                    .apply(
                        access,
                        ssh,
                        Registration {
                            compat: true,
                            custom: Vec::new(),
                        },
                        |_, _| panic!("neither agents nor SSH touch the manifests"),
                        || {
                            locks += 1;
                            Lock::take(root.path()).map_err(io::Error::other)
                        },
                        |socket| {
                            started.push(socket);
                            Ok(())
                        },
                    )
                    .unwrap();
            }
            assert_eq!(locks, 1);
            started.sort_by_key(|socket| *socket == Socket::Ssh);
            assert_eq!(started, [Socket::Shared, Socket::Ssh]);
        }
    }

    #[test]
    fn a_failed_start_can_be_retried() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = Runtime::new();
        let agents = ClientAccess {
            extensions: false,
            agents: true,
        };
        let no_registration = |_: Option<&Registration>, _: Option<&Registration>| {
            panic!("agents alone must not touch the manifests")
        };
        let lock = || Lock::take(root.path()).map_err(io::Error::other);
        let empty = || Registration {
            compat: true,
            custom: Vec::new(),
        };
        // A lock another broker holds, then a socket that will not bind:
        // neither counts as started, and the SSH socket is tried all the same.
        assert!(runtime
            .apply(
                agents,
                true,
                empty(),
                no_registration,
                || Err(io::Error::other("busy")),
                |_| panic!("nothing binds without the lock"),
            )
            .is_err());
        assert!(runtime.lock.is_none());
        let mut tried = Vec::new();
        assert!(runtime
            .apply(agents, true, empty(), no_registration, lock, |socket| {
                tried.push(socket);
                match socket {
                    Socket::Shared => Err(io::Error::other("in use")),
                    Socket::Ssh => Ok(()),
                }
            })
            .is_err());
        assert_eq!(tried, [Socket::Shared, Socket::Ssh]);
        assert!(runtime.lock.is_some() && !runtime.shared && runtime.ssh);
        let mut retried = Vec::new();
        runtime
            .apply(
                agents,
                true,
                empty(),
                no_registration,
                || panic!("the lock is held already"),
                |socket| {
                    retried.push(socket);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(retried, [Socket::Shared]);
    }
}
