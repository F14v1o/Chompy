//! Watching together: up to five people, connected directly and encrypted.
//!
//! Whoever starts a session gets a code. The key of their connection is derived
//! from it, so the code is all others need to find and trust them. Everyone
//! talks to the host, who keeps the list of people and passes messages on.
//! One person, at first the host, leads: they choose the video, and the players
//! of the others follow theirs.

use std::{
    collections::HashMap,
    io::{self, SeekFrom},
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{prelude::BASE64_STANDARD, Engine};
use iroh::{
    endpoint::{
        presets, Builder, Connection, ConnectionError, IdleTimeout, QuicTransportConfig,
        RecvStream, SendStream, VarInt,
    },
    Endpoint, EndpointAddr, EndpointId, SecretKey,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    time::timeout,
};

use crate::{link, music};

const PROTOCOL: &[u8] = b"chompy/together/2";
pub const MAX_PEOPLE: usize = 5;
/// Letters and digits that are not mistaken for one another.
const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const CODE_LENGTH: usize = 9;
const MAX_FRAME: usize = 512 * 1024;
const MAX_NAME: usize = 24;
const MAX_PICTURE: usize = 48 * 1024;
const JPEG: &str = "data:image/jpeg;base64,";
const PATIENCE: Duration = Duration::from_secs(20);
/// How long a lost connection is tried again.
const RECONNECT_FOR: Duration = Duration::from_secs(45);

const ENDED: u32 = 1;
const FULL: u32 = 2;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Profile {
    pub name: String,
    pub picture: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Member {
    pub id: u8,
    #[serde(flatten)]
    pub profile: Profile,
}

/// The shared video. Everyone loads it from where it was published. Only own
/// videos, which have no ID, come from their owner's computer.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    /// Differs each time a video is shared, even for the same one.
    #[serde(default)]
    pub key: String,
    /// Who shared it.
    #[serde(default)]
    pub owner: u8,
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    pub channel_id: Option<String>,
    #[serde(default)]
    pub live: bool,
    /// Whether everyone only listens, in ChompyMusic.
    #[serde(default)]
    pub music: bool,
    #[serde(default)]
    pub cover: Option<String>,
}

/// Where the player of the leader is.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Position {
    pub key: String,
    pub seconds: f64,
    pub paused: bool,
    pub speed: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Room {
    pub members: Vec<Member>,
    pub leader: u8,
    /// Members who want to lead.
    pub requests: Vec<u8>,
    pub media: Option<Media>,
}

/// What members can do. Guests send it to the host.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Asks to lead, or takes the question back.
    Ask {
        wanted: bool,
    },
    Answer {
        member: u8,
        accept: bool,
    },
    Share {
        media: Option<Media>,
    },
    Position(Position),
}

#[derive(Debug, Deserialize, Serialize)]
enum ToGuest {
    Room { you: u8, room: Room },
    Position(Position),
}

/// Asks for a part of an own video.
#[derive(Debug, Deserialize, Serialize)]
struct Read {
    key: String,
    start: u64,
}

/// What a session reports to the app.
#[derive(Debug)]
pub enum Update {
    Room {
        you: u8,
        room: Room,
    },
    Position(Position),
    Reconnecting,
    /// Without a message if this side ended it.
    Ended(Option<String>),
}

impl Room {
    fn new(host: Profile) -> Self {
        let mut room = Self::default();
        room.add(host);
        room
    }

    /// Returns the id of the new member, unless the room is full.
    fn add(&mut self, profile: Profile) -> Option<u8> {
        if self.members.len() >= MAX_PEOPLE {
            return None;
        }
        let id = (0..=u8::MAX).find(|id| self.members.iter().all(|m| m.id != *id))?;
        let profile = profile.cleaned();
        self.members.push(Member { id, profile });
        Some(id)
    }

    /// The host leads again if the leader is gone.
    fn remove(&mut self, id: u8) {
        self.members.retain(|member| member.id != id);
        self.requests.retain(|member| *member != id);
        if self.leader == id {
            self.leader = 0;
        }
        // An own video cannot go on without its owner.
        let gone = |media: &Media| media.id.is_empty() && media.owner == id;
        if self.media.as_ref().is_some_and(gone) {
            self.media = None;
        }
    }

    /// Returns whether anything changed. Members cannot do what only the leader may.
    fn act(&mut self, member: u8, action: Action) -> bool {
        let leads = member == self.leader;
        match action {
            Action::Ask { wanted } if !leads => {
                let before = self.requests.len();
                self.requests.retain(|id| *id != member);
                if wanted {
                    self.requests.push(member);
                }
                before != self.requests.len()
            }
            Action::Answer { member, accept } if leads && self.requests.contains(&member) => {
                self.requests.retain(|id| *id != member);
                if accept {
                    self.leader = member;
                }
                true
            }
            Action::Share { media } if leads => {
                self.media = media.and_then(|media| {
                    let owner = member;
                    Media { owner, ..media }.cleaned()
                });
                true
            }
            _ => false,
        }
    }

