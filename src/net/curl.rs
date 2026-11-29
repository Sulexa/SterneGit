use std::{
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use futures::{
    FutureExt as _,
    future::{BoxFuture, Either, select},
};
use url::Url;

use super::{
    proxy::Proxies,
    request::{ApiResponse, Method, NetError},
    services::Cancel,
};

const NO_CURL: &str = "Install curl to use accounts";
const CURL_VANISHED: &str = "curl stopped without answering";
const WORKER_NAME: &str = "curl";
const ONLY_TEXT_BODIES: &str = "Only text can be sent to a server";
const CONNECT_TIMEOUT_SECONDS: u64 = 15;
const LARGEST_BODY_BYTES: usize = 32 * 1024 * 1024;
const END_OF_HEADERS: &[u8] = b"\r\n\r\n";
const NO_REVOCATION_CHECK: &str = "ssl-no-revoke";
const FETCH_REDIRECTS: usize = 5;
const TAKE_THE_URL_LITERALLY: &str = "globoff";
const BODY_NEVER_READ_FROM_A_FILE: &str = "data-raw";
const SLOWEST_FETCH_BYTES_PER_SECOND: u64 = 1024;
const SLOW_FETCH_GIVEN_UP_AFTER_SECONDS: u64 = 60;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outgoing {
    pub(crate) method: Method,
    pub(crate) url: Url,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Option<Vec<u8>>,
    pub(crate) timeout: Duration,
}

pub(crate) trait Transport: Send + Sync + 'static {
    fn exchange(
        &self,
        outgoing: Outgoing,
        cancel: Cancel,
    ) -> BoxFuture<'static, Result<ApiResponse, NetError>>;
}

pub(crate) struct Curl {
    program: PathBuf,
    proxies: Arc<Proxies>,
}

impl Curl {
    pub(crate) fn system() -> Self {
        Self {
            program: system_curl(),
            proxies: Arc::new(Proxies::from_git_config()),
        }
    }

    pub(crate) fn always_checking_certificates() -> Self {
        Self {
            program: system_curl(),
            proxies: Arc::new(Proxies::always_checking_certificates()),
        }
    }

    #[cfg(test)]
    pub(crate) fn ignoring_git_config() -> Self {
        Self {
            program: system_curl(),
            proxies: Arc::new(Proxies::none()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fetch {
    pub(crate) url: Url,
    pub(crate) into: PathBuf,
    pub(crate) largest_bytes: u64,
    pub(crate) headers: Vec<(String, String)>,
}

impl Curl {
    pub(crate) fn fetch(&self, fetch: Fetch, cancel: Cancel) -> BoxFuture<'static, Result<(), NetError>> {
        let url = fetch.url.clone();
        self.run(url, cancel, move |proxy| Ok(fetch_config(&fetch, proxy)), |_| Ok(()))
    }

    fn run<T: Send + 'static>(
        &self,
        url: Url,
        cancel: Cancel,
        config: impl FnOnce(&[String]) -> Result<String, NetError> + Send + 'static,
        answer: impl FnOnce(Vec<u8>) -> Result<T, NetError> + Send + 'static,
    ) -> BoxFuture<'static, Result<T, NetError>> {
        let program = self.program.clone();
        let proxies = self.proxies.clone();
        let process = Arc::new(Mutex::new(CurlProcess::default()));
        let (sender, answered) = smol::channel::bounded(1);
        let worker = Arc::clone(&process);
        let spawned = thread::Builder::new().name(WORKER_NAME.to_owned()).spawn(move || {
            let proxy = proxies.curl_options(&url);
            let result = config(&proxy)
                .and_then(|config| run_curl(&program, &config, &worker))
                .and_then(answer);
            let _ = sender.send_blocking(result);
        });
        async move {
            let _stop = StopOnDrop(process);
            spawned.map_err(|error| NetError::NoTransport(error.to_string()))?;
            match select(Box::pin(answered.recv()), Box::pin(cancel.cancelled())).await {
                Either::Left((Ok(result), _)) => result,
                Either::Left((Err(_), _)) => Err(NetError::Unreachable(CURL_VANISHED.to_owned())),
                Either::Right(_) => Err(NetError::Cancelled),
            }
        }
        .boxed()
    }
}

impl Transport for Curl {
    fn exchange(
        &self,
        outgoing: Outgoing,
        cancel: Cancel,
    ) -> BoxFuture<'static, Result<ApiResponse, NetError>> {
        let url = outgoing.url.clone();
        self.run(
            url,
            cancel,
            move |proxy| config_for(&outgoing, proxy),
            |printed| parse_response(&printed),
        )
    }
}

