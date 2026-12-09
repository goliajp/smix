//! What a teardown reads of the port it closed.

use super::HealthRead;

/// What a teardown says of `port`, from one `GET /health` made
/// afterwards: the line to print, or the problem when something still
/// answers.
///
/// Closed is a refused connection. A listener that takes the connection
/// and says nothing still holds the port, so that is said instead: the
/// stop was made, and whether it emptied the port is not known.
pub(crate) fn port_after_teardown(port: u16, heard: &HealthRead) -> Result<String, String> {
    match heard {
        HealthRead::Refused => Ok(format!("runner down: port {port} closed")),
        HealthRead::Inconclusive(why) => Ok(format!(
            "runner down: port {port} was not refused after teardown: {why}"
        )),
        HealthRead::Answers => Err(format!(
            "port {port} still answers /health after teardown — inspect \
             `pgrep -fl xcodebuild`"
        )),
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
        let said = port_after_teardown(port, &read_health(port)).expect("nothing answers");
        assert!(
            said.starts_with(&format!(
                "runner down: port {port} was not refused after teardown: "
            )),
            "{said}"
        );
        drop(listener);
        assert_eq!(
            port_after_teardown(port, &read_health(port)),
            Ok(format!("runner down: port {port} closed"))
        );
    }

    #[test]
    fn an_answer_is_a_problem_in_its_own_sentence() {
        let said = port_after_teardown(22087, &HealthRead::Answers).expect_err("it answers");
        assert!(said.contains("port 22087 still answers /health"), "{said}");
    }
}