    /// The room is only as trustworthy as the host, so guests check it too.
    fn cleaned(mut self) -> Self {
        self.members.truncate(MAX_PEOPLE);
        for member in &mut self.members {
            member.profile = std::mem::take(&mut member.profile).cleaned();
        }
        self.media = self.media.and_then(Media::cleaned);
        self
    }
}

impl Profile {
    /// Names are plain text. Pictures must be small JPEG files that are part of
    /// the message, so showing them never contacts another server.
    fn cleaned(self) -> Self {
        let name = clean_text(&self.name, MAX_NAME);
        let is_jpeg = |picture: &String| {
            picture.len() <= MAX_PICTURE
                && picture
                    .strip_prefix(JPEG)
                    .and_then(|data| BASE64_STANDARD.decode(data).ok())
                    .is_some_and(|data| data.starts_with(&[0xff, 0xd8, 0xff]))
        };
        Self {
            name: if name.is_empty() {
                "Guest".into()
            } else {
                name
            },
            picture: self.picture.filter(is_jpeg),
        }
    }
}

impl Media {
    fn cleaned(self) -> Option<Self> {
        let known = self.id.is_empty() || link::is_video_id(&self.id);
        let safe_key = self.key.len() == 32 && self.key.bytes().all(|b| b.is_ascii_hexdigit());
        (known && safe_key).then(|| Self {
            title: clean_text(&self.title, 200),
            channel: self.channel.map(|name| clean_text(&name, 100)),
            channel_id: self.channel_id.filter(|id| link::is_channel_id(id)),
            cover: self.cover.as_deref().and_then(music::cover),
            ..self
        })
    }
}

fn clean_text(text: &str, max: usize) -> String {
    // Some invisible characters reverse or hide the text around them.
    let invisible = |c: &char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let text: String = text.chars().filter(|c| !invisible(c)).take(max).collect();
    text.trim().to_owned()
}

pub fn new_code() -> String {
    // Leaves out the last few values, which would make some letters more likely.
    let limit = (256 / ALPHABET.len() * ALPHABET.len()) as u8;
    let random = std::iter::repeat_with(|| SecretKey::generate().to_bytes()).flatten();
    let letters = random.filter(|byte| *byte < limit);
    letters
        .map(|byte| char::from(ALPHABET[byte as usize % ALPHABET.len()]))
        .take(CODE_LENGTH)
        .collect()
}

/// Accepts lower case, spaces and dashes.
pub fn read_code(input: &str) -> Option<String> {
    let code: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let valid = code.len() == CODE_LENGTH && code.bytes().all(|b| ALPHABET.contains(&b));
    valid.then_some(code)
}

