use tap::TryConv;

use crate::domain::client_commands::ClientCommands;
use crate::engine::Client;
#[cfg(test)]
use crate::hooks::mock_hooks::{
    shinqlx_drop_client, shinqlx_execute_client_command, shinqlx_send_server_command,
};
#[cfg(not(test))]
use crate::hooks::{
    shinqlx_drop_client, shinqlx_execute_client_command, shinqlx_send_server_command,
};

/// Adapter of the client commands port: goes through the hooks, so plugins see the commands, with
/// the client of the running engine looked up on each call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineClientCommands;

fn client_of(client_id: i32) -> Option<Client> {
    client_id.try_conv::<Client>().ok()
}

impl ClientCommands for EngineClientCommands {
    fn send_server_command(&self, client_id: Option<i32>, command: &str) -> bool {
        let Some(client_id) = client_id else {
            shinqlx_send_server_command(None, command);
            return true;
        };
        client_of(client_id)
            .map(|client| shinqlx_send_server_command(Some(client), command))
            .is_some()
    }

    fn execute(&self, client_id: i32, command: &str) -> bool {
        client_of(client_id)
            .map(|client| shinqlx_execute_client_command(Some(client), command, true))
            .is_some()
    }

    fn drop_client(&self, client_id: i32, reason: &str) -> bool {
        client_of(client_id)
            .map(|mut client| shinqlx_drop_client(&mut client, reason))
            .is_some()
    }
}

#[cfg(test)]
mod engine_client_commands_tests {
    use mockall::predicate;

    use super::{ClientCommands, EngineClientCommands};
    use crate::hooks::mock_hooks;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn commands_to_all_clients_go_through_the_hook() {
        let hook_ctx = mock_hooks::shinqlx_send_server_command_context();
        hook_ctx
            .expect()
            .withf(|client, command| client.is_none() && command == "cp \"hi\"\n")
            .times(1);

        assert!(EngineClientCommands.send_server_command(None, "cp \"hi\"\n"));
    }

    #[test]
    #[serial]
    fn commands_to_one_client_go_through_the_hook() {
        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| MockClient::new())
            .times(1);
        let hook_ctx = mock_hooks::shinqlx_send_server_command_context();
        hook_ctx
            .expect()
            .withf(|client, command| client.is_some() && command == "print \"hi\"\n")
            .times(1);

        assert!(EngineClientCommands.send_server_command(Some(2), "print \"hi\"\n"));
    }

    #[test]
    #[serial]
    fn client_commands_go_through_the_hook() {
        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| MockClient::new())
            .times(1);
        let hook_ctx = mock_hooks::shinqlx_execute_client_command_context();
        hook_ctx
            .expect()
            .withf(|client, command, client_ok| {
                client.is_some() && command == "say hello" && *client_ok
            })
            .times(1);

        assert!(EngineClientCommands.execute(2, "say hello"));
    }

    #[test]
    #[serial]
    fn dropping_goes_through_the_hook() {
        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| MockClient::new())
            .times(1);
        let hook_ctx = mock_hooks::shinqlx_drop_client_context();
        hook_ctx
            .expect()
            .withf(|_client, reason| reason == "was kicked.")
            .times(1);

        assert!(EngineClientCommands.drop_client(2, "was kicked."));
    }
}
