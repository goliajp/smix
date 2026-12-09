//! What a teardown reads of the port it closed.

use super::HealthRead;

/// What is wrong with `port` after a teardown, from one `GET /health`
/// made afterwards. Nothing only when the connection was refused: a
/// listener that takes the connection and says nothing still holds the
/// port, and the next bring-up there would wait on it.
pub(crate) fn port_left_open(port: u16, heard: &HealthRead) -> Option<String> {
    match heard {
        HealthRead::Refused => None,
        HealthRead::Answers => Some(format!(
            "port {port} still answers /health after teardown — inspect \
             `pgrep -fl xcodebuild`"
        )),
        HealthRead::Inconclusive(why) => {
            Some(format!("port {port} was not refused after teardown: {why}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::read_health;

    #[test]
    fn a_port_that_takes_a_connection_and_says_nothing_is_not_closed() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        // the connection waits in the backlog: nothing is read or written
        let said = port_left_open(port, &read_health(port)).expect("the port is held");
        assert!(
            said.starts_with(&format!("port {port} was not refused after teardown: ")),
            "{said}"
        );
        drop(listener);
        assert_eq!(port_left_open(port, &read_health(port)), None);
    }

    #[test]
    fn an_answer_keeps_its_own_sentence() {
        let said = port_left_open(22087, &HealthRead::Answers).expect("it answers");
        assert!(said.contains("port 22087 still answers /health"), "{said}");
    }
}