pub fn new_key() -> String {
    let bytes = SecretKey::generate().to_bytes();
    bytes[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Everything that follows from a code.
struct Secrets {
    /// The key of the host. Guests recognise the host by its public half.
    host: SecretKey,
    /// Shows the host that a guest knows the code. The public half of the key
    /// is not enough for that, because it is visible while connecting.
    proof: Proof,
}

type Proof = [u8; 32];

/// Takes the same time wherever the first difference is.
fn is_same(a: &Proof, b: &Proof) -> bool {
    a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// The first message of a guest.
#[derive(Deserialize, Serialize)]
struct Hello {
    proof: Proof,
    profile: Profile,
}

/// The public half of this key can be seen by others. Deriving it is slow on
/// purpose, so that nobody can find the code by trying all of them.
fn secrets_from_code(code: &str) -> Secrets {
    let params = Params::new(64 * 1024, 3, 1, Some(64)).expect("valid parameters");
    let mut bytes = [0; 64];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(code.as_bytes(), PROTOCOL, &mut bytes)
        .expect("valid lengths");
    let (key, proof) = bytes.split_at(32);
    Secrets {
        host: SecretKey::from_bytes(key.try_into().expect("32 bytes")),
        proof: proof.try_into().expect("32 bytes"),
    }
}

async fn secrets(code: &str) -> Secrets {
    let code = code.to_owned();
    tokio::task::spawn_blocking(move || secrets_from_code(&code))
        .await
        .expect("deriving a key does not fail")
}

fn endpoint() -> Builder {
    let idle = IdleTimeout::from(VarInt::from_u32(15_000));
    let transport = QuicTransportConfig::builder().max_idle_timeout(Some(idle));
    Endpoint::builder(presets::N0).transport_config(transport.build())
}

async fn send<T: Serialize>(stream: &mut SendStream, message: &T) -> io::Result<()> {
    let message = serde_json::to_vec(message)?;
    stream
        .write_all(&(message.len() as u32).to_be_bytes())
        .await?;
    Ok(stream.write_all(&message).await?)
}

async fn receive<T: DeserializeOwned>(stream: &mut RecvStream) -> io::Result<T> {
    let mut length = [0; 4];
    AsyncReadExt::read_exact(stream, &mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut message = vec![0; length];
    AsyncReadExt::read_exact(stream, &mut message).await?;
    Ok(serde_json::from_slice(&message)?)
}

/// How long a message takes in one direction, roughly.
fn delay(connection: &Connection) -> f64 {
    let paths = connection.paths();
    let path = paths.iter().find(|path| path.is_selected());
    path.map_or(0.0, |path| path.rtt().as_secs_f64() / 2.0)
}

fn delayed(mut position: Position, connection: &Connection) -> Position {
    if !position.paused {
        position.seconds += delay(connection) * position.speed;
    }
    position
}

/// Own videos of this session: the file on this computer, and whom to ask for others.
#[derive(Default)]
pub struct Files(Mutex<FilesInner>);

#[derive(Default)]
struct FilesInner {
    own: Option<(String, PathBuf)>,
    source: Option<Connection>,
}

type Reader = Pin<Box<dyn AsyncRead + Send>>;

impl Files {
    pub fn share(&self, file: Option<(String, PathBuf)>) {
        self.0.lock().unwrap().own = file;
    }

    fn set_source(&self, source: Option<Connection>) {
        self.0.lock().unwrap().source = source;
    }

    /// Opens the own video that is being shared, and nothing else.
    async fn open_own(&self, read: &Read) -> io::Result<(u64, Reader)> {
        let own = self.0.lock().unwrap().own.clone();
        let Some((_, path)) = own.filter(|(key, _)| *key == read.key) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        let mut file = tokio::fs::File::open(path).await?;
        let size = file.metadata().await?.len();
        file.seek(SeekFrom::Start(read.start.min(size))).await?;
        Ok((size, Box::pin(file)))
    }

    async fn open(&self, read: &Read) -> io::Result<(u64, Reader)> {
        if let Ok(own) = self.open_own(read).await {
            return Ok(own);
        }
        let source = self.0.lock().unwrap().source.clone();
        let source = source.ok_or(io::ErrorKind::NotFound)?;
        let (mut request, mut answer) = source.open_bi().await?;
        send(&mut request, read).await?;
        let size = receive(&mut answer).await?;
        Ok((size, Box::pin(answer)))
    }

    /// Answers requests of the other side. Only the host passes them on.
    async fn serve(self: Arc<Self>, connection: Connection, passes_on: bool) {
        while let Ok((mut answer, mut request)) = connection.accept_bi().await {
            let files = self.clone();
            tokio::spawn(async move {
                let read: Read = timeout(PATIENCE, receive(&mut request)).await??;
                let (size, mut content) = if passes_on {
                    files.open(&read).await?
                } else {
                    files.open_own(&read).await?
                };
                send(&mut answer, &size).await?;
                tokio::io::copy(&mut content, &mut answer).await?;
                let _ = answer.finish();
                io::Result::Ok(())
            });
        }
    }

    /// The player only understands web addresses, so it gets one on this computer.
    async fn serve_player(self: Arc<Self>, listener: TcpListener) {
        while let Ok((stream, _)) = listener.accept().await {
            let files = self.clone();
            tokio::spawn(async move { files.answer_player(stream).await });
        }
    }

    async fn answer_player(&self, mut stream: TcpStream) -> io::Result<()> {
        let (input, mut output) = stream.split();
        // A request without a body ends with an empty line.
        let mut lines = BufReader::new(input.take(16 * 1024)).lines();
        let mut request = Vec::new();
        while let Some(line) = lines.next_line().await? {
            if line.is_empty() {
                break;
            }
            request.push(line);
        }
        let Some((key, start, end)) = read_request(&request) else {
            return output
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
                .await;
        };
        let Ok((size, content)) = self.open(&Read { key, start }).await else {
            return output
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                .await;
        };
        if start >= size {
            let head = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\n\
                 Content-Length: 0\r\n\r\n"
            );
            return output.write_all(head.as_bytes()).await;
        }
        let end = end.unwrap_or(u64::MAX).min(size - 1).max(start);
        let length = end - start + 1;
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\n\
             Accept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{size}\r\n\
             Content-Length: {length}\r\nConnection: close\r\n\r\n"
        );
        output.write_all(head.as_bytes()).await?;
        tokio::io::copy(&mut content.take(length), &mut output).await?;
        output.shutdown().await
    }
}

/// Key, start and end of "GET /key" with "Range: bytes=start-end".
fn read_request(lines: &[String]) -> Option<(String, u64, Option<u64>)> {
    let mut first = lines.first()?.split(' ');
    if first.next() != Some("GET") {
        return None;
    }
    let key = first.next()?.strip_prefix('/')?.to_owned();
    let range = lines.iter().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("range").then(|| value.trim())
    });
    let Some(range) = range else {
        return Some((key, 0, None));
    };
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    Some((key, start.parse().ok()?, end.parse().ok()))
}

