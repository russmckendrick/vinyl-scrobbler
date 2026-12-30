//! Web requests, through the system's own `NSURLSession`.
//!
//! Using macOS for this rather than a Rust client means the app ships no encryption of its
//! own, which is what lets it answer "no" to the App Store's export questions. It also
//! follows the Mac's proxy settings and certificates.

use std::time::Duration;

use futures::channel::oneshot;

pub const USER_AGENT: &str = concat!(
    "VinylScrobbler/",
    env!("CARGO_PKG_VERSION"),
    " +https://www.vinyl-scrobbler.app/"
);
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Clone, Debug)]
pub struct Request {
    pub url: String,
    /// A form to post. Without one the request is a plain read.
    pub form: Option<String>,
    pub headers: Vec<(&'static str, String)>,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            form: None,
            headers: Vec::new(),
        }
    }

    pub fn post(url: impl Into<String>, form: &[(&str, String)]) -> Self {
        Self {
            form: Some(query(form)),
            ..Self::get(url)
        }
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// The request never got an answer: no network, or nobody there. In the system's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreachable(pub String);

pub type Answer = Result<Response, Unreachable>;

/// Joins names and values as a web address or a form has them.
pub fn query(pairs: &[(&str, String)]) -> String {
    let encoded = pairs
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)));
    encoded.collect::<Vec<_>>().join("&")
}

fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte))
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

pub async fn send(request: Request) -> Answer {
    #[cfg(debug_assertions)]
    crate::demo::wait_for(&request).await;
    #[cfg(debug_assertions)]
    if let Some(answer) = crate::demo::answer(&request) {
        return answer;
    }
    match start(&request) {
        Some(answer) => answer
            .await
            .unwrap_or_else(|_| Err(Unreachable("The request was dropped".into()))),
        None => Err(Unreachable("That isn’t a web address".into())),
    }
}

/// Hands the request to macOS. The answer comes back on one of the session's own threads.
fn start(request: &Request) -> Option<oneshot::Receiver<Answer>> {
    use block2::RcBlock;
    use objc2_foundation::{
        NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL, NSURLResponse,
        NSURLSession,
    };

    let url = NSURL::URLWithString(&NSString::from_str(&request.url))?;
    let native = NSMutableURLRequest::requestWithURL(&url);
    native.setTimeoutInterval(PATIENCE.as_secs_f64());
    let set = |name: &str, value: &str| {
        native.setValue_forHTTPHeaderField(
            Some(&NSString::from_str(value)),
            &NSString::from_str(name),
        );
    };
    set("User-Agent", USER_AGENT);
    for (name, value) in &request.headers {
        set(name, value);
    }
    if let Some(form) = &request.form {
        native.setHTTPMethod(&NSString::from_str("POST"));
        native.setHTTPBody(Some(&NSData::with_bytes(form.as_bytes())));
        set(
            "Content-Type",
            "application/x-www-form-urlencoded; charset=utf-8",
        );
    }

    let (sender, receiver) = oneshot::channel();
    let sender = std::sync::Mutex::new(Some(sender));
    let done = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
            // SAFETY: the session passes each of these as a valid object or as null, and they
            // outlive this call.
            let (data, response, error) =
                unsafe { (data.as_ref(), response.as_ref(), error.as_ref()) };
            let answer = match response.and_then(|r| r.downcast_ref::<NSHTTPURLResponse>()) {
                Some(response) => Ok(Response {
                    status: u16::try_from(response.statusCode()).unwrap_or(0),
                    body: data.map(NSData::to_vec).unwrap_or_default(),
                }),
                None => Err(Unreachable(error.map_or_else(
                    || "No answer".into(),
                    |e| e.localizedDescription().to_string(),
                ))),
            };
            if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
                // Nobody is waiting any more if this fails, which is fine.
                let _ = sender.send(answer);
            }
        },
    );
    // SAFETY: the block may be called from any thread, and everything it holds may be sent.
    let task = unsafe {
        NSURLSession::sharedSession().dataTaskWithRequest_completionHandler(&native, &done)
    };
    task.resume();
    Some(receiver)
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn forms_are_encoded() {
        let form = query(&[
            ("artist", "Simon & Garfunkel".into()),
            ("track", "Señorita=1".into()),
        ]);
        assert_eq!(
            form,
            "artist=Simon%20%26%20Garfunkel&track=Se%C3%B1orita%3D1"
        );
    }

    /// The real thing, against a server in this test.
    #[test]
    fn a_form_goes_out_and_the_answer_comes_back() {
        let server = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = server.local_addr().expect("an address");
        let seen = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().expect("a caller");
            let mut request = String::new();
            let mut buffer = [0; 4096];
            while !request.ends_with("name=value") {
                let read = stream.read(&mut buffer).expect("a request");
                assert!(read > 0, "the request stopped early: {request}");
                request.push_str(&String::from_utf8_lossy(&buffer[..read]));
            }
            stream
                .write_all(
                    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 2\r\nConnection: close\r\n\r\nno",
                )
                .expect("an answer");
            request
        });
        let request = Request::post(
            format!("http://{address}/2.0/"),
            &[("name", "value".into())],
        )
        .header("Authorization", "Discogs token=x");
        let answer = futures::executor::block_on(send(request)).expect("an answer");
        assert_eq!((answer.status, answer.body.as_slice()), (403, &b"no"[..]));
        let seen = seen.join().expect("the server");
        assert!(seen.starts_with("POST /2.0/ HTTP/1.1"), "{seen}");
        assert!(
            seen.contains(USER_AGENT) && seen.contains("Authorization: Discogs token=x"),
            "{seen}"
        );
    }

    #[test]
    fn nobody_there_is_said_plainly() {
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .expect("a port")
            .port();
        let answer =
            futures::executor::block_on(send(Request::get(format!("http://127.0.0.1:{port}/"))));
        assert!(matches!(answer, Err(Unreachable(reason)) if !reason.is_empty()));
    }
}
