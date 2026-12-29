//! Brings a file from the server, going on by itself after the connection drops.
use super::nexus_downloads::{cancelled, responsive};
use reqwest::{header, StatusCode, Url};
use std::{
    fs::File,
    io::Write,
    sync::atomic::AtomicBool,
    time::Duration,
};

/// How long to wait before each new attempt in a row that brings nothing.
pub(super) const WAITS: [Duration; 6] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(30),
];

#[derive(Debug, PartialEq)]
pub(super) enum Failure {
    /// The server does not accept this address any more.
    Refused,
    Other(String),
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}

impl From<&str> for Failure {
    fn from(error: &str) -> Self {
        Self::Other(error.into())
    }
}

pub(super) enum Event {
    Received(u64),
    /// The connection dropped and another one is on the way.
    Reconnecting,
}

pub(super) struct Source<'a> {
    pub client: &'a reqwest::Client,
    pub url: Url,
    /// The size of the whole file.
    pub total: Option<u64>,
}

/// Fills `output` up to the whole file. What has arrived stays in it after a failure.
pub(super) async fn fetch(
    source: Source<'_>,
    output: &mut File,
    waits: &[Duration],
    cancel: &AtomicBool,
    mut report: impl FnMut(Event),
) -> Result<u64, Failure> {
    let length = |output: &File| output.metadata().map(|data| data.len()).map_err(|_| "Não foi possível ler o download.");
    let (mut attempt, mut best) = (0, length(output)?);
    loop {
        let result = connection(&source, output, length(output)?, cancel, &mut report).await;
        let received = length(output)?;
        match result {
            Ok(total) if total.is_none_or(|total| total == received) && received > 0 => return Ok(received),
            Ok(Some(total)) if received > total => {
                restart(output)?;
                return Err("O arquivo recebido não corresponde ao do Nexus. Baixe de novo.".into());
            }
            Err(Attempt::Final(failure)) => return Err(failure),
            Ok(_) | Err(Attempt::Dropped) => {}
        }
        cancelled(cancel)?;
        if received > best {
            (attempt, best) = (0, received);
        }
        let Some(wait) = waits.get(attempt) else {
            return Err("A conexão com o Nexus caiu.".into());
        };
        attempt += 1;
        report(Event::Reconnecting);
        responsive(async { tokio::time::sleep(*wait).await; Ok(()) }, cancel).await?;
    }
}

enum Attempt {
    Dropped,
    Final(Failure),
}

impl<T: Into<Failure>> From<T> for Attempt {
    fn from(failure: T) -> Self {
        Self::Final(failure.into())
    }
}

fn restart(output: &File) -> Result<(), &'static str> {
    output.set_len(0).map_err(|_| "Não foi possível salvar o download.")
}