/// A running session. It ends when this is dropped.
pub struct Session {
    actions: UnboundedSender<Action>,
    pub files: Arc<Files>,
    /// Port on this computer where the player finds videos of others.
    pub port: u16,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Session {
    pub fn act(&self, action: Action) {
        let _ = self.actions.send(action);
    }

    async fn start<F>(
        run: impl FnOnce(UnboundedReceiver<Action>, Arc<Files>) -> F,
    ) -> io::Result<Self>
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let files = Arc::new(Files::default());
        let (actions, receiver) = mpsc::unbounded_channel();
        let tasks = vec![
            tokio::spawn(files.clone().serve_player(listener)),
            tokio::spawn(run(receiver, files.clone())),
        ];
        Ok(Self {
            actions,
            files,
            port,
            tasks,
        })
    }

    pub async fn host(
        code: &str,
        profile: Profile,
        updates: UnboundedSender<Update>,
    ) -> Result<Self, String> {
        let Secrets { host, proof } = secrets(code).await;
        let endpoint = endpoint().secret_key(host);
        let endpoint = endpoint.alpns(vec![PROTOCOL.to_vec()]).bind().await;
        let endpoint = endpoint.map_err(no_connection)?;
        // Others can only find this computer once it is online.
        if timeout(PATIENCE, endpoint.online()).await.is_err() {
            endpoint.close().await;
            return Err("There is no connection to the internet.".into());
        }
        Self::host_on(endpoint, proof, profile, updates).await
    }

    async fn host_on(
        endpoint: Endpoint,
        proof: Proof,
        profile: Profile,
        updates: UnboundedSender<Update>,
    ) -> Result<Self, String> {
        Self::start(|actions, files| host(endpoint, proof, profile, actions, files, updates))
            .await
            .map_err(no_connection)
    }

    pub async fn join(
        code: &str,
        profile: Profile,
        updates: UnboundedSender<Update>,
    ) -> Result<Self, String> {
        let Secrets { host, proof } = secrets(code).await;
        let address = host.public().into();
        let endpoint = endpoint().bind().await.map_err(no_connection)?;
        Self::join_on(endpoint, address, proof, profile, updates).await
    }

    async fn join_on(
        endpoint: Endpoint,
        host: EndpointAddr,
        proof: Proof,
        profile: Profile,
        updates: UnboundedSender<Update>,
    ) -> Result<Self, String> {
        let Ok(connection) = connect(&endpoint, &host).await else {
            endpoint.close().await;
            return Err(
                "Nobody was found. Check the code, and whether the session is still open.".into(),
            );
        };
        Self::start(|actions, files| {
            let guest = Guest {
                endpoint,
                host,
                hello: Hello {
                    proof,
                    profile: profile.cleaned(),
                },
                files,
                updates,
            };
            guest.run(connection, actions)
        })
        .await
        .map_err(no_connection)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The session itself ends because nobody can send actions any more. It
        // then says goodbye to the others.
        self.tasks[0].abort();
    }
}

fn no_connection(error: impl std::fmt::Display) -> String {
    format!("The connection could not be prepared: {error}")
}

async fn connect(endpoint: &Endpoint, host: &EndpointAddr) -> Result<Connection, ()> {
    match timeout(PATIENCE, endpoint.connect(host.clone(), PROTOCOL)).await {
        Ok(Ok(connection)) => Ok(connection),
        _ => Err(()),
    }
}

enum FromGuest {
    Joined(Connection, SendStream, Profile),
    Action(Connection, Action),
    Left(Connection),
}

struct Guests {
    room: Room,
    connected: HashMap<u8, (Connection, UnboundedSender<Arc<ToGuest>>)>,
}

impl Guests {
    /// The member behind a connection, unless it was replaced or removed.
    fn member(&self, connection: &Connection) -> Option<u8> {
        let mut connected = self.connected.iter();
        let found = connected.find(|(_, (c, _))| c.stable_id() == connection.stable_id());
        found.map(|(id, _)| *id)
    }

    fn by_peer(&self, peer: EndpointId) -> Option<u8> {
        let mut connected = self.connected.iter();
        let found = connected.find(|(_, (c, _))| c.remote_id() == peer);
        found.map(|(id, _)| *id)
    }

    fn publish(&self, updates: &UnboundedSender<Update>, files: &Files) {
        // Whoever shares an own video is asked for its content.
        let owner = self.room.media.as_ref().map(|media| media.owner);
        let source = owner.and_then(|id| self.connected.get(&id));
        files.set_source(source.map(|(connection, _)| connection.clone()));
        for (id, (_, guest)) in &self.connected {
            let _ = guest.send(Arc::new(ToGuest::Room {
                you: *id,
                room: self.room.clone(),
            }));
        }
        let _ = updates.send(Update::Room {
            you: 0,
            room: self.room.clone(),
        });
    }

