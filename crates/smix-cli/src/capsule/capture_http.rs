//! Capture server requests issued during capsule startup and teardown.
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CaptureError {
    #[error("only http:// supported, got {0}")]
    Scheme(String),
    #[error("port parse: {0}")]
    Port(#[from] std::num::ParseIntError),
    #[error("no socket addr for {0}")]
    NoAddress(String),
    #[error("{operation}: {source}")]
    Io {
        operation: String,
        source: std::io::Error,
    },
    #[error("malformed status line: {0:?}")]
    MalformedStatus(String),
    #[error("status={code} body={body}")]
    Status { code: u16, body: String },
}

impl CaptureError {
    pub(crate) fn already_gone(&self) -> bool {
        matches!(
            self,
            Self::Status {
                code: 404 | 410,
                ..
            }
        )
    }
}

pub(crate) fn post_json(url: &str, body: &str) -> Result<String, CaptureError> {
    let (host, port, path) = parse_url(url)?;
    let mut stream = TcpStream::connect_timeout(
        &(host.as_str(), port)
            .to_socket_addrs()
            .map_err(|source| CaptureError::Io {
                operation: format!("resolve {host}:{port}"),
                source,
            })?
            .next()
            .ok_or_else(|| CaptureError::NoAddress(format!("{host}:{port}")))?,
        Duration::from_secs(5),
    )
    .map_err(|source| CaptureError::Io {
        operation: format!("connect {host}:{port}"),
        source,
    })?;
    // A stop can drain an eight-second recording round and then flush the encoder.
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|source| CaptureError::Io {
            operation: "set read_timeout".into(),
            source,
        })?;
    let req = format!(
        "POST {path} HTTP/1.0\r\nHost: {host}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|source| CaptureError::Io {
            operation: "write".into(),
            source,
        })?;
    let mut resp = String::new();
    stream
        .read_to_string(&mut resp)
        .map_err(|source| CaptureError::Io {
            operation: "read".into(),
            source,
        })?;
    response_body(&resp)
}

fn response_body(resp: &str) -> Result<String, CaptureError> {
    let status_line = resp.lines().next().unwrap_or("");
    // HTTP/1.1 200 OK
    let mut fields = status_line.split_whitespace();
    if !matches!(fields.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
        return Err(CaptureError::MalformedStatus(status_line.into()));
    }
    let status_code: u16 = fields
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| CaptureError::MalformedStatus(status_line.into()))?;
    if (200..300).contains(&status_code) {
        Ok(resp
            .split_once("\r\n\r\n")
            .map_or("", |(_, body)| body)
            .to_owned())
    } else {
        Err(CaptureError::Status {
            code: status_code,
            body: resp.lines().last().unwrap_or("").into(),
        })
    }
}

fn parse_url(url: &str) -> Result<(String, u16, String), CaptureError> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| CaptureError::Scheme(url.into()))?;
    let (host_port, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = if let Some((h, p)) = host_port.split_once(':') {
        (h.to_string(), p.parse()?)
    } else {
        (host_port.to_string(), 80)
    };
    Ok((host, port, format!("/{path}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_http_status_can_say_a_capture_is_gone() {
        for code in [404, 410, 500, 503] {
            let raw = format!("HTTP/1.0 {code} error\r\n\r\nupstream status=404");
            let error = response_body(&raw).expect_err("HTTP error");
            assert_eq!(error.already_gone(), matches!(code, 404 | 410));
            assert_eq!(
                error.to_string(),
                format!("status={code} body=upstream status=404")
            );
        }
        let malformed = response_body("garbage 410 status=410").expect_err("no HTTP status");
        assert!(!malformed.already_gone());
    }

    #[test]
    fn a_bad_capture_port_preserves_its_parse_error() {
        use std::error::Error;
        let error = post_json("http://localhost:bad/", "{}").expect_err("invalid port");
        assert!(matches!(error, CaptureError::Port(_)));
        assert!(error.source().unwrap().is::<std::num::ParseIntError>());
        assert_eq!(
            error.to_string(),
            "port parse: invalid digit found in string"
        );
    }
}