#[derive(Default)]
struct CurlProcess {
    stopped: bool,
    child: Option<Child>,
}

struct StopOnDrop(Arc<Mutex<CurlProcess>>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let mut process = lock(&self.0);
        process.stopped = true;
        if let Some(child) = &mut process.child {
            let _ = child.kill();
        }
    }
}

fn lock(process: &Mutex<CurlProcess>) -> MutexGuard<'_, CurlProcess> {
    process.lock().unwrap_or_else(PoisonError::into_inner)
}

fn config_for(outgoing: &Outgoing, proxy: &[String]) -> Result<String, NetError> {
    let mut lines = vec![
        format!("url = {}", quoted(outgoing.url.as_str())),
        TAKE_THE_URL_LITERALLY.to_owned(),
        "silent".to_owned(),
        "show-error".to_owned(),
        "include".to_owned(),
        "suppress-connect-headers".to_owned(),
        format!("proto = {}", quoted(&format!("={}", outgoing.url.scheme()))),
        format!("max-time = {}", outgoing.timeout.as_secs().max(1)),
        format!("connect-timeout = {CONNECT_TIMEOUT_SECONDS}"),
        format!("max-filesize = {LARGEST_BODY_BYTES}"),
        format!("header = {}", quoted("Expect:")),
    ];
    match outgoing.method {
        Method::Get => {}
        Method::Head => lines.push("head".to_owned()),
        other => lines.push(format!("request = {}", quoted(other.name()))),
    }
    for (name, value) in &outgoing.headers {
        lines.push(format!("header = {}", quoted(&format!("{name}: {value}"))));
    }
    if let Some(body) = &outgoing.body {
        let text = std::str::from_utf8(body)
            .ok()
            .filter(|text| !text.contains('\0'))
            .ok_or_else(|| NetError::NoTransport(ONLY_TEXT_BODIES.to_owned()))?;
        lines.push(format!("{BODY_NEVER_READ_FROM_A_FILE} = {}", quoted(text)));
    }
    Ok(finished(lines, proxy))
}

fn fetch_config(fetch: &Fetch, proxy: &[String]) -> String {
    let only_this_scheme = quoted(&format!("={}", fetch.url.scheme()));
    let mut lines = vec![
        format!("url = {}", quoted(fetch.url.as_str())),
        format!("output = {}", quoted(&fetch.into.to_string_lossy())),
        TAKE_THE_URL_LITERALLY.to_owned(),
        "silent".to_owned(),
        "show-error".to_owned(),
        "fail".to_owned(),
        "location".to_owned(),
        format!("max-redirs = {FETCH_REDIRECTS}"),
        format!("proto = {only_this_scheme}"),
        format!("proto-redir = {only_this_scheme}"),
        format!("max-filesize = {}", fetch.largest_bytes),
        format!("connect-timeout = {CONNECT_TIMEOUT_SECONDS}"),
        format!("speed-limit = {SLOWEST_FETCH_BYTES_PER_SECOND}"),
        format!("speed-time = {SLOW_FETCH_GIVEN_UP_AFTER_SECONDS}"),
    ];
    for (name, value) in &fetch.headers {
        lines.push(format!("header = {}", quoted(&format!("{name}: {value}"))));
    }
    finished(lines, proxy)
}

fn finished(mut lines: Vec<String>, proxy: &[String]) -> String {
    if cfg!(windows) && !proxy.iter().any(|option| option == NO_REVOCATION_CHECK) {
        lines.push("ssl-revoke-best-effort".to_owned());
    }
    lines.extend(proxy.iter().cloned());
    let mut config = lines.join("\n");
    config.push('\n');
    config
}

