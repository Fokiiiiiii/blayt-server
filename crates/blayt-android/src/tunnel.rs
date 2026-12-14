use crate::dns::GATEWAY;
use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet},
    phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken},
    socket::{tcp, udp},
    time::{Duration, Instant},
    wire::{HardwareAddress, IpAddress, IpCidr, IpEndpoint, IpProtocol, Ipv4Packet, TcpPacket},
};
use std::{
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
};

pub const TUN: Ipv4Addr = Ipv4Addr::new(10, 99, 0, 1);
pub const DNS: Ipv4Addr = Ipv4Addr::new(10, 99, 0, 2);
pub const MTU: usize = 1500;

const MAX_SOCKETS: usize = 64;
const BUFFER: usize = 16384;
const QUEUE: usize = 128;

pub trait Upstream: Read + Write {
    fn finish_write(&mut self) -> io::Result<()>;
}

impl Upstream for TcpStream {
    fn finish_write(&mut self) -> io::Result<()> {
        self.shutdown(Shutdown::Write)
    }
}

#[derive(Default)]
struct Packets {
    incoming: VecDeque<Vec<u8>>,
    outgoing: VecDeque<Vec<u8>>,
}

struct Incoming(Vec<u8>);
struct Outgoing<'a>(&'a mut VecDeque<Vec<u8>>);

impl RxToken for Incoming {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl TxToken for Outgoing<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut packet = vec![0; len];
        let result = f(&mut packet);
        self.0.push_back(packet);
        result
    }
}

impl Device for Packets {
    type RxToken<'a> = Incoming;
    type TxToken<'a> = Outgoing<'a>;

    fn receive(&mut self, _: Instant) -> Option<(Incoming, Outgoing<'_>)> {
        if self.outgoing.len() >= QUEUE {
            return None;
        }
        Some((
            Incoming(self.incoming.pop_front()?),
            Outgoing(&mut self.outgoing),
        ))
    }

    fn transmit(&mut self, _: Instant) -> Option<Outgoing<'_>> {
        (self.outgoing.len() < QUEUE).then_some(Outgoing(&mut self.outgoing))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ip;
        caps.max_transmission_unit = MTU;
        caps
    }
}

struct Connection<S> {
    handle: SocketHandle,
    listen_endpoint: IpEndpoint,
    upstream: Option<S>,
    write_finished: bool,
}

pub struct Tunnel<S> {
    iface: Interface,
    device: Packets,
    sockets: SocketSet<'static>,
    connections: Vec<Connection<S>>,
    dns: SocketHandle,
}

