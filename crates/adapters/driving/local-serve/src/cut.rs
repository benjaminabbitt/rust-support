//! A connection a switch can cut.
//!
//! tonic's graceful shutdown waits for every open call, however long, and has
//! no way to end the connections still open when a grace runs out. Every
//! accepted socket is wrapped here, so that one flip of a shared switch makes
//! each of them fail its next read or write: hyper then ends the connection
//! and drops the calls in it, services and all.

use std::future::Future;
use std::io;
use std::pin::Pin;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tonic::codegen::{Context, Poll};
use tonic::transport::server::{Connected, TcpConnectInfo};

/// The switch: `true` once connections are to be cut.
pub(crate) type Switch = watch::Sender<bool>;

/// A TCP stream that fails once its switch is flipped.
pub(crate) struct Cuttable {
    io: TcpStream,
    flipped: Pin<Box<dyn Future<Output = ()> + Send>>,
    cut: bool,
}

impl Cuttable {
    /// `io`, cut when `switch` is flipped.
    pub(crate) fn new(io: TcpStream, mut switch: watch::Receiver<bool>) -> Cuttable {
        Cuttable {
            io,
            flipped: Box::pin(async move {
                // A closed switch is a flipped one: nothing is left to hold it.
                let _ = switch.wait_for(|cut| *cut).await;
            }),
            cut: false,
        }
    }

    /// Whether the switch is flipped; registers the caller to be woken when it is.
    fn is_cut(&mut self, cx: &mut Context<'_>) -> bool {
        if !self.cut && self.flipped.as_mut().poll(cx).is_ready() {
            self.cut = true;
        }
        self.cut
    }
}

fn aborted<T>() -> Poll<io::Result<T>> {
    Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()))
}

impl Connected for Cuttable {
    type ConnectInfo = TcpConnectInfo;

    fn connect_info(&self) -> TcpConnectInfo {
        self.io.connect_info()
    }
}

impl AsyncRead for Cuttable {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.is_cut(cx) {
            return aborted();
        }
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for Cuttable {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.is_cut(cx) {
            return aborted();
        }
        Pin::new(&mut self.io).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.is_cut(cx) {
            return aborted();
        }
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
#[path = "cut.test.rs"]
mod tests;
