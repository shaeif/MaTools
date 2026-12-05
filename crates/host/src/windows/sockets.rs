use std::io;
use std::net::{Ipv4Addr, SocketAddr};

use super::WindowsHost;
use crate::Sockets;
use crate::sockets::{BoxFuture, TcpListener, TcpStream, UdpSocket};

impl Sockets for WindowsHost {
    fn bind_udp(&self, local: SocketAddr) -> io::Result<Box<dyn UdpSocket>> {
        let socket = std::net::UdpSocket::bind(local)?;
        socket.set_nonblocking(true)?;
        // DHCP replies go to 255.255.255.255.
        socket.set_broadcast(true)?;
        Ok(Box::new(TokioUdp(tokio::net::UdpSocket::from_std(socket)?)))
    }

    fn bind_tcp(&self, local: SocketAddr) -> io::Result<Box<dyn TcpListener>> {
        // std's bind leaves SO_REUSEADDR off on Windows, so another program
        // can't take the port while it is listened on.
        let listener = std::net::TcpListener::bind(local)?;
        listener.set_nonblocking(true)?;
        Ok(Box::new(TokioTcpListener(
            tokio::net::TcpListener::from_std(listener)?,
        )))
    }

    fn open_tcp(
        &self,
        from: Ipv4Addr,
        to: SocketAddr,
    ) -> BoxFuture<'static, io::Result<Box<dyn TcpStream>>> {
        Box::pin(async move {
            let socket = tokio::net::TcpSocket::new_v4()?;
            socket.bind(SocketAddr::from((from, 0)))?;
            let stream = socket.connect(to).await?;
            stream.set_nodelay(true)?;
            Ok(Box::new(stream) as Box<dyn TcpStream>)
        })
    }
}

struct TokioTcpListener(tokio::net::TcpListener);

impl TcpListener for TokioTcpListener {
    fn accept(&self) -> BoxFuture<'_, io::Result<(Box<dyn TcpStream>, SocketAddr)>> {
        Box::pin(async move {
            let (stream, from) = self.0.accept().await?;
            stream.set_nodelay(true)?;
            Ok((Box::new(stream) as Box<dyn TcpStream>, from))
        })
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

struct TokioUdp(tokio::net::UdpSocket);

impl UdpSocket for TokioUdp {
    fn recv_from<'a>(
        &'a self,
        buffer: &'a mut [u8],
    ) -> BoxFuture<'a, io::Result<(usize, SocketAddr)>> {
        Box::pin(async move {
            loop {
                match self.0.recv_from(buffer).await {
                    // Windows reports an ICMP "port unreachable" for an
                    // earlier send as an error on the next receive, and a
                    // datagram longer than the buffer as WSAEMSGSIZE (and
                    // drops it); neither ends the socket.
                    Err(error)
                        if matches!(error.raw_os_error(), Some(WSAECONNRESET | WSAEMSGSIZE)) =>
                    {
                        continue;
                    }
                    other => return other,
                }
            }
        })
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }

    fn send_to<'a>(&'a self, data: &'a [u8], to: SocketAddr) -> BoxFuture<'a, io::Result<usize>> {
        Box::pin(self.0.send_to(data, to))
    }
}

const WSAEMSGSIZE: i32 = 10040;
const WSAECONNRESET: i32 = 10054;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_datagram_sent_to_the_socket_arrives() {
        let host = WindowsHost::new();
        let socket = host
            .bind_udp(SocketAddr::from(([127, 0, 0, 1], 0)))
            .unwrap();
        let sender = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let local = socket.local_addr().unwrap();
        sender.send_to(b"<13>hello", local).unwrap();

        let mut buffer = [0u8; 64];
        let (length, from) = socket.recv_from(&mut buffer).await.unwrap();

        assert_eq!(&buffer[..length], b"<13>hello");
        assert_eq!(from, sender.local_addr().unwrap());
    }

    #[tokio::test]
    async fn a_tcp_connection_is_accepted_and_carries_data_both_ways() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let host = WindowsHost::new();
        let listener = host
            .bind_tcp(SocketAddr::from(([127, 0, 0, 1], 0)))
            .unwrap();
        let to = listener.local_addr().unwrap();

        let (connected, accepted) =
            tokio::join!(host.open_tcp(Ipv4Addr::LOCALHOST, to), listener.accept());
        let mut client = connected.unwrap();
        let (mut server, from) = accepted.unwrap();
        client.write_all(b"USER a\r\n").await.unwrap();
        let mut line = [0u8; 8];
        server.read_exact(&mut line).await.unwrap();
        server.write_all(b"331").await.unwrap();
        let mut reply = [0u8; 3];
        client.read_exact(&mut reply).await.unwrap();

        assert_eq!(&line, b"USER a\r\n");
        assert_eq!(&reply, b"331");
        assert_eq!(from.ip(), std::net::IpAddr::from(Ipv4Addr::LOCALHOST));
        let taken = host.bind_tcp(to).err().map(|e| e.kind());
        assert_eq!(taken, Some(io::ErrorKind::AddrInUse));
    }

    #[tokio::test]
    async fn a_port_in_use_is_reported_as_such() {
        let host = WindowsHost::new();
        let taken = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let error = match host.bind_udp(taken.local_addr().unwrap()) {
            Err(error) => error,
            Ok(_) => panic!("bound a port that is in use"),
        };
        assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
    }
}