impl<S: Upstream> Tunnel<S> {
    pub fn new(now: Instant, seed: u64) -> Self {
        let mut device = Packets::default();
        let mut config = Config::new(HardwareAddress::Ip);
        config.random_seed = seed;
        let mut iface = Interface::new(config, &mut device, now);
        iface.update_ip_addrs(|addresses| {
            for address in [GATEWAY, DNS] {
                addresses.push(IpCidr::new(address.into(), 32)).unwrap();
            }
        });
        iface.routes_mut().add_default_ipv4_route(GATEWAY).unwrap();
        iface.set_any_ip(true);
        let mut sockets = SocketSet::new(Vec::new());
        let buffer =
            || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 32], vec![0; 32768]);
        let mut dns = udp::Socket::new(buffer(), buffer());
        dns.bind((DNS, 53)).unwrap();
        let dns = sockets.add(dns);
        Self {
            iface,
            device,
            sockets,
            connections: Vec::new(),
            dns,
        }
    }

    pub fn receive(&mut self, packet: &[u8]) {
        if packet.len() > MTU || self.device.incoming.len() >= QUEUE {
            return;
        }
        let Ok(ip) = Ipv4Packet::new_checked(packet) else {
            return;
        };
        if ip.version() != 4 {
            return;
        }
        let accept = match ip.next_header() {
            IpProtocol::Tcp => {
                if let Ok(tcp_pkt) = TcpPacket::new_checked(ip.payload())
                    && tcp_pkt.syn()
                    && !tcp_pkt.ack()
                {
                    let endpoint =
                        IpEndpoint::new(IpAddress::Ipv4(ip.dst_addr()), tcp_pkt.dst_port());
                    self.ensure_listener(endpoint);
                }
                true
            }
            IpProtocol::Udp if ip.dst_addr() == DNS => {
                smoltcp::wire::UdpPacket::new_checked(ip.payload())
                    .is_ok_and(|udp| udp.dst_port() == 53)
            }
            _ => false,
        };
        if accept {
            self.device.incoming.push_back(packet.to_vec());
        }
    }

    fn ensure_listener(&mut self, endpoint: IpEndpoint) {
        let already_listening = self.connections.iter().any(|c| {
            c.listen_endpoint == endpoint
                && self.sockets.get::<tcp::Socket>(c.handle).is_listening()
        });
        if already_listening || self.connections.len() >= MAX_SOCKETS {
            return;
        }
        let mut socket = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; BUFFER]),
            tcp::SocketBuffer::new(vec![0; BUFFER]),
        );
        socket.set_timeout(Some(Duration::from_secs(180)));
        if socket.listen(endpoint).is_ok() {
            self.connections.push(Connection {
                handle: self.sockets.add(socket),
                listen_endpoint: endpoint,
                upstream: None,
                write_finished: false,
            });
        }
    }

    pub fn outgoing(&mut self) -> Option<Vec<u8>> {
        self.device.outgoing.pop_front()
    }

    pub fn dns_query(&mut self) -> Option<(Vec<u8>, IpEndpoint)> {
        let (data, endpoint) = self.sockets.get_mut::<udp::Socket>(self.dns).recv().ok()?;
        Some((data.to_vec(), endpoint.endpoint))
    }

    pub fn dns_reply(&mut self, endpoint: IpEndpoint, data: &[u8]) {
        let _ = self
            .sockets
            .get_mut::<udp::Socket>(self.dns)
            .send_slice(data, endpoint);
    }

    pub fn poll(&mut self, now: Instant, mut connect: impl FnMut(IpEndpoint) -> io::Result<S>) {
        self.iface.poll(now, &mut self.device, &mut self.sockets);
        self.connections.retain_mut(|connection| {
            let socket = self.sockets.get_mut::<tcp::Socket>(connection.handle);
            match socket.state() {
                tcp::State::Closed => {
                    self.sockets.remove(connection.handle);
                    return false;
                }
                tcp::State::Listen | tcp::State::SynReceived => return true,
                _ => {}
            }
            if connection.upstream.is_none() {
                match connect(connection.listen_endpoint) {
                    Ok(upstream) => connection.upstream = Some(upstream),
                    Err(_) => {
                        socket.abort();
                        return true;
                    }
                }
            }
            let upstream = connection.upstream.as_mut().unwrap();
            if transfer(socket, upstream, &mut connection.write_finished).is_err() {
                socket.abort();
            }
            true
        });
        self.iface.poll(now, &mut self.device, &mut self.sockets);
    }
}

fn transfer(
    socket: &mut tcp::Socket,
    upstream: &mut impl Upstream,
    finished: &mut bool,
) -> io::Result<()> {
    if socket.can_recv() {
        socket
            .recv(|data| match upstream.write(data) {
                Ok(0) => (0, Err(ErrorKind::WriteZero.into())),
                Ok(n) => (n, Ok(())),
                Err(error) => (0, pending(error)),
            })
            .map_err(io::Error::other)??;
    }
    if !*finished && !socket.may_recv() {
        *finished = true;
        upstream.finish_write()?;
    }
    if socket.can_send() {
        let eof = socket
            .send(|data| match upstream.read(data) {
                Ok(n) => (n, Ok(n == 0)),
                Err(error) => (0, pending(error).map(|()| false)),
            })
            .map_err(io::Error::other)??;
        if eof {
            socket.close();
        }
    }
    Ok(())
}

