//! Desktop-only transport. Access tokens live in the character picker,
//! never in the build, settings, clipboard, or error messages.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use ureq::Agent;
use url::Url;

const LOCAL_CONFIG: &str = "pob-oauth.local.json";

// LaunchServer.lua registers an IPv4 loopback listener, but spells the
// redirect "localhost" with no trailing slash in both OAuth requests.
#[derive(Clone, Copy)]
enum Callback {
    Registered,
    LocalPob,
}

impl Callback {
    fn redirect(self, port: u16) -> String {
        match self {
            Self::Registered => format!("http://127.0.0.1:{port}/callback"),
            Self::LocalPob => format!("http://localhost:{port}"),
        }
    }

    fn ports(self) -> std::ops::RangeInclusive<u16> {
        match self {
            Self::Registered => 19842..=19842,
            Self::LocalPob => 49082..=49084,
        }
    }

    fn bind(self) -> Result<(TcpListener, String), String> {
        let ports = self.ports();
        for port in ports.clone() {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
                return Ok((listener, self.redirect(port)));
            }
        }
        Err(format!(
            "Cannot start sign-in on localhost (ports {ports:?}). Close other sign-in windows and retry."
        ))
    }
}
const SCOPE: &str = "account:characters";
const TOKEN: &str = "https://www.pathofexile.com/oauth/token";
const CHARACTERS: &str = "https://api.pathofexile.com/character/poe2";

#[derive(Clone)]
pub struct Client {
    id: String,
    agent: Agent,
    callback: Callback,
}

pub struct Account {
    client: Client,
    token: String,
    pub characters: Vec<(String, String)>,
}

fn random_key() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

fn authorization(id: &str, state: &str, verifier: &str, redirect: &str) -> Url {
    let mut url = Url::parse("https://www.pathofexile.com/oauth/authorize").unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", id)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("state", state)
        .append_pair("redirect_uri", redirect)
        .append_pair(
            "code_challenge",
            &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)),
        )
        .append_pair("code_challenge_method", "S256");
    url
}

// Ignore unrelated local requests, including the browser's favicon request.
fn callback(line: &str, path: &str, expected: &str) -> Option<Result<String, String>> {
    let query = line
        .strip_prefix("GET ")?
        .strip_prefix(path)?
        .strip_prefix('?')?
        .split_once(" HTTP/1.")?
        .0;
    let mut code = None;
    let mut state = None;
    let mut denied = false;
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "code" if code.is_none() => code = Some(v.into_owned()),
            "state" if state.is_none() => state = Some(v.into_owned()),
            "code" | "state" => return None,
            "error" => denied = true,
            _ => (),
        }
    }
    if state.as_deref() != Some(expected) {
        return None;
    }
    if denied {
        return Some(Err("Path of Exile sign-in was declined.".into()));
    }
    Some(Ok(code.filter(|c| !c.is_empty())?))
}

// Drain the bounded request headers before closing the connection. A browser
// can send them after the request line, causing a reset if they go unread.
fn request_line(stream: &std::net::TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream.take(16 * 1024));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut header = Vec::new();
    loop {
        header.clear();
        if reader.read_until(b'\n', &mut header).ok()? == 0 {
            return None;
        }
        if header == b"\r\n" || header == b"\n" {
            return Some(line);
        }
    }
}

