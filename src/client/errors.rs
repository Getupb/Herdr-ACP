use std::io;

use crate::protocol;
use crate::server::socket_paths::client_socket_path;

/// Errors that can occur during client operation.
#[derive(Debug)]
pub enum ClientError {
    /// Could not connect to the server's client socket.
    ConnectionFailed(io::Error),
    /// Server rejected our handshake.
    HandshakeRejected { version: u32, error: String },
    /// Server shut down.
    ServerShutdown { reason: Option<String> },
    /// Lost connection to the server.
    ConnectionLost(io::Error),
    /// Protocol error (framing, deserialization).
    Protocol(protocol::FramingError),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::ConnectionFailed(err) => {
                write!(
                    f,
                    "{}{err}",
                    crate::i18n::tr("failed to connect to server: ", "连接服务器失败：")
                )?;
                let path = client_socket_path();
                write!(
                    f,
                    "{}",
                    crate::i18n::tr(
                        "\nIs herdr server running? Start it with `herdr server`.",
                        "\n请确认 Herdr 服务器是否正在运行；可用 `herdr server` 启动。"
                    )
                )?;
                write!(
                    f,
                    "{}{}",
                    crate::i18n::tr("\nSocket path: ", "\n套接字路径："),
                    path.display()
                )
            }
            ClientError::HandshakeRejected { version, error } => {
                if crate::i18n::is_zh() {
                    write!(f, "服务器拒绝了握手（版本 {version}）：{error}")
                } else {
                    write!(f, "server rejected handshake (version {version}): {error}")
                }
            }
            ClientError::ServerShutdown { reason } => {
                match reason.as_deref() {
                    Some("detached") => {
                        if let Ok(reattach_command) =
                            std::env::var(crate::remote::REATTACH_COMMAND_ENV_VAR)
                        {
                            f.write_str(crate::i18n::tr(
                                "detached from remote server",
                                "已从远程服务器分离",
                            ))?;
                            write!(
                                f,
                                "{}`{reattach_command}`{}",
                                crate::i18n::tr("\nRun ", "\n运行 "),
                                crate::i18n::tr(" to reattach", " 以重新连接")
                            )?;
                        } else {
                            f.write_str(crate::i18n::tr("detached from server", "已从服务器分离"))?;
                            write!(
                                f,
                                "{}`{}`{}",
                                crate::i18n::tr("\nRun ", "\n运行 "),
                                crate::session::local_attach_command(),
                                crate::i18n::tr(" to reattach", " 以重新连接")
                            )?;
                        }
                    }
                    _ => {
                        f.write_str(crate::i18n::tr("server shut down", "服务器已关闭"))?;
                        if let Some(reason) = reason {
                            write!(f, ": {reason}")?;
                        }
                    }
                }
                Ok(())
            }
            ClientError::ConnectionLost(err) => {
                if let Ok(reattach_command) = std::env::var(crate::remote::REATTACH_COMMAND_ENV_VAR)
                {
                    write!(
                        f,
                        "{}{err}",
                        crate::i18n::tr(
                            "lost connection to remote Herdr: ",
                            "与远程 Herdr 的连接已断开："
                        )
                    )?;
                    f.write_str(crate::i18n::tr("\nIf the remote server survived the SSH or network drop, its panes may still be running.", "\n如果只是 SSH 或网络中断，远程服务器上的窗格可能仍在运行。"))?;
                    write!(
                        f,
                        "{}`{reattach_command}`{}",
                        crate::i18n::tr("\nRun ", "\n运行 "),
                        crate::i18n::tr(" to reattach", " 以重新连接")
                    )
                } else {
                    write!(
                        f,
                        "{}{err}",
                        crate::i18n::tr("lost connection to server: ", "与服务器的连接已断开：")
                    )
                }
            }
            ClientError::Protocol(err) => write!(
                f,
                "{}{err}",
                crate::i18n::tr("protocol error: ", "协议错误：")
            ),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ClientError::ConnectionFailed(err) => Some(err),
            ClientError::ConnectionLost(err) => Some(err),
            ClientError::Protocol(err) => Some(err),
            _ => None,
        }
    }
}

impl From<protocol::FramingError> for ClientError {
    fn from(err: protocol::FramingError) -> Self {
        match err {
            protocol::FramingError::UnexpectedEof => ClientError::ConnectionLost(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                crate::i18n::tr("server closed connection", "服务器已关闭连接"),
            )),
            protocol::FramingError::Io(err) => ClientError::ConnectionLost(err),
            err => ClientError::Protocol(err),
        }
    }
}
