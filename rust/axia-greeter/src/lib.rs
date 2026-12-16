//! Bounded greetd IPC. Authentication and account policy belong to greetd/PAM.
use serde_json::{json, Value};
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    time::Duration,
};

const MAX_MESSAGE: usize = 65_536;
pub const SESSION_COMMAND: &str = "/usr/libexec/axia/fedora-session";

pub struct Client {
    stream: UnixStream,
}

impl Client {
    pub fn connect(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "greetd socket path must be absolute",
            ));
        }
        let stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(Duration::from_secs(120)))?;
        stream.set_write_timeout(Some(Duration::from_secs(120)))?;
        Ok(Self { stream })
    }

    fn request(&mut self, value: Value) -> io::Result<Value> {
        let mut data = serde_json::to_vec(&value).map_err(io::Error::other)?;
        if data.len() > MAX_MESSAGE {
            data.fill(0);
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "message too large",
            ));
        }
        let result = self
            .stream
            .write_all(&(data.len() as u32).to_ne_bytes())
            .and_then(|_| self.stream.write_all(&data));
        data.fill(0);
        result?;
        let mut header = [0; 4];
        self.stream.read_exact(&mut header)?;
        let len = u32::from_ne_bytes(header) as usize;
        if len == 0 || len > MAX_MESSAGE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid message length",
            ));
        }
        let mut response = vec![0; len];
        self.stream.read_exact(&mut response)?;
        let parsed: Value = serde_json::from_slice(&response)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid response"))?;
        match parsed.get("type").and_then(Value::as_str) {
            Some("success" | "error" | "auth_message") => Ok(parsed),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected response",
            )),
        }
    }

    pub fn create(&mut self, username: &str) -> io::Result<Value> {
        if username.is_empty() || username.len() > 256 || username.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid username",
            ));
        }
        self.request(json!({"type":"create_session", "username":username}))
    }

    pub fn answer(&mut self, response: Option<&str>) -> io::Result<Value> {
        self.request(json!({"type":"post_auth_message_response", "response":response}))
    }

    pub fn start(&mut self) -> io::Result<Value> {
        self.request(json!({"type":"start_session", "cmd":[SESSION_COMMAND], "env":[]}))
    }

    pub fn cancel(&mut self) -> io::Result<Value> {
        self.request(json!({"type":"cancel_session"}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn read_request(stream: &mut UnixStream) -> Value {
        let mut header = [0; 4];
        stream.read_exact(&mut header).unwrap();
        let mut data = vec![0; u32::from_ne_bytes(header) as usize];
        stream.read_exact(&mut data).unwrap();
        serde_json::from_slice(&data).unwrap()
    }

    fn send_response(stream: &mut UnixStream, value: Value) {
        let payload = serde_json::to_vec(&value).unwrap();
        let mut frame = (payload.len() as u32).to_ne_bytes().to_vec();
        frame.extend(payload);
        for chunk in frame.chunks(3) {
            stream.write_all(chunk).unwrap();
        }
    }

    #[test]
    fn multi_step_authentication_and_fixed_session() {
        let (left, mut right) = UnixStream::pair().unwrap();
        let worker = thread::spawn(move || {
            assert_eq!(
                read_request(&mut right),
                json!({"type":"create_session","username":"álvaro"})
            );
            send_response(
                &mut right,
                json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Password"}),
            );
            assert_eq!(
                read_request(&mut right),
                json!({"type":"post_auth_message_response","response":"example"})
            );
            send_response(&mut right, json!({"type":"success"}));
            assert_eq!(
                read_request(&mut right),
                json!({"type":"start_session","cmd":[SESSION_COMMAND],"env":[]})
            );
            send_response(&mut right, json!({"type":"success"}));
        });
        let mut client = Client { stream: left };
        assert_eq!(client.create("álvaro").unwrap()["type"], "auth_message");
        assert_eq!(client.answer(Some("example")).unwrap()["type"], "success");
        assert_eq!(client.start().unwrap()["type"], "success");
        worker.join().unwrap();
    }

    #[test]
    fn oversized_response_is_rejected() {
        let (left, mut right) = UnixStream::pair().unwrap();
        let worker = thread::spawn(move || {
            read_request(&mut right);
            right
                .write_all(&((MAX_MESSAGE + 1) as u32).to_ne_bytes())
                .unwrap();
        });
        let mut client = Client { stream: left };
        assert_eq!(
            client.create("alice").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        worker.join().unwrap();
    }

    #[test]
    fn authentication_rejection_is_returned_without_starting_session() {
        let (left, mut right) = UnixStream::pair().unwrap();
        let worker = thread::spawn(move || {
            assert_eq!(read_request(&mut right)["type"], "create_session");
            send_response(
                &mut right,
                json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Password"}),
            );
            assert_eq!(
                read_request(&mut right)["type"],
                "post_auth_message_response"
            );
            send_response(
                &mut right,
                json!({"type":"error","error_type":"auth_error","description":"Denied"}),
            );
            let mut byte = [0];
            assert_eq!(right.read(&mut byte).unwrap(), 0);
        });
        let mut client = Client { stream: left };
        client.create("alice").unwrap();
        assert_eq!(
            client.answer(Some("wrong")).unwrap()["error_type"],
            "auth_error"
        );
        drop(client);
        worker.join().unwrap();
    }

    #[test]
    fn cancel_does_not_start_session() {
        let (left, mut right) = UnixStream::pair().unwrap();
        let worker = thread::spawn(move || {
            assert_eq!(read_request(&mut right)["type"], "create_session");
            send_response(
                &mut right,
                json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Password"}),
            );
            assert_eq!(read_request(&mut right)["type"], "cancel_session");
            send_response(&mut right, json!({"type":"success"}));
        });
        let mut client = Client { stream: left };
        client.create("alice").unwrap();
        assert_eq!(client.cancel().unwrap()["type"], "success");
        worker.join().unwrap();
    }
}
