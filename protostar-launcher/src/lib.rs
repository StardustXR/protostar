#[cfg(feature = "systemd_launching")]
mod systemd_launching;
use std::{
	os::unix::process::CommandExt as _,
	process::{Command, Stdio},
};

use nix::unistd::{ForkResult, setsid};

pub async fn launch(
	exec: impl IntoIterator<Item = &str>,
	connection_env: impl IntoIterator<Item = (String, String)> + Send + Sync + 'static,
) {
	#[cfg(feature = "systemd_launching")]
	if std::env::var_os("PROTOSTAR_FORCE_DOUBLE_FORK").is_some_and(|v| v == "1") {
		double_fork_launch(exec, connection_env).await;
	} else {
		let conn = zbus::connection::Connection::session().await.ok();
		let systemd_proxy = if let Some(conn) = conn.as_ref() {
			zbus_systemd::systemd1::ManagerProxy::new(conn).await.ok()
		} else {
			None
		};
		if let Some(systemd) = systemd_proxy {
			crate::systemd_launching::launch_systemd(&systemd, exec, connection_env).await;
		} else {
			double_fork_launch(exec, connection_env).await;
		}
	};
	#[cfg(not(feature = "systemd_launching"))]
	{
		double_fork_launch(exec, connection_env).await;
	}
}
async fn double_fork_launch(
	exec: impl IntoIterator<Item = &str>,
	connection_env: impl IntoIterator<Item = (String, String)>,
) {
	let mut exec = exec.into_iter();
	let Some(bin) = exec.next() else { return };
	unsafe {
		let _ = Command::new(bin)
			.args(exec)
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.envs(connection_env)
			.pre_exec(|| {
				setsid()?;
				match nix::unistd::fork()? {
					ForkResult::Parent { .. } => nix::libc::_exit(0),
					ForkResult::Child => Ok(()),
				}
			})
			.spawn()
			.expect("Failed to start child process")
			.wait();
	}
}