    fn move_to(&self, from: u8, position: &Position, updates: &UnboundedSender<Update>) {
        let media = self.room.media.as_ref();
        if from != self.room.leader || media.is_none_or(|media| media.key != position.key) {
            return;
        }
        let message = Arc::new(ToGuest::Position(position.clone()));
        for (id, (_, guest)) in &self.connected {
            if *id != from {
                let _ = guest.send(message.clone());
            }
        }
        if from != 0 {
            let _ = updates.send(Update::Position(position.clone()));
        }
    }
}

async fn host(
    endpoint: Endpoint,
    proof: Proof,
    profile: Profile,
    mut actions: UnboundedReceiver<Action>,
    files: Arc<Files>,
    updates: UnboundedSender<Update>,
) {
    let (events, mut from_guests) = mpsc::unbounded_channel();
    let accepting = tokio::spawn(accept(endpoint.clone(), proof, events));
    let mut guests = Guests {
        room: Room::new(profile),
        connected: HashMap::new(),
    };
    guests.publish(&updates, &files);
    loop {
        tokio::select! {
            action = actions.recv() => match action {
                None => break,
                Some(Action::Position(position)) => guests.move_to(0, &position, &updates),
                Some(action) => {
                    if guests.room.act(0, action) {
                        guests.publish(&updates, &files);
                    }
                }
            },
            Some(event) = from_guests.recv() => match event {
                FromGuest::Joined(connection, stream, profile) => {
                    // After a lost connection, people keep their place.
                    let known = guests.by_peer(connection.remote_id());
                    let Some(id) = known.or_else(|| guests.room.add(profile)) else {
                        connection.close(FULL.into(), b"full");
                        continue;
                    };
                    let (sender, messages) = mpsc::unbounded_channel();
                    tokio::spawn(write(stream, messages));
                    tokio::spawn(files.clone().serve(connection.clone(), true));
                    if let Some((old, _)) = guests.connected.insert(id, (connection, sender)) {
                        old.close(ENDED.into(), b"replaced");
                    }
                    guests.publish(&updates, &files);
                }
                FromGuest::Action(connection, action) => {
                    let Some(id) = guests.member(&connection) else { continue };
                    if let Action::Position(position) = action {
                        guests.move_to(id, &delayed(position, &connection), &updates);
                    } else if guests.room.act(id, action) {
                        guests.publish(&updates, &files);
                    }
                }
                FromGuest::Left(connection) => {
                    if let Some(id) = guests.member(&connection) {
                        guests.connected.remove(&id);
                        guests.room.remove(id);
                        guests.publish(&updates, &files);
                    }
                }
            },
        }
    }
    accepting.abort();
    for (connection, _) in guests.connected.values() {
        connection.close(ENDED.into(), b"ended");
    }
    endpoint.close().await;
    let _ = updates.send(Update::Ended(None));
}

async fn write(mut stream: SendStream, mut messages: UnboundedReceiver<Arc<ToGuest>>) {
    while let Some(message) = messages.recv().await {
        if send(&mut stream, &*message).await.is_err() {
            break;
        }
    }
}

async fn accept(endpoint: Endpoint, proof: Proof, events: UnboundedSender<FromGuest>) {
    while let Some(incoming) = endpoint.accept().await {
        let events = events.clone();
        tokio::spawn(async move {
            let connection = timeout(PATIENCE, incoming).await.ok()?.ok()?;
            let (stream, mut actions) =
                timeout(PATIENCE, connection.accept_bi()).await.ok()?.ok()?;
            let hello: Hello = timeout(PATIENCE, receive(&mut actions)).await.ok()?.ok()?;
            if !is_same(&hello.proof, &proof) {
                connection.close(ENDED.into(), b"wrong code");
                return None;
            }
            let joined = FromGuest::Joined(connection.clone(), stream, hello.profile);
            events.send(joined).ok()?;
            while let Ok(action) = receive(&mut actions).await {
                let action = FromGuest::Action(connection.clone(), action);
                events.send(action).ok()?;
            }
            // Unreadable messages end the connection as well.
            connection.close(ENDED.into(), b"done");
            events.send(FromGuest::Left(connection)).ok()
        });
    }
}

struct Guest {
    endpoint: Endpoint,
    host: EndpointAddr,
    hello: Hello,
    files: Arc<Files>,
    updates: UnboundedSender<Update>,
}

