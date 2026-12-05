use blayt_server::{
    cedar_proto::{
        messages::{CltGtHandshake, CltLLogin, GtCltHandshake, ProtoMessage},
        msg_id,
    },
    cedar_wire::{self, INITIAL_RC4_KEY, Rc4Cipher, dh64},
};
use std::{io, net::SocketAddr};
use tokio::net::TcpStream;

pub async fn read_exact(stream: &mut TcpStream, output: &mut [u8]) -> io::Result<()> {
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

pub async fn read_message(stream: &mut TcpStream) -> io::Result<(u16, Vec<u8>)> {
    let mut header = [0; 4];
    read_exact(stream, &mut header).await?;
    let len = u32::from_le_bytes(header) as usize;
    if len > 1_048_576 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversized frame",
        ));
    }
    let mut frame = vec![0; len];
    read_exact(stream, &mut frame).await?;
    let (id, body) = cedar_wire::split_server_message(&frame)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid frame"))?;
    Ok((id, body.to_vec()))
}

pub async fn write_all(stream: &mut TcpStream, input: &[u8]) -> io::Result<()> {
    let mut written = 0;
    while written < input.len() {
        stream.writable().await?;
        match stream.try_write(&input[written..]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => written += count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub async fn send(stream: &mut TcpStream, cipher: &mut Rc4Cipher, id: u16, payload: &[u8]) {
    let mut packet = Vec::new();
    cedar_wire::append_client_frame(&mut packet, cipher, id, 0, payload).unwrap();
    write_all(stream, &packet).await.unwrap();
}

pub async fn login(address: SocketAddr) -> (TcpStream, Rc4Cipher) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let (private_key, public_key) = dh64::generate_keypair();
    let mut cipher = Rc4Cipher::new(&INITIAL_RC4_KEY);
    send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_GT_HANDSHAKE,
        &CltGtHandshake {
            server_id: 1,
            client_public_key: public_key,
        }
        .encode(),
    )
    .await;
    let (id, body) = read_message(&mut stream).await.unwrap();
    assert_eq!(id, msg_id::GT_CLT_HANDSHAKE);
    let handshake = GtCltHandshake::decode(&body).unwrap();
    cipher = Rc4Cipher::new(
        &dh64::shared_secret(private_key, handshake.server_public_key)
            .unwrap()
            .to_le_bytes(),
    );
    send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_L_LOGIN,
        &CltLLogin {
            login_type: 1,
            login_datas: vec!["tcp-account".into()],
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let (id, _) = read_message(&mut stream).await.unwrap();
    assert_eq!(id, msg_id::G_CLT_LOGIN_READY);
    send(&mut stream, &mut cipher, msg_id::CLT_G_LOGIN, &[]).await;
    (stream, cipher)
}
