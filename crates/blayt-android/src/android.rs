use crate::{
    dns::{self, Resolver},
    tunnel::{MTU, Tunnel},
};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JByteArray, JClass, JObject, JObjectArray, JValue},
    sys::jint,
};
use smoltcp::{
    time::Instant,
    wire::{IpAddress, IpEndpoint},
};
use std::{
    collections::hash_map::RandomState,
    ffi::c_void,
    hash::{BuildHasher, Hasher},
    io::{self, ErrorKind},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant as Clock},
};

static STOP: AtomicBool = AtomicBool::new(false);

struct JavaResolver<'a, 'b> {
    env: &'a mut JNIEnv<'b>,
    object: &'a GlobalRef,
}

impl Resolver for JavaResolver<'_, '_> {
    fn resolve(&mut self, name: &str) -> Option<Vec<IpAddr>> {
        let resolved: jni::errors::Result<Option<Vec<IpAddr>>> =
            self.env.with_local_frame(8, |env| {
                let name = env.new_string(name)?;
                let array = env
                    .call_method(
                        self.object.as_obj(),
                        "resolve",
                        "(Ljava/lang/String;)[[B",
                        &[JValue::Object(name.as_ref())],
                    )?
                    .l()?;
                if array.is_null() {
                    return Ok(None);
                }
                let array = JObjectArray::from(array);
                let length = env.get_array_length(&array)?.min(32);
                let mut addresses = Vec::new();
                for i in 0..length {
                    let bytes = JByteArray::from(env.get_object_array_element(&array, i)?);
                    let data = env.convert_byte_array(&bytes)?;
                    env.delete_local_ref(bytes)?;
                    match data.as_slice() {
                        [a, b, c, d] => addresses.push(Ipv4Addr::new(*a, *b, *c, *d).into()),
                        slice if slice.len() == 16 => {
                            addresses
                                .push(Ipv6Addr::from(<[u8; 16]>::try_from(slice).unwrap()).into());
                        }
                        _ => {}
                    }
                }
                Ok(Some(addresses))
            });
        if resolved.is_err() && self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
        }
        resolved.ok().flatten()
    }
}

#[repr(C)]
struct PollFd {
    fd: jint,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn poll(fds: *mut PollFd, count: u32, timeout: jint) -> jint;
    fn read(fd: jint, buf: *mut c_void, size: usize) -> isize;
    fn write(fd: jint, buf: *const c_void, size: usize) -> isize;
}

const IN: i16 = 0x01;
const OUT: i16 = 0x04;
const FAILURE: i16 = 0x08 | 0x10 | 0x20;
type DnsMessage = (Vec<u8>, IpEndpoint);