fn pending(error: io::Error) -> io::Result<()> {
    match error.kind() {
        ErrorKind::WouldBlock | ErrorKind::Interrupted => Ok(()),
        _ => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Default)]
    struct Peer {
        written: Vec<u8>,
        to_read: VecDeque<u8>,
        client_fin: bool,
        server_fin: bool,
    }

    struct Fake(Rc<RefCell<Peer>>);

    impl Read for Fake {
        fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
            let mut peer = self.0.borrow_mut();
            let len = data.len().min(peer.to_read.len());
            for byte in &mut data[..len] {
                *byte = peer.to_read.pop_front().unwrap();
            }
            if len == 0 && !peer.server_fin {
                return Err(ErrorKind::WouldBlock.into());
            }
            Ok(len)
        }
    }

    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().written.extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Upstream for Fake {
        fn finish_write(&mut self) -> io::Result<()> {
            self.0.borrow_mut().client_fin = true;
            Ok(())
        }
    }

    struct Link {
        tunnel: Tunnel<Fake>,
        device: Packets,
        iface: Interface,
        sockets: SocketSet<'static>,
        now: i64,
        connected: Vec<(IpEndpoint, Rc<RefCell<Peer>>)>,
    }

    impl Link {
        fn new() -> Self {
            let mut device = Packets::default();
            let mut iface =
                Interface::new(Config::new(HardwareAddress::Ip), &mut device, Instant::ZERO);
            iface.update_ip_addrs(|addresses| addresses.push(IpCidr::new(TUN.into(), 24)).unwrap());
            Self {
                tunnel: Tunnel::new(Instant::ZERO, 42),
                device,
                iface,
                sockets: SocketSet::new(Vec::new()),
                now: 0,
                connected: Vec::new(),
            }
        }

        fn open(&mut self, address: Ipv4Addr, port: u16, local_port: u16) -> SocketHandle {
            let mut socket = tcp::Socket::new(
                tcp::SocketBuffer::new(vec![0; 4096]),
                tcp::SocketBuffer::new(vec![0; 4096]),
            );
            socket
                .connect(self.iface.context(), (address, port), local_port)
                .unwrap();
            self.sockets.add(socket)
        }

        fn tcp(&mut self, handle: SocketHandle) -> &mut tcp::Socket<'static> {
            self.sockets.get_mut(handle)
        }

        fn tick(&mut self) {
            for _ in 0..8 {
                self.now += 250;
                let now = Instant::from_millis(self.now);
                self.iface.poll(now, &mut self.device, &mut self.sockets);
                while let Some(bytes) = self.device.outgoing.pop_front() {
                    self.tunnel.receive(&bytes);
                }
                self.tunnel.poll(now, |endpoint| {
                    let peer = Rc::new(RefCell::new(Peer::default()));
                    self.connected.push((endpoint, peer.clone()));
                    Ok(Fake(peer))
                });
                while let Some(bytes) = self.tunnel.outgoing() {
                    self.device.incoming.push_back(bytes);
                }
            }
        }
    }

    #[test]
    fn relays_arbitrary_dst_port_and_answers_dns() {
        let mut link = Link::new();
        let game = link.open(Ipv4Addr::new(203, 0, 113, 10), 32011, 50001);
        link.tick();
        assert_eq!(link.tcp(game).state(), tcp::State::Established);
        assert_eq!(link.connected.len(), 1);
        assert_eq!(link.connected[0].0.port, 32011);
        let peer = link.connected[0].1.clone();
        link.tcp(game).send_slice(b"cedar-ping").unwrap();
        link.tcp(game).close();
        link.tick();
        assert_eq!(peer.borrow().written, b"cedar-ping");
        assert!(peer.borrow().client_fin);
        peer.borrow_mut().to_read.extend(b"cedar-pong");
        peer.borrow_mut().server_fin = true;
        link.tick();
        let mut response = [0; 32];
        let n = link.tcp(game).recv_slice(&mut response).unwrap();
        assert_eq!(&response[..n], b"cedar-pong");
        assert_eq!(link.tcp(game).state(), tcp::State::TimeWait);
    }
}