/// Why a connection to the host is over.
enum Over {
    Left,
    Lost,
    Refused(&'static str),
}

impl Guest {
    async fn run(self, mut connection: Connection, mut actions: UnboundedReceiver<Action>) {
        let message = loop {
            match self.follow(&connection, &mut actions).await {
                Over::Left => break None,
                Over::Refused(reason) => break Some(reason.to_owned()),
                Over::Lost => {}
            }
            let _ = self.updates.send(Update::Reconnecting);
            let lost = Instant::now();
            let reconnected = loop {
                tokio::select! {
                    result = connect(&self.endpoint, &self.host) => match result {
                        Ok(connection) => break Ok(connection),
                        Err(()) if lost.elapsed() > RECONNECT_FOR => {
                            break Err(Some("The connection was lost.".to_owned()));
                        }
                        Err(()) => tokio::time::sleep(Duration::from_secs(1)).await,
                    },
                    // Whatever was done meanwhile is outdated, but leaving is possible.
                    action = actions.recv() => if action.is_none() { break Err(None) },
                }
            };
            match reconnected {
                Ok(new) => connection = new,
                Err(message) => break message,
            }
        };
        self.files.set_source(None);
        connection.close(ENDED.into(), b"left");
        self.endpoint.close().await;
        let _ = self.updates.send(Update::Ended(message));
    }