fn listen(
    listener: TcpListener,
    redirect: &str,
    state: &str,
    cancel: &Receiver<()>,
) -> Result<String, String> {
    let url = Url::parse(redirect).map_err(|_| "Invalid local redirect URI.")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Cannot start the local sign-in listener.")?;
    let end = Instant::now() + Duration::from_secs(180);
    while Instant::now() < end {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let timeout = Some(Duration::from_secs(2));
                if stream.set_read_timeout(timeout).is_err()
                    || stream.set_write_timeout(timeout).is_err()
                {
                    continue;
                }
                let Some(line) = request_line(&stream) else {
                    continue;
                };
                let result = callback(&line, url.path(), state);
                let (status, message) = if result.is_some() {
                    (
                        "200 OK",
                        "Return to the planner to check sign-in. You can close this tab.",
                    )
                } else {
                    (
                        "400 Bad Request",
                        "Invalid callback. Return to the original sign-in page.",
                    )
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{message}"
                );
                if let Some(value) = result {
                    return value;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(_) => return Err("Local sign-in listener failed.".into()),
        }
        if !matches!(
            cancel.recv_timeout(Duration::from_millis(75)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ) {
            return Err("Sign-in cancelled.".into());
        }
    }
    Err("Sign-in timed out. Try again.".into())
}

fn body(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<String, String> {
    let mut response = response
        .map_err(|_| "Could not reach Path of Exile. Check your connection and try again.")?;
    match response.status().as_u16() {
        200 => response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| "Invalid or oversized Path of Exile response.".into()),
        401 | 403 => Err("Character access denied or expired. Sign in again.".into()),
        404 => {
            Err("Character unavailable. Refresh your character list by signing in again.".into())
        }
        429 => {
            let delay = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            Err(format!(
                "Path of Exile rate limit reached. Try again {}.",
                delay.map_or("later".into(), |n| format!("in {n} seconds"))
            ))
        }
        status => Err(format!(
            "Path of Exile returned HTTP {status}. Check sign-in and app registration."
        )),
    }
}

impl Client {
    pub fn configured() -> Result<Option<Self>, String> {
        let id = std::env::var_os("POB_POE_CLIENT_ID");
        let contact = std::env::var_os("POB_POE_CONTACT");
        if id.is_some() || contact.is_some() {
            let (Some(id), Some(contact)) = (
                id.as_deref().and_then(|s| s.to_str()),
                contact.as_deref().and_then(|s| s.to_str()),
            ) else {
                return Err(
                    "Set both POB_POE_CLIENT_ID and POB_POE_CONTACT for registered sign-in.".into(),
                );
            };
            return Self::new(id, contact, Callback::Registered).map(Some);
        }
        let exe = std::env::current_exe().map_err(|_| "Cannot locate the desktop application.")?;
        let file = exe.with_file_name(LOCAL_CONFIG);
        let data = match std::fs::read(file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Could not read {LOCAL_CONFIG} • {e}")),
        };
        let config: serde_json::Value =
            serde_json::from_slice(&data).map_err(|_| format!("Invalid JSON in {LOCAL_CONFIG}"))?;
        Self::new(
            config["client_id"].as_str().unwrap_or_default(),
            config["contact"].as_str().unwrap_or_default(),
            Callback::LocalPob,
        )
        .map(Some)
    }

    pub fn local_testing(&self) -> bool {
        matches!(self.callback, Callback::LocalPob)
    }

    fn new(id: &str, contact: &str, callback: Callback) -> Result<Self, String> {
        if [id, contact]
            .iter()
            .any(|v| v.trim().is_empty() || !v.is_ascii() || v.chars().any(char::is_control))
        {
            return Err("Invalid OAuth client ID or contact.".into());
        }
        let agent = Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(format!(
                "OAuth {id}/{} (contact: {contact}) pob2-rust",
                env!("CARGO_PKG_VERSION")
            ))
            .build()
            .into();
        Ok(Self {
            id: id.into(),
            agent,
            callback,
        })
    }

    pub fn login(self, cancel: Receiver<()>) -> Result<Account, String> {
        let (listener, redirect) = self.callback.bind()?;
        let verifier = random_key();
        let state = random_key();
        webbrowser::open(authorization(&self.id, &state, &verifier, &redirect).as_str())
            .map_err(|_| "Could not open the default browser.")?;
        let code = listen(listener, &redirect, &state, &cancel)?;
        self.exchange(TOKEN, CHARACTERS, &code, &verifier, &redirect)
    }

    fn exchange(
        self,
        token_url: &str,
        list_url: &str,
        code: &str,
        verifier: &str,
        redirect: &str,
    ) -> Result<Account, String> {
        let response = body(self.agent.post(token_url).send_form([
            ("client_id", self.id.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect),
            ("scope", SCOPE),
            ("code_verifier", verifier),
        ]))?;
        let data: serde_json::Value =
            serde_json::from_str(&response).map_err(|_| "Invalid sign-in response.")?;
        let token = data["access_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("No access token returned.")?
            .to_owned();
        let mut account = Account {
            client: self,
            token,
            characters: vec![],
        };
        let data: serde_json::Value =
            serde_json::from_str(&account.get(list_url)?).map_err(|_| "Invalid character list.")?;
        for c in data["characters"]
            .as_array()
            .ok_or("Missing character list.")?
        {
            let name = c["name"].as_str().ok_or("Invalid character name.")?;
            let class = c["class"].as_str().unwrap_or_default();
            let league = c["league"].as_str().unwrap_or_default();
            account.characters.push((
                name.into(),
                format!("{name}   ·   Level {} {class}   ·   {league}", c["level"]),
            ));
        }
        if account.characters.is_empty() {
            return Err("This account has no PoE 2 characters.".into());
        }
        Ok(account)
    }
}

impl Account {
    fn get(&self, url: &str) -> Result<String, String> {
        body(
            self.client
                .agent
                .get(url)
                .header("Authorization", format!("Bearer {}", self.token))
                .call(),
        )
    }
    pub fn download(self, index: usize) -> Result<pob_core::CharacterImport, String> {
        self.character(CHARACTERS, index)
    }
    fn character(&self, endpoint: &str, index: usize) -> Result<pob_core::CharacterImport, String> {
        let (name, _) = self.characters.get(index).ok_or("Select a character.")?;
        let mut url = Url::parse(endpoint).unwrap();
        url.path_segments_mut().unwrap().push(name);
        let result = pob_core::CharacterImport::parse(&self.get(url.as_str())?)?;
        if result.name != *name {
            return Err("The server returned a different character.".into());
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_login_binds_pkce_and_callback_to_this_request() {
        assert_eq!(Callback::Registered.ports(), 19842..=19842);
        let redirect = Callback::Registered.redirect(19842);
        assert_eq!(redirect, "http://127.0.0.1:19842/callback");
        let url = authorization(
            "planner",
            "nonce",
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
            &redirect,
        );
        let params = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(
            params["code_challenge"],
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["scope"], "account:characters");
        assert_eq!(params["redirect_uri"], redirect);
        for query in [
            "code=x",
            "state=alien&code=x",
            "state=nonce&state=y&code=x",
            "state=nonce&code=a&code=b",
        ] {
            assert!(
                callback(
                    &format!("GET /callback?{query} HTTP/1.1"),
                    "/callback",
                    "nonce"
                )
                .is_none()
            );
        }
        assert!(
            callback(
                "GET /callback?state=nonce&error=access_denied HTTP/1.1",
                "/callback",
                "nonce"
            )
            .unwrap()
            .is_err()
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (cancel, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || listen(listener, &redirect, "nonce", &rx));
        for (state, status) in [("wrong", "400"), ("nonce", "200")] {
            let mut browser = std::net::TcpStream::connect(address).unwrap();
            browser
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            write!(
                browser,
                "GET /callback?state={state}&code=a%2Bb HTTP/1.1\r\nHost: {address}\r\n\r\n"
            )
            .unwrap();
            let mut reply = String::new();
            browser.read_to_string(&mut reply).unwrap();
            assert!(reply.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(!reply.contains("a%2Bb"));
        }
        drop(cancel);
        assert_eq!(worker.join().unwrap().unwrap(), "a+b");
    }

    #[test]
    fn downloads_only_the_selected_character_without_exporting_credentials() {
        assert_eq!(Callback::LocalPob.ports(), 49082..=49084);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let redirect = Callback::LocalPob.redirect(address.port());
        assert_eq!(redirect, format!("http://localhost:{}", address.port()));
        let url = authorization("planner", "nonce", "verifier", &redirect);
        let expected = url
            .query_pairs()
            .find(|(key, _)| key == "redirect_uri")
            .unwrap()
            .1
            .into_owned();
        assert_eq!(expected, redirect);
        assert!(callback("GET /callback?state=nonce&code=x HTTP/1.1", "/", "nonce").is_none());
        let mut browser = std::net::TcpStream::connect(address).unwrap();
        write!(
            browser,
            "GET /?state=nonce&code=a%2Bb HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            address.port()
        )
        .unwrap();
        let (cancel, rx) = std::sync::mpsc::channel();
        // A rejected request must fail the test immediately instead of waiting for another.
        drop(cancel);
        let code = listen(listener, &redirect, "nonce", &rx).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", server.local_addr().unwrap());
        let fixture =
            include_str!("../../core/tests/fixtures/character.json").replace("RiverArrow", "Rivér");
        let worker = std::thread::spawn(move || {
            for (path, response) in [
                (
                    "POST /oauth/token ",
                    r#"{"access_token":"local-token","refresh_token":"unused-token"}"#,
                ),
                (
                    "GET /character/poe2 ",
                    r#"{"characters":[{"name":"Other"},{"name":"Rivér","class":"Ranger1","league":"Standard","level":71}]}"#,
                ),
                ("GET /character/poe2/Riv%C3%A9r ", fixture.as_str()),
            ] {
                let (mut socket, _) = server.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&socket);
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
                }
                assert!(headers.starts_with(path), "{headers}");
                let headers = headers.to_lowercase();
                assert!(headers.contains("user-agent: oauth planner/"));
                if path.starts_with("POST") {
                    let len = headers
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .unwrap()
                        .parse()
                        .unwrap();
                    let mut buf = vec![0; len];
                    reader.read_exact(&mut buf).unwrap();
                    let p = url::form_urlencoded::parse(&buf)
                        .collect::<std::collections::HashMap<_, _>>();
                    assert_eq!(p["code"], "a+b");
                    assert_eq!(p["code_verifier"], "verifier");
                    assert_eq!(p["redirect_uri"], expected);
                    assert_eq!(p["scope"], SCOPE);
                    assert!(!p.contains_key("client_secret"));
                } else {
                    assert!(headers.contains("authorization: bearer local-token"));
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                )
                .unwrap();
            }
        });
        let client = Client::new("planner", "test@example.invalid", Callback::LocalPob).unwrap();
        let endpoint = format!("{root}/character/poe2");
        let account = client
            .exchange(
                &format!("{root}/oauth/token"),
                &endpoint,
                &code,
                "verifier",
                &redirect,
            )
            .unwrap();
        assert_eq!(account.characters.len(), 2);
        let result = account.character(&endpoint, 1).unwrap();
        worker.join().unwrap();
        assert_eq!(result.name, "Rivér");
        assert!(!result.build.xml().contains("-token"));
    }
}
