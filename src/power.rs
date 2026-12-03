//! Sleep. A computer that sleeps cannot hear a request from the internet, so there are two ways out:
//! this one does not fall asleep, or RustDot runs on a small one that is always on and wakes the big one.
use crate::{app::App, system};
use anyhow::{Context, Result, bail};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
#[cfg(not(windows))]
use std::{process::Stdio, time::Duration};
use tokio::{net::UdpSocket, process::Command, task::AbortHandle};

/// Applies the owner's choice. Ending the task lets the computer sleep again.
pub async fn keep_awake(app: &App, on: bool) -> Result<()> {
    let old = app.awake.lock().unwrap().take();
    if let Some(old) = old {
        old.abort();
    }
    if on {
        let task = hold().await?;
        *app.awake.lock().unwrap() = Some(task);
    }
    Ok(())
}

pub fn is_awake(app: &App) -> bool {
    app.awake.lock().unwrap().as_ref().is_some_and(|task| !task.is_finished())
}

#[cfg(not(windows))]
async fn hold() -> Result<AbortHandle> {
    let mut command = if cfg!(target_os = "macos") {
        let mut command = system::command("caffeinate");
        command.args(["-i", "-s", "-w", &std::process::id().to_string()]);
        command
    } else {
        let mut command = system::command("systemd-inhibit");
        command.args(["--what=sleep:idle", "--who=RustDot", "--why=Riceve richieste da fuori", "--mode=block"]);
        command.arg("cat"); // ends when its input does: together with RustDot, however it ends
        command
    };
    command.stdin(Stdio::piped());
    let mut child =
        command.stdout(Stdio::null()).stderr(Stdio::piped()).spawn().context("questo sistema non lo permette")?;
    let input = child.stdin.take(); // waiting would close it
    // a refusal arrives at once
    if let Ok(status) = tokio::time::timeout(Duration::from_millis(700), child.wait()).await {
        let mut text = String::new();
        if let Some(mut error) = child.stderr.take() {
            tokio::io::AsyncReadExt::read_to_string(&mut error, &mut text).await.ok();
        }
        bail!("il sistema non permette di restare sveglio ({}): {}", status?, text.trim());
    }
    let wait = async move {
        let _input = input;
        child.wait().await
    };
    Ok(tokio::spawn(wait).abort_handle())
}

#[cfg(windows)]
async fn hold() -> Result<AbortHandle> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM_REQUIRED: u32 = 1;
    // the request belongs to a thread and ends with it, so one thread waits as long as it is needed
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let (tell, told) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        // SAFETY: a plain system call that only takes flags
        let accepted = unsafe { SetThreadExecutionState(CONTINUOUS | SYSTEM_REQUIRED) } != 0;
        tell.send(accepted).ok();
        stopped.recv().ok(); // returns when `stop` is dropped
        unsafe { SetThreadExecutionState(CONTINUOUS) };
    });
    if !told.await.unwrap_or(false) {
        bail!("Windows non permette di restare sveglio");
    }
    let wait = async move {
        let _stop = stop;
        std::future::pending::<()>().await
    };
    Ok(tokio::spawn(wait).abort_handle())
}

pub fn parse_mac(text: &str) -> Result<[u8; 6]> {
    let parts: Vec<&str> = text.trim().split([':', '-']).collect();
    let bytes: Option<Vec<u8>> = parts.iter().map(|p| u8::from_str_radix(p, 16).ok()).collect();
    let mac: Option<[u8; 6]> = bytes.and_then(|b| b.try_into().ok());
    mac.filter(|m| *m != [0; 6]).context("l'indirizzo di rete ha questa forma: 00:11:22:33:44:55")
}

/// The network card of a computer of the home network that has just answered.
pub async fn find_mac(ip: Ipv4Addr) -> Option<String> {
    let text = if cfg!(target_os = "linux") {
        std::fs::read_to_string("/proc/net/arp").ok()?
    } else {
        let mut command: Command = system::command("arp");
        command.args(if cfg!(windows) {
            vec!["-a".into(), ip.to_string()]
        } else {
            vec!["-n".to_string(), ip.to_string()]
        });
        String::from_utf8_lossy(&command.output().await.ok()?.stdout).into_owned()
    };
    read_mac(&text, &ip.to_string())
}

fn read_mac(table: &str, ip: &str) -> Option<String> {
    let line = table.lines().find(|l| l.split([' ', '(', ')', '\t']).any(|word| word == ip))?;
    let mac = line.split_whitespace().find_map(|word| parse_mac(word).ok())?;
    Some(mac.map(|b| format!("{b:02x}")).join(":"))
}

/// The "magic packet" that a sleeping network card waits for.
pub async fn wake(mac: &str, ip: Option<Ipv4Addr>) -> Result<()> {
    let mac = parse_mac(mac)?;
    let packet = [[0xff; 6].as_slice(), &mac.repeat(16)].concat();
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    socket.set_broadcast(true)?;
    // the home network too: with more than one network the general address may take the wrong one
    let near = ip.map(|ip| Ipv4Addr::new(ip.octets()[0], ip.octets()[1], ip.octets()[2], 255));
    let mut sent = false;
    for to in [Some(Ipv4Addr::BROADCAST), near].into_iter().flatten() {
        sent |= socket.send_to(&packet, SocketAddr::new(IpAddr::V4(to), 9)).await.is_ok();
    }
    if !sent {
        bail!("non riesco a mandare il segnale di risveglio sulla rete");
    }
    Ok(())
}

/// The address of a computer at home, when the model runs there.
pub fn home_address(url: &str) -> Option<Ipv4Addr> {
    let ip: Ipv4Addr = reqwest::Url::parse(url).ok()?.host_str()?.parse().ok()?;
    ip.is_private().then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_cards_are_found_in_every_system() {
        let linux = "IP address       HW type     Flags       HW address            Mask     Device\n\
                     192.168.1.2      0x1         0x0         00:00:00:00:00:00     *        eth0\n\
                     192.168.1.20     0x1         0x2         3c:7c:3f:1a:2b:0d     *        eth0";
        let mac = "? (192.168.1.20) at 3c:7c:3f:1a:2b:d on en0 ifscope [ethernet]";
        let windows = "\r\n  192.168.1.20          3c-7c-3f-1a-2b-0d     dinamico\r\n";
        for table in [linux, mac, windows] {
            assert_eq!(read_mac(table, "192.168.1.20").as_deref(), Some("3c:7c:3f:1a:2b:0d"));
        }
        assert_eq!(read_mac(linux, "192.168.1.2"), None);
        assert!(parse_mac("ciao").is_err() && parse_mac("00:11:22:33:44").is_err());
        assert_eq!(home_address("http://192.168.1.20:8000"), Some(Ipv4Addr::new(192, 168, 1, 20)));
        assert_eq!(home_address("http://127.0.0.1:8000"), None);
    }
}
