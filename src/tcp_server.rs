use crate::{cedar_session::CedarSession, game_db::GameDb};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};

const MAX_CONNECTIONS: usize = 256;
const IDLE_TIMEOUT: Duration = Duration::from_secs(300);

pub async fn listen(port: u16) -> io::Result<(SocketAddr, TcpListener)> {
    listen_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await
}

pub async fn listen_addr(addr: SocketAddr) -> io::Result<(SocketAddr, TcpListener)> {
    let listener = TcpListener::bind(addr).await?;
    Ok((listener.local_addr()?, listener))
}

pub async fn run(listener: TcpListener, db: GameDb) -> io::Result<()> {
    let permits = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let permit = permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| io::Error::other("connection semaphore closed"))?;
        let (stream, peer) = listener.accept().await?;
        let db = db.clone();
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = handle_connection(stream, db).await {
                eprintln!("Cedar connection from {peer} ended: {error}");
            }
        });
    }
}

async fn write_all(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    let mut written = 0;
    while written < bytes.len() {
        timeout(IDLE_TIMEOUT, stream.writable())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "write timeout"))??;
        match stream.try_write(&bytes[written..]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => written += count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

async fn handle_connection(mut stream: TcpStream, db: GameDb) -> io::Result<()> {
    let peer_ip = stream.peer_addr()?.ip().to_string();
    let mut session = Some(CedarSession::new(db, peer_ip));
    let mut chunk = [0; 8192];
    loop {
        timeout(IDLE_TIMEOUT, stream.readable())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "read timeout"))??;
        let count = match stream.try_read(&mut chunk) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) => return Err(error),
        };
        let bytes = chunk[..count].to_vec();
        let mut current = session.take().expect("session present");
        let (returned, result) = tokio::task::spawn_blocking(move || {
            let res = current.feed_bytes(&bytes);
            (current, res)
        })
        .await
        .map_err(|error| io::Error::other(error.to_string()))?;
        session = Some(returned);
        let frames = result.map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        for frame in frames {
            write_all(&mut stream, &frame).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cedar_proto::{
            messages::{
                CltGtHandshake, CltGtHeartbeat, GtCltHandshake, GtCltHeartbeat, ProtoMessage,
            },
            msg_id,
        },
        cedar_wire::{self, INITIAL_RC4_KEY, Rc4Cipher, dh64},
    };
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };
    use tokio::time::timeout;

    fn test_db() -> (GameDb, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "blayt-tcp-{}-{}.redb",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        (GameDb::open(&path).unwrap(), path)
    }

    async fn read_exact(stream: &mut TcpStream, output: &mut [u8]) -> io::Result<()> {
        let mut received = 0;
        while received < output.len() {
            stream.readable().await?;
            match stream.try_read(&mut output[received..]) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => received += count,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    async fn read_frame(stream: &mut TcpStream) -> io::Result<(u16, Vec<u8>)> {
        let mut header = [0; 4];
        read_exact(stream, &mut header).await?;
        let len = u32::from_le_bytes(header) as usize;
        if len > 1_048_576 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "oversized response",
            ));
        }
        let mut frame = vec![0; len];
        read_exact(stream, &mut frame).await?;
        let (id, payload) = cedar_wire::split_server_message(&frame)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad response frame"))?;
        Ok((id, payload.to_vec()))
    }

    async fn handshake(stream: &mut TcpStream) -> Rc4Cipher {
        let (private, public) = dh64::generate_keypair();
        let mut cipher = Rc4Cipher::new(&INITIAL_RC4_KEY);
        let mut packet = Vec::new();
        cedar_wire::append_client_frame(
            &mut packet,
            &mut cipher,
            msg_id::CLT_GT_HANDSHAKE,
            0,
            &CltGtHandshake {
                server_id: 1,
                client_public_key: public,
            }
            .encode(),
        )
        .unwrap();
        write_all(stream, &packet).await.unwrap();
        let (id, payload) = read_frame(stream).await.unwrap();
        assert_eq!(id, msg_id::GT_CLT_HANDSHAKE);
        let response = GtCltHandshake::decode(&payload).unwrap();
        let secret = dh64::shared_secret(private, response.server_public_key).unwrap();
        Rc4Cipher::new(&secret.to_le_bytes())
    }

    #[tokio::test]
    async fn encrypted_handshake_and_heartbeat_round_trip() {
        let (db, path) = test_db();
        let (address, listener) = listen(0).await.unwrap();
        let server = tokio::spawn(run(listener, db.clone()));
        let mut stream = TcpStream::connect(address).await.unwrap();
        let mut cipher = handshake(&mut stream).await;
        let mut packet = Vec::new();
        cedar_wire::append_client_frame(
            &mut packet,
            &mut cipher,
            msg_id::CLT_GT_HEARTBEAT,
            0,
            &CltGtHeartbeat { time: 1234 }.encode(),
        )
        .unwrap();
        write_all(&mut stream, &packet).await.unwrap();
        let (id, payload) = timeout(Duration::from_secs(2), read_frame(&mut stream))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(id, msg_id::GT_CLT_HEARTBEAT);
        assert_eq!(GtCltHeartbeat::decode(&payload).unwrap().client_time, 1234);
        server.abort();
        drop(stream);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn malformed_connection_does_not_stop_listener_or_other_clients() {
        let (db, path) = test_db();
        let (address, listener) = listen(0).await.unwrap();
        let server = tokio::spawn(run(listener, db.clone()));
        let mut bad = TcpStream::connect(address).await.unwrap();
        write_all(&mut bad, &[0xff, 0xff, 0xff, 0x7f])
            .await
            .unwrap();
        let mut byte = [0];
        assert!(
            timeout(Duration::from_secs(2), read_exact(&mut bad, &mut byte))
                .await
                .unwrap()
                .is_err()
        );
        drop(bad);
        let mut good = TcpStream::connect(address).await.unwrap();
        let _cipher = timeout(Duration::from_secs(2), handshake(&mut good))
            .await
            .unwrap();
        server.abort();
        drop(good);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn independent_connections_complete_handshakes() {
        let (db, path) = test_db();
        let (address, listener) = listen(0).await.unwrap();
        let server = tokio::spawn(run(listener, db.clone()));
        let (a, b) = tokio::join!(TcpStream::connect(address), TcpStream::connect(address));
        let mut a = a.unwrap();
        let mut b = b.unwrap();
        let (_cipher_a, _cipher_b) = tokio::join!(handshake(&mut a), handshake(&mut b));
        server.abort();
        drop(a);
        drop(b);
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