/// One request, from `start` to the end of the file or of the connection. Gives the whole size.
async fn connection(
    source: &Source<'_>,
    output: &mut File,
    start: u64,
    cancel: &AtomicBool,
    report: &mut impl FnMut(Event),
) -> Result<Option<u64>, Attempt> {
    if source.total.is_some_and(|total| start > 0 && start >= total) {
        return Ok(source.total);
    }
    let mut request = source.client.get(source.url.clone());
    if start > 0 {
        request = request.header(header::RANGE, format!("bytes={start}-"));
    }
    let mut response = match responsive(async { Ok(request.send().await) }, cancel).await? {
        Ok(response) => response,
        Err(_) => return Err(Attempt::Dropped),
    };
    let mut received = start;
    match response.status() {
        StatusCode::PARTIAL_CONTENT if range_start(&response) == Some(start) => {}
        // The server begins again, or has nothing after `start`.
        StatusCode::OK => {
            restart(output)?;
            received = 0;
        }
        StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {
            restart(output)?;
            return Err(Attempt::Dropped);
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::GONE => {
            return Err(Failure::Refused.into());
        }
        status if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS => return Err(Attempt::Dropped),
        _ => return Err("Download recusado pelo servidor. Gere um novo link pelo site.".into()),
    }
    let kind = response.headers().get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
    if kind.is_some_and(|kind| kind.contains("text/html") || kind.contains("application/json")) {
        return Err("O servidor retornou uma página em vez do arquivo.".into());
    }
    let total = source.total.or(response.content_length().map(|rest| received + rest));
    loop {
        match responsive(async { Ok(response.chunk().await) }, cancel).await? {
            Ok(Some(chunk)) => {
                output.write_all(&chunk).map_err(|_| "Não foi possível salvar o arquivo. Verifique o espaço disponível.")?;
                received += chunk.len() as u64;
                report(Event::Received(received));
            }
            Ok(None) => return Ok(total),
            Err(_) => return Err(Attempt::Dropped),
        }
    }
}

/// Where a partial answer begins: `bytes 10-99/100`.
fn range_start(response: &reqwest::Response) -> Option<u64> {
    let range = response.headers().get(header::CONTENT_RANGE)?.to_str().ok()?;
    range.strip_prefix("bytes ")?.split('-').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        path::PathBuf,
    };

    /// What the server does with each connection, in order.
    #[derive(Clone, Copy)]
    enum Answer {
        /// Follows the range and drops the connection after these many bytes.
        Drop(usize),
        /// Sends the whole file, whatever was asked.
        Whole,
        Status(&'static str),
    }

    fn content() -> Vec<u8> {
        (0..100_000u32).map(|n| (n % 251) as u8).collect()
    }

    /// Gives the address and, at the end, the first byte that each connection asked for.
    fn serve(answers: Vec<Answer>) -> (Url, std::thread::JoinHandle<Vec<usize>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file.zip", listener.local_addr().unwrap()).parse().unwrap();
        let server = std::thread::spawn(move || {
            let content = content();
            answers.into_iter().map(|answer| {
                let (mut stream, _) = listener.accept().unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let asked = lines.take_while(|line| !line.is_empty()).filter_map(|line| {
                    line.to_lowercase().strip_prefix("range: bytes=").and_then(|range| range.trim_end_matches('-').parse().ok())
                }).last().unwrap_or(0);
                let (from, until) = match answer {
                    Answer::Drop(bytes) => (asked, (asked + bytes).min(content.len())),
                    Answer::Whole => (0, content.len()),
                    Answer::Status(status) => {
                        write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        return asked;
                    }
                };
                let (size, last) = (content.len(), content.len() - 1);
                let status = if from > 0 { format!("206 Partial Content\r\nContent-Range: bytes {from}-{last}/{size}") } else { "200 OK".into() };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", size - from).unwrap();
                stream.write_all(&content[from..until]).unwrap();
                asked
            }).collect()
        });
        (url, server)
    }

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(already: usize) -> (Self, File) {
            let path = std::env::temp_dir().join(format!("nexus-fetch-{}", uuid::Uuid::new_v4()));
            std::fs::write(&path, &content()[..already]).unwrap();
            let file = File::options().append(true).open(&path).unwrap();
            (Self(path), file)
        }
        fn data(&self) -> Vec<u8> {
            std::fs::read(&self.0).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    async fn run(url: Url, file: &mut File, cancel: &AtomicBool) -> (Result<u64, Failure>, usize) {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut reconnections = 0;
        let source = Source { client: &client, url, total: Some(content().len() as u64) };
        let waits = [Duration::from_millis(1); 2];
        let result = fetch(source, file, &waits, cancel, |event| {
            reconnections += usize::from(matches!(event, Event::Reconnecting));
        }).await;
        (result, reconnections)
    }

    #[tokio::test]
    async fn goes_on_after_every_drop() {
        let (url, server) = serve(vec![Answer::Drop(30_000), Answer::Status("503 Busy"), Answer::Drop(30_000), Answer::Drop(100_000)]);
        let (fixture, mut file) = Fixture::new(0);
        let (result, reconnections) = run(url, &mut file, &AtomicBool::new(false)).await;
        assert_eq!((result, reconnections), (Ok(100_000), 3));
        assert_eq!(server.join().unwrap(), [0, 30_000, 30_000, 60_000]);
        assert!(fixture.data() == content());
    }

    #[tokio::test]
    async fn uses_what_an_earlier_download_left() {
        let (url, server) = serve(vec![Answer::Drop(100_000)]);
        let (fixture, mut file) = Fixture::new(70_000);
        assert_eq!(run(url.clone(), &mut file, &AtomicBool::new(false)).await.0, Ok(100_000));
        assert_eq!(server.join().unwrap(), [70_000]);
        // Everything is here already: the server, which is gone, is not needed.
        assert_eq!(run(url, &mut file, &AtomicBool::new(false)).await.0, Ok(100_000));
        assert!(fixture.data() == content());
    }

    #[tokio::test]
    async fn begins_again_when_the_server_does_not_resume() {
        let (url, server) = serve(vec![Answer::Whole]);
        let (fixture, mut file) = Fixture::new(70_000);
        assert_eq!(run(url, &mut file, &AtomicBool::new(false)).await.0, Ok(100_000));
        server.join().unwrap();
        assert!(fixture.data() == content());
    }

    #[tokio::test]
    async fn a_failure_keeps_what_has_arrived() {
        let gone = Answer::Status("503 Busy");
        let (url, server) = serve(vec![Answer::Drop(30_000), gone, gone]);
        let (fixture, mut file) = Fixture::new(0);
        assert!(matches!(run(url, &mut file, &AtomicBool::new(false)).await.0, Err(Failure::Other(_))));
        server.join().unwrap();
        assert!(fixture.data() == content()[..30_000]);

        let (url, server) = serve(vec![Answer::Status("403 Forbidden")]);
        assert_eq!(run(url, &mut file, &AtomicBool::new(false)).await.0, Err(Failure::Refused));
        server.join().unwrap();
        let (url, _) = serve(vec![]);
        assert!(run(url, &mut file, &AtomicBool::new(true)).await.0.is_err());
        assert_eq!(fixture.data().len(), 30_000);
    }
}