pub(super) fn quoted(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '\\' => quoted.push_str(r"\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str(r"\n"),
            '\r' => quoted.push_str(r"\r"),
            '\t' => quoted.push_str(r"\t"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

fn run_curl(program: &Path, config: &str, process: &Mutex<CurlProcess>) -> Result<Vec<u8>, NetError> {
    let no_curl = || NetError::NoTransport(NO_CURL.to_owned());
    let mut command = Command::new(program);
    command
        .args(["-q", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    detach(&mut command);
    let (mut stdin, mut stdout, mut stderr) = {
        let mut process = lock(process);
        if process.stopped {
            return Err(NetError::Cancelled);
        }
        let mut child = command.spawn().map_err(|_| no_curl())?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        process.child = Some(child);
        match pipes {
            (Some(stdin), Some(stdout), Some(stderr)) => (stdin, stdout, stderr),
            _ => return Err(no_curl()),
        }
    };
    let complaints = thread::spawn(move || {
        let mut complaints = Vec::new();
        let _ = stderr.read_to_end(&mut complaints);
        complaints
    });
    let written = stdin.write_all(config.as_bytes());
    drop(stdin);
    let mut printed = Vec::new();
    let read = stdout.read_to_end(&mut printed);
    let complaints = complaints.join().unwrap_or_default();
    let exit = lock(process).child.as_mut().map(Child::wait);
    match exit.and_then(Result::ok).and_then(|status| status.code()) {
        Some(0) => {
            written
                .and(read)
                .map_err(|error| NetError::Unreachable(error.to_string()))?;
            Ok(printed)
        }
        Some(code) if !lock(process).stopped => Err(failure(code, &complaints)),
        _ => Err(NetError::Cancelled),
    }
}

fn parse_response(printed: &[u8]) -> Result<ApiResponse, NetError> {
    let unreadable = || NetError::Unreachable("curl's answer couldn't be read".to_owned());
    let mut rest = printed;
    loop {
        let end = find(rest, END_OF_HEADERS).ok_or_else(unreadable)?;
        let head = String::from_utf8_lossy(&rest[..end]);
        let body = &rest[end + END_OF_HEADERS.len()..];
        let mut lines = head.split("\r\n");
        let status = lines.next().and_then(status_of).ok_or_else(unreadable)?;
        if (100..200).contains(&status) {
            rest = body;
            continue;
        }
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect();
        return Ok(ApiResponse {
            status,
            headers,
            body: body.to_vec(),
        });
    }
}

fn status_of(line: &str) -> Option<u16> {
    let mut words = line.split_whitespace();
    words.next().filter(|version| version.starts_with("HTTP/"))?;
    words.next()?.parse().ok()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn failure(code: i32, stderr: &[u8]) -> NetError {
    let message = String::from_utf8_lossy(stderr).trim().to_owned();
    match code {
        28 => NetError::Timeout,
        5 | 97 => NetError::Proxy(message),
        35 | 51 | 53 | 54 | 58 | 59 | 60 | 64 | 66 | 77 | 80 | 82 | 83 | 90 | 91 => {
            NetError::Tls(message)
        }
        63 => NetError::TooLarge,
        _ => NetError::Unreachable(message),
    }
}

#[cfg(windows)]
fn system_curl() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join(r"System32\curl.exe")
}

#[cfg(target_os = "macos")]
fn system_curl() -> PathBuf {
    PathBuf::from("/usr/bin/curl")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_curl() -> PathBuf {
    PathBuf::from("curl")
}

#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(DETACHED_PROCESS);
}

#[cfg(not(windows))]
fn detach(_: &mut Command) {}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use url::Url;

    use super::{Curl, Outgoing, Transport as _, config_for, failure, parse_response, quoted};
    use crate::{
        net::{
            request::{Method, NetError},
            services::cancel_pair,
        },
        test_server::{Reply, TestServer},
    };

    fn outgoing(method: Method, url: &str) -> Outgoing {
        Outgoing {
            method,
            url: Url::parse(url).unwrap(),
            headers: Vec::new(),
            body: None,
            timeout: Duration::from_secs(10),
        }
    }

    #[test]
    fn config_values_escape_what_curl_would_otherwise_misread() {
        assert_eq!(quoted("a\"b\\c\nd\te"), r#""a\"b\\c\nd\te""#);
    }

    #[test]
    fn the_request_and_its_headers_go_into_the_config_never_the_command_line() {
        let mut request = outgoing(Method::Post, "https://api.github.com/user/repos");
        request.headers.push(("Authorization".into(), "Bearer gho_secret".into()));
        request.body = Some(br#"{"name":"a \"quoted\" name"}"#.to_vec());
        let config = config_for(&request, &[]).unwrap();
        assert!(config.contains("url = \"https://api.github.com/user/repos\"\n"));
        assert!(config.contains("proto = \"=https\"\n"));
        assert!(config.contains("request = \"POST\"\n"));
        assert!(config.contains("header = \"Authorization: Bearer gho_secret\"\n"));
        assert!(config.contains(r#"data-raw = "{\"name\":\"a \\\"quoted\\\" name\"}""#));
    }

    #[test]
    fn a_body_or_url_that_looks_like_a_curl_instruction_is_sent_as_it_is() {
        let mut request = outgoing(Method::Post, "https://api.github.com/x?page=[1-9]&name={a,b}");
        request.body = Some(b"@C:/Users/me/.ssh/id_ed25519".to_vec());
        let config = config_for(&request, &[]).unwrap();
        assert!(config.contains("\ngloboff\n"));
        assert!(config.contains("data-raw = \"@C:/Users/me/.ssh/id_ed25519\"\n"));
        assert!(!config.contains("data-binary"));
    }

    #[test]
    fn each_method_is_named_the_way_curl_expects() {
        let named = |method| config_for(&outgoing(method, "https://api.github.com/x"), &[]).unwrap();
        assert!(!named(Method::Get).contains("request ="));
        assert!(named(Method::Head).contains("\nhead\n"));
        for (method, name) in [
            (Method::Put, "PUT"),
            (Method::Patch, "PATCH"),
            (Method::Delete, "DELETE"),
        ] {
            assert!(named(method).contains(&format!("request = \"{name}\"\n")), "{name}");
        }
    }

    #[test]
    fn a_body_curl_cannot_carry_is_refused() {
        let mut request = outgoing(Method::Post, "https://api.github.com/x");
        request.body = Some(vec![0xff, 0x00]);
        assert!(matches!(config_for(&request, &[]), Err(NetError::NoTransport(_))));
    }

    #[test]
    fn informational_answers_are_skipped_and_headers_and_body_kept() {
        let printed = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/2 201 \r\nlocation: /x\r\nlink: <a>; rel=\"next\"\r\n\r\n{\"ok\":true}";
        let response = parse_response(printed).unwrap();
        assert_eq!(response.status, 201);
        assert_eq!(response.header("Location"), Some("/x"));
        assert_eq!(response.header("link"), Some("<a>; rel=\"next\""));
        assert_eq!(response.body, b"{\"ok\":true}");
    }

    #[test]
    fn curls_exit_codes_say_what_went_wrong() {
        assert_eq!(failure(28, b""), NetError::Timeout);
        assert_eq!(failure(63, b""), NetError::TooLarge);
        assert!(matches!(failure(60, b"bad certificate"), NetError::Tls(message) if message == "bad certificate"));
        assert!(matches!(failure(7, b""), NetError::Unreachable(_)));
        assert!(matches!(failure(97, b""), NetError::Proxy(_)));
    }

    #[test]
    fn curl_sends_the_method_headers_and_exact_body_and_reads_the_answer() {
        let server = TestServer::start(|_| {
            Reply::status(201)
                .header("X-Answer", "made")
                .body("{\"id\":7}")
        });
        let body = "{\"title\":\"quotes \\\" backslash \\\\ tab\\t é ✓ #hash\"}\n";
        let mut request = outgoing(Method::Post, &server.url("/repos/a/b/pulls"));
        request.headers.push(("Accept".into(), "application/json".into()));
        request.body = Some(body.as_bytes().to_vec());
        let (_keep, cancel) = cancel_pair();
        let response = smol::block_on(Curl::ignoring_git_config().exchange(request, cancel)).unwrap();
        let seen = server.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].target, "/repos/a/b/pulls");
        assert_eq!(seen[0].header("accept"), Some("application/json"));
        assert_eq!(seen[0].header("expect"), None);
        assert_eq!(seen[0].body, body.as_bytes());
        assert_eq!(response.status, 201);
        assert_eq!(response.header("x-answer"), Some("made"));
        assert_eq!(response.body, b"{\"id\":7}");
    }

    #[test]
    fn curl_hands_redirects_back_instead_of_following_them() {
        let server = TestServer::start(|_| Reply::status(302).header("Location", "/elsewhere"));
        let (_keep, cancel) = cancel_pair();
        let response = smol::block_on(
            Curl::ignoring_git_config().exchange(outgoing(Method::Get, &server.url("/here")), cancel),
        )
        .unwrap();
        assert_eq!(response.status, 302);
        assert_eq!(server.seen().len(), 1);
    }

    #[test]
    fn a_server_slower_than_the_timeout_is_a_timeout() {
        let server = TestServer::start(|_| Reply::status(200).after(Duration::from_secs(4)));
        let mut request = outgoing(Method::Get, &server.url("/slow"));
        request.timeout = Duration::from_secs(1);
        let (_keep, cancel) = cancel_pair();
        let result = smol::block_on(Curl::ignoring_git_config().exchange(request, cancel));
        assert_eq!(result, Err(NetError::Timeout));
    }

    #[test]
    fn dropping_the_cancel_handle_stops_the_request_at_once() {
        let server = TestServer::start(|_| Reply::status(200).after(Duration::from_secs(8)));
        let (keep, cancel) = cancel_pair();
        let started = Instant::now();
        let request = Curl::ignoring_git_config().exchange(outgoing(Method::Get, &server.url("/slow")), cancel);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(keep);
        });
        assert_eq!(smol::block_on(request), Err(NetError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
