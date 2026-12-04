use std::{io, net::Ipv4Addr};
use tokio::net::TcpListener;

#[cfg(not(windows))]
pub(super) async fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await
}

#[cfg(windows)]
pub(super) async fn bind(port: u16) -> io::Result<TcpListener> {
    use std::os::windows::io::AsRawSocket;
    use tokio::net::TcpSocket;
    use windows_sys::Win32::Networking::WinSock::{
        SO_EXCLUSIVEADDRUSE, SOCKET_ERROR, SOL_SOCKET, setsockopt,
    };

    const LISTEN_BACKLOG: u32 = 16;
    let socket = TcpSocket::new_v4()?;
    let enabled: i32 = 1;
    let status = unsafe {
        setsockopt(
            socket.as_raw_socket() as usize,
            SOL_SOCKET,
            SO_EXCLUSIVEADDRUSE,
            std::ptr::from_ref(&enabled).cast::<u8>(),
            std::mem::size_of::<i32>() as i32,
        )
    };
    if status == SOCKET_ERROR {
        return Err(io::Error::last_os_error());
    }
    socket.bind((Ipv4Addr::LOCALHOST, port).into())?;
    socket.listen(LISTEN_BACKLOG)
}
