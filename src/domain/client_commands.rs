//! Port for the commands that go to and come from a client.

/// Sends commands to the clients and runs commands for them, the way plugins see them.
pub(crate) trait ClientCommands: Send + Sync {
    /// Sends the server command to the client, or to all clients if there is none given.
    ///
    /// `false` if the client does not exist.
    fn send_server_command(&self, client_id: Option<i32>, command: &str) -> bool;

    /// Runs the command as if the client had sent it; `false` if the client does not exist.
    fn execute(&self, client_id: i32, command: &str) -> bool;

    /// Disconnects the client with the reason; `false` if the client does not exist.
    fn drop_client(&self, client_id: i32, reason: &str) -> bool;
}

/// What was asked of the clients.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClientCall {
    ServerCommand {
        client_id: Option<i32>,
        command: String,
    },
    Execute {
        client_id: i32,
        command: String,
    },
    Drop {
        client_id: i32,
        reason: String,
    },
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::BTreeSet;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{ClientCall, ClientCommands};

    #[derive(Debug, Default)]
    struct State {
        clients: BTreeSet<i32>,
        calls: Vec<ClientCall>,
    }

    /// Clients that only remember what they were told, so tests need no engine.
    ///
    /// Only the slots given to `with_client` exist; commands to all clients always work. Clones share
    /// their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryClientCommands {
        state: Arc<Mutex<State>>,
    }

    impl MemoryClientCommands {
        pub(crate) fn with_client(self, client_id: i32) -> Self {
            self.state.lock().clients.insert(client_id);
            self
        }

        /// The calls to existing clients in the order they were made.
        pub(crate) fn calls(&self) -> Vec<ClientCall> {
            self.state.lock().calls.clone()
        }
    }

    impl ClientCommands for MemoryClientCommands {
        fn send_server_command(&self, client_id: Option<i32>, command: &str) -> bool {
            let mut state = self.state.lock();
            let exists = client_id.is_none_or(|client_id| state.clients.contains(&client_id));
            if exists {
                state.calls.push(ClientCall::ServerCommand {
                    client_id,
                    command: command.to_owned(),
                });
            }
            exists
        }

        fn execute(&self, client_id: i32, command: &str) -> bool {
            let mut state = self.state.lock();
            let exists = state.clients.contains(&client_id);
            if exists {
                state.calls.push(ClientCall::Execute {
                    client_id,
                    command: command.to_owned(),
                });
            }
            exists
        }

        fn drop_client(&self, client_id: i32, reason: &str) -> bool {
            let mut state = self.state.lock();
            let exists = state.clients.contains(&client_id);
            if exists {
                state.calls.push(ClientCall::Drop {
                    client_id,
                    reason: reason.to_owned(),
                });
            }
            exists
        }
    }

    #[cfg(test)]
    mod memory_client_commands_tests {
        use pretty_assertions::assert_eq;

        use super::{ClientCall, ClientCommands, MemoryClientCommands};

        #[test]
        fn calls_to_existing_clients_are_remembered_in_order() {
            let clients = MemoryClientCommands::default().with_client(2);

            assert!(clients.send_server_command(Some(2), "print \"hi\"\n"));
            assert!(clients.execute(2, "say hello"));
            assert!(clients.drop_client(2, "bye"));

            assert_eq!(
                clients.calls(),
                [
                    ClientCall::ServerCommand {
                        client_id: Some(2),
                        command: "print \"hi\"\n".to_owned()
                    },
                    ClientCall::Execute {
                        client_id: 2,
                        command: "say hello".to_owned()
                    },
                    ClientCall::Drop {
                        client_id: 2,
                        reason: "bye".to_owned()
                    },
                ]
            );
        }

        #[test]
        fn missing_clients_are_refused_but_everybody_can_be_addressed() {
            let clients = MemoryClientCommands::default();

            assert!(!clients.execute(3, "say hello"));
            assert!(!clients.drop_client(3, "bye"));
            assert!(!clients.send_server_command(Some(3), "cp"));
            assert!(clients.send_server_command(None, "cp"));
            assert_eq!(clients.calls().len(), 1);
        }
    }
}