fn run(
    fd: jint,
    tcp_port: u16,
    http_port: u16,
    jobs: mpsc::SyncSender<DnsMessage>,
    replies: mpsc::Receiver<DnsMessage>,
) -> io::Result<()> {
    let start = Clock::now();
    let mut tunnel = Tunnel::new(Instant::ZERO, RandomState::new().build_hasher().finish());
    let mut rx = [0; MTU];
    let mut tx: Option<Vec<u8>> = None;
    while !STOP.load(Ordering::Acquire) {
        while let Ok((data, endpoint)) = replies.try_recv() {
            tunnel.dns_reply(endpoint, &data);
        }
        tunnel.poll(
            Instant::from_millis(start.elapsed().as_millis() as i64),
            |endpoint| {
                let target: SocketAddr = if endpoint.port == tcp_port {
                    (Ipv4Addr::LOCALHOST, tcp_port).into()
                } else if endpoint.port == http_port {
                    (Ipv4Addr::LOCALHOST, http_port).into()
                } else {
                    match endpoint.addr {
                        IpAddress::Ipv4(v4) => SocketAddr::new(IpAddr::V4(v4), endpoint.port),
                        IpAddress::Ipv6(v6) => SocketAddr::new(IpAddr::V6(v6), endpoint.port),
                    }
                };
                let stream = TcpStream::connect_timeout(&target, Duration::from_millis(500))?;
                stream.set_nonblocking(true)?;
                stream.set_nodelay(true)?;
                Ok(stream)
            },
        );
        while let Some(query) = tunnel.dns_query() {
            let _ = jobs.try_send(query);
        }
        if tx.is_none() {
            tx = tunnel.outgoing();
        }
        let mut poll_fd = PollFd {
            fd,
            events: IN | if tx.is_some() { OUT } else { 0 },
            revents: 0,
        };
        let ready = unsafe { poll(&mut poll_fd, 1, 10) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        if poll_fd.revents & FAILURE != 0 {
            return Err(io::Error::other("TUN closed"));
        }
        if poll_fd.revents & IN != 0 {
            let count = unsafe { read(fd, rx.as_mut_ptr().cast(), rx.len()) };
            if count == 0 {
                return Ok(());
            }
            if let Some(error) = fd_error(count) {
                return Err(error);
            }
            if count > 0 {
                tunnel.receive(&rx[..count as usize]);
            }
        }
        if poll_fd.revents & OUT != 0
            && let Some(data) = &tx
        {
            let count = unsafe { write(fd, data.as_ptr().cast(), data.len()) };
            if let Some(error) = fd_error(count) {
                return Err(error);
            }
            if count >= 0 {
                if count as usize != data.len() {
                    return Err(ErrorKind::WriteZero.into());
                }
                tx = None;
            }
        }
    }
    Ok(())
}

fn fd_error(count: isize) -> Option<io::Error> {
    if count >= 0 {
        return None;
    }
    let error = io::Error::last_os_error();
    (!matches!(error.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock)).then_some(error)
}

#[unsafe(no_mangle)]
extern "system" fn Java_sh_foki_blayt_GameVpnService_nativePrepare(_: JNIEnv, _: JClass) {
    STOP.store(false, Ordering::Release);
}

#[unsafe(no_mangle)]
extern "system" fn Java_sh_foki_blayt_GameVpnService_nativeStop(_: JNIEnv, _: JClass) {
    STOP.store(true, Ordering::Release);
}

#[unsafe(no_mangle)]
extern "system" fn Java_sh_foki_blayt_GameVpnService_nativeRun(
    env: JNIEnv,
    _: JClass,
    tun_fd: jint,
    tcp_port: jint,
    http_port: jint,
    resolver: JObject,
) -> jint {
    fn inner(
        env: JNIEnv,
        fd: jint,
        tcp_port: jint,
        http_port: jint,
        resolver: JObject,
    ) -> io::Result<()> {
        let tcp_port = u16::try_from(tcp_port)
            .ok()
            .filter(|port| *port != 0)
            .ok_or(ErrorKind::InvalidInput)?;
        let http_port = u16::try_from(http_port)
            .ok()
            .filter(|port| *port != 0)
            .ok_or(ErrorKind::InvalidInput)?;
        let vm = env.get_java_vm().map_err(io::Error::other)?;
        let object = env.new_global_ref(resolver).map_err(io::Error::other)?;
        let (job_tx, job_rx) = mpsc::sync_channel::<DnsMessage>(32);
        let (reply_tx, reply_rx) = mpsc::sync_channel(32);
        thread::Builder::new()
            .name("blayt-dns".into())
            .spawn(move || {
                let Ok(mut env) = vm.attach_current_thread() else {
                    return;
                };
                let mut resolver = JavaResolver {
                    env: &mut env,
                    object: &object,
                };
                while let Ok((query, endpoint)) = job_rx.recv() {
                    if let Some(reply) = dns::reply(&query, &mut resolver)
                        && matches!(
                            reply_tx.try_send((reply, endpoint)),
                            Err(mpsc::TrySendError::Disconnected(_))
                        )
                    {
                        break;
                    }
                }
            })?;
        run(fd, tcp_port, http_port, job_tx, reply_rx)
    }
    match inner(env, tun_fd, tcp_port, http_port, resolver) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("VPN: {error}");
            -1
        }
    }
}