    async fn follow(
        &self,
        connection: &Connection,
        actions: &mut UnboundedReceiver<Action>,
    ) -> Over {
        let Ok((mut to_host, mut from_host)) = connection.open_bi().await else {
            return over(connection).await;
        };
        if send(&mut to_host, &self.hello).await.is_err() {
            return over(connection).await;
        }
        self.files.set_source(Some(connection.clone()));
        let serving = tokio::spawn(self.files.clone().serve(connection.clone(), false));

        // Reading cannot be interrupted midway, so it happens in a task of its own.
        let (sender, mut messages) = mpsc::unbounded_channel();
        let reading = tokio::spawn(async move {
            while let Ok(message) = receive(&mut from_host).await {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        let result = loop {
            tokio::select! {
                message = messages.recv() => match message {
                    Some(ToGuest::Room { you, room }) => {
                        let room = room.cleaned();
                        let _ = self.updates.send(Update::Room { you, room });
                    }
                    Some(ToGuest::Position(position)) => {
                        let position = delayed(position, connection);
                        let _ = self.updates.send(Update::Position(position));
                    }
                    None => break over(connection).await,
                },
                action = actions.recv() => match action {
                    None => break Over::Left,
                    Some(action) => {
                        if send(&mut to_host, &action).await.is_err() {
                            break over(connection).await;
                        }
                    }
                },
            }
        };
        serving.abort();
        reading.abort();
        result
    }
}

async fn over(connection: &Connection) -> Over {
    let reason = timeout(Duration::from_secs(1), connection.closed()).await;
    let Ok(ConnectionError::ApplicationClosed(reason)) = reason else {
        connection.close(ENDED.into(), b"unusable");
        return Over::Lost;
    };
    if reason.error_code == FULL.into() {
        Over::Refused("This session is full. Up to five people can watch together.")
    } else {
        Over::Refused("The session was ended.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.into(),
            picture: None,
        }
    }

    fn own_video() -> Media {
        Media {
            key: new_key(),
            title: "Holiday".into(),
            ..Media::default()
        }
    }

    #[test]
    fn accepts_songs_without_foreign_pictures() {
        let song = |cover: &str| Media {
            music: true,
            cover: Some(cover.into()),
            ..own_video()
        };
        let known = "https://yt3.googleusercontent.com/abc";
        let cleaned = song(known).cleaned().unwrap();
        assert!(cleaned.music && cleaned.cover.as_deref() == Some(known));
        let foreign = song("https://example.com/abc").cleaned().unwrap();
        assert_eq!(foreign.cover, None);
        // Versions without music leave both out.
        let old = r#"{"id":"abc_DEF-123","title":"","channel":null,"channelId":null}"#;
        assert!(!serde_json::from_str::<Media>(old).unwrap().music);
    }

    #[test]
    fn reads_codes() {
        let code = new_code();
        assert_eq!(code.len(), 9);
        assert_eq!(read_code(&code).as_ref(), Some(&code));
        assert_eq!(read_code(" abc-def ghj\n").as_deref(), Some("ABCDEFGHJ"));
        assert_eq!(read_code("ABC-DEF-GH"), None);
        assert_eq!(read_code("ABC-DEF-GH0"), None);
    }

    #[test]
    fn hands_over_the_lead() {
        let mut room = Room::new(profile("Host"));
        let anna = room.add(profile("Anna")).unwrap();
        let ben = room.add(profile("Ben")).unwrap();
        let share = |media| Action::Share { media: Some(media) };
        assert!(!room.act(anna, share(own_video())));
        assert!(!room.act(
            0,
            Action::Answer {
                member: anna,
                accept: true
            }
        ));
        assert!(room.act(anna, Action::Ask { wanted: true }));
        assert!(!room.act(anna, Action::Ask { wanted: true }));
        assert!(!room.act(
            ben,
            Action::Answer {
                member: anna,
                accept: true
            }
        ));
        assert!(room.act(
            0,
            Action::Answer {
                member: anna,
                accept: true
            }
        ));
        assert_eq!((room.leader, room.requests.len()), (anna, 0));

        assert!(room.act(anna, share(own_video())));
        assert_eq!(room.media.as_ref().unwrap().owner, anna);
        room.remove(anna);
        assert_eq!((room.leader, room.media), (0, None));
    }

    #[test]
    fn limits_the_room() {
        let mut room = Room::new(profile("Host"));
        for _ in 1..MAX_PEOPLE {
            assert!(room.add(profile("Guest")).is_some());
        }
        assert!(room.add(profile("Guest")).is_none());
        room.remove(2);
        assert_eq!(room.add(profile("Guest")), Some(2));
    }

    #[test]
    fn distrusts_profiles() {
        let picture = |data: &[u8]| Some(format!("{JPEG}{}", BASE64_STANDARD.encode(data)));
        let cleaned = |name: &str, picture| {
            let name = name.into();
            Profile { name, picture }.cleaned()
        };
        assert_eq!(cleaned("\u{202e}Eve\n", None).name, "Eve");
        assert_eq!(cleaned(" ", None).name, "Guest");
        assert_eq!(cleaned(&"x".repeat(99), None).name.len(), MAX_NAME);
        assert!(cleaned("A", picture(b"\xff\xd8\xff\xe0")).picture.is_some());
        assert!(cleaned("A", picture(b"<svg>")).picture.is_none());
        assert!(cleaned("A", Some("https://example.com/a.jpg".into()))
            .picture
            .is_none());
        assert!(cleaned("A", picture(&[0xff; MAX_PICTURE]))
            .picture
            .is_none());
    }

    #[test]
    fn reads_requests_of_the_player() {
        let lines = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            read_request(&lines("GET /abc HTTP/1.1\nHost: x\nrange: bytes=5-")),
            Some(("abc".into(), 5, None))
        );
        assert_eq!(
            read_request(&lines("GET /abc HTTP/1.1\nRange: bytes=5-9")),
            Some(("abc".into(), 5, Some(9)))
        );
        assert_eq!(
            read_request(&lines("GET /abc HTTP/1.1")),
            Some(("abc".into(), 0, None))
        );
        assert_eq!(read_request(&lines("POST /abc HTTP/1.1")), None);
    }

    /// Waits for an update that fits, and drops the ones before.
    async fn until<T>(
        updates: &mut UnboundedReceiver<Update>,
        fits: impl Fn(&Update) -> Option<T>,
    ) -> T {
        let search = async {
            loop {
                let update = updates.recv().await.expect("the session goes on");
                if let Some(result) = fits(&update) {
                    return result;
                }
            }
        };
        timeout(Duration::from_secs(40), search)
            .await
            .expect("an update")
    }

    fn room_with(people: usize) -> impl Fn(&Update) -> Option<(u8, Room)> {
        move |update| match update {
            Update::Room { you, room } if room.members.len() == people => {
                Some((*you, room.clone()))
            }
            _ => None,
        }
    }

    async fn get(port: u16, key: &str, range: &str) -> Vec<u8> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let request = format!("GET /{key} HTTP/1.1\r\nRange: bytes={range}\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        let head = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        answer.split_off(head + 4)
    }

    /// A guest shares an own video, and both the host and another guest see it.
    async fn watch_together(
        (host, mut at_host): (Session, UnboundedReceiver<Update>),
        (anna, mut at_anna): (Session, UnboundedReceiver<Update>),
        (ben, mut at_ben): (Session, UnboundedReceiver<Update>),
    ) {
        until(&mut at_host, room_with(3)).await;
        let (id, _) = until(&mut at_anna, room_with(3)).await;
        until(&mut at_ben, room_with(3)).await;

        anna.act(Action::Ask { wanted: true });
        until(&mut at_host, |update| match update {
            Update::Room { room, .. } if room.requests == [id] => Some(()),
            _ => None,
        })
        .await;
        host.act(Action::Answer {
            member: id,
            accept: true,
        });
        let leads = |update: &Update| match update {
            Update::Room { room, .. } if room.leader == id => Some(()),
            _ => None,
        };
        until(&mut at_anna, leads).await;

        let content: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
        let path = std::env::temp_dir().join(format!("chompy-{}.mp4", new_key()));
        std::fs::write(&path, &content).unwrap();
        let media = own_video();
        let key = media.key.clone();
        anna.files.share(Some((key.clone(), path.clone())));
        anna.act(Action::Share { media: Some(media) });
        let position = Position {
            key: key.clone(),
            seconds: 12.0,
            paused: true,
            speed: 1.0,
        };
        anna.act(Action::Position(position.clone()));
        for updates in [&mut at_host, &mut at_ben] {
            let received = until(updates, |update| match update {
                Update::Position(position) => Some(position.clone()),
                _ => None,
            })
            .await;
            assert_eq!(received, position);
        }
        for port in [host.port, ben.port] {
            assert_eq!(get(port, &key, "0-").await, content);
            assert_eq!(get(port, &key, "2999990-").await, content[2_999_990..]);
            assert_eq!(get(port, &key, "5-9").await, content[5..10]);
            assert!(get(port, &new_key(), "0-").await.is_empty());
        }
        std::fs::remove_file(path).unwrap();

        // Without its owner, the video is gone and the host leads again.
        drop(anna);
        let (_, room) = until(&mut at_ben, room_with(2)).await;
        assert_eq!((room.leader, room.media), (0, None));
        drop(host);
        let message = until(&mut at_ben, |update| match update {
            Update::Ended(message) => Some(message.clone()),
            _ => None,
        })
        .await;
        assert_eq!(message.as_deref(), Some("The session was ended."));
    }

    const PROOF: Proof = [7; 32];

    async fn offline() -> Endpoint {
        let endpoint = endpoint().relay_mode(iroh::RelayMode::Disabled);
        let endpoint = endpoint.clear_address_lookup();
        let endpoint = endpoint.alpns(vec![PROTOCOL.to_vec()]);
        endpoint.bind().await.unwrap()
    }

    fn local(endpoint: &Endpoint) -> EndpointAddr {
        let mut address = EndpointAddr::new(endpoint.id());
        for socket in endpoint.bound_sockets() {
            if socket.is_ipv4() {
                address = address.with_ip_addr(([127, 0, 0, 1], socket.port()).into());
            }
        }
        address
    }

    #[tokio::test]
    async fn connects_on_this_computer() {
        let endpoint = offline().await;
        let address = local(&endpoint);
        let (sender, updates) = mpsc::unbounded_channel();
        let host = Session::host_on(endpoint, PROOF, profile("Host"), sender).await;
        let host = (host.unwrap(), updates);
        let mut guests = Vec::new();
        for name in ["Anna", "Ben"] {
            let (sender, updates) = mpsc::unbounded_channel();
            let address = address.clone();
            let guest =
                Session::join_on(offline().await, address, PROOF, profile(name), sender).await;
            guests.push((guest.unwrap(), updates));
        }
        let ben = guests.pop().unwrap();
        watch_together(host, guests.pop().unwrap(), ben).await;
    }

    /// The address of a host can be seen by others, so it must not be enough.
    #[tokio::test]
    async fn turns_people_without_the_code_away() {
        let endpoint = offline().await;
        let address = local(&endpoint);
        let (sender, mut at_host) = mpsc::unbounded_channel();
        let _host = Session::host_on(endpoint, PROOF, profile("Host"), sender).await;
        let (sender, mut updates) = mpsc::unbounded_channel();
        let mut wrong = PROOF;
        wrong[31] ^= 1;
        let guest = Session::join_on(offline().await, address, wrong, profile("Eve"), sender);
        let _guest = guest.await;
        let seen = until(&mut updates, |update| match update {
            Update::Ended(_) => Some(false),
            Update::Room { .. } | Update::Position(_) => Some(true),
            Update::Reconnecting => None,
        });
        assert!(!seen.await);
        while let Ok(update) = at_host.try_recv() {
            assert!(matches!(update, Update::Room { room, .. } if room.members.len() == 1));
        }
    }

    #[tokio::test]
    async fn turns_the_sixth_away() {
        let endpoint = offline().await;
        let address = local(&endpoint);
        let (sender, _updates) = mpsc::unbounded_channel();
        let _host = Session::host_on(endpoint, PROOF, profile("Host"), sender).await;
        let mut guests = Vec::new();
        for people in 2..=6 {
            let (sender, mut updates) = mpsc::unbounded_channel();
            let address = address.clone();
            let guest =
                Session::join_on(offline().await, address, PROOF, profile("G"), sender).await;
            if people <= MAX_PEOPLE {
                until(&mut updates, room_with(people)).await;
            } else {
                let message = until(&mut updates, |update| match update {
                    Update::Ended(message) => message.clone(),
                    _ => None,
                })
                .await;
                assert!(message.contains("full"));
            }
            guests.push((guest, updates));
        }
    }

    /// Finds the others the way the app does, through the internet.
    #[tokio::test]
    #[ignore = "needs an internet connection without restrictions"]
    async fn connects_with_a_code() {
        let code = new_code();
        let (sender, updates) = mpsc::unbounded_channel();
        let host = Session::host(&code, profile("Host"), sender).await;
        let host = (host.unwrap(), updates);
        let mut guests = Vec::new();
        for name in ["Anna", "Ben"] {
            let (sender, updates) = mpsc::unbounded_channel();
            let guest = Session::join(&code, profile(name), sender).await;
            guests.push((guest.unwrap(), updates));
        }
        let ben = guests.pop().unwrap();
        watch_together(host, guests.pop().unwrap(), ben).await;
    }
}
