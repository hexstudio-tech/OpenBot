//! What this computer is made of, to suggest models that fit in it.
use crate::{
    api::{ApiError, ApiResult},
    app::Shared,
    system,
};
use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct Hardware {
    #[serde(default)]
    pub cpu: String,
    #[serde(default)]
    pub gpu: String,
    /// "nvidia", "amd", "intel", "apple", or empty without a graphics card that helps.
    #[serde(default)]
    pub maker: String,
    /// Gigabytes.
    pub ram: f64,
    pub vram: f64,
    #[serde(default)]
    pub disk: f64,
}

async fn output(program: &str, args: &[&str]) -> Option<String> {
    let run = system::command(program).args(args).output();
    let output = tokio::time::timeout(Duration::from_secs(60), run).await.ok()?.ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn gb(bytes: f64) -> f64 {
    (bytes / (1u64 << 30) as f64 * 10.0).round() / 10.0
}

/// The graphics card with the most memory: name and megabytes, as `nvidia-smi` writes them.
fn best_card(list: &str) -> Option<(String, f64)> {
    let cards = list.lines().filter_map(|line| {
        let (name, memory) = line.rsplit_once(',')?;
        Some((name.trim().to_string(), memory.trim().parse::<f64>().ok()?))
    });
    cards.max_by(|a, b| a.1.total_cmp(&b.1))
}

pub async fn detect(dir: &Path) -> Hardware {
    let mut found = match std::env::consts::OS {
        "macos" => mac().await,
        "windows" => windows().await,
        _ => linux(),
    };
    let query = ["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"];
    if let Some((name, memory)) = output("nvidia-smi", &query).await.and_then(|list| best_card(&list)) {
        (found.gpu, found.maker, found.vram) = (name, "nvidia".into(), gb(memory * 1_048_576.0));
    }
    found.disk = free_space(dir).await.map_or(0.0, |bytes| gb(bytes as f64));
    found
}

fn linux() -> Hardware {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let field = |text: &str, name: &str| {
        let line = text.lines().find(|l| l.starts_with(name))?;
        Some(line.split_once(':')?.1.trim().to_string())
    };
    let memory = field(&read("/proc/meminfo"), "MemTotal").unwrap_or_default();
    let kilobytes: f64 = memory.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0.0);
    let info = read("/proc/cpuinfo");
    let mut found = Hardware {
        // ARM has no processor name there: at most the name of the board, as on a Raspberry Pi
        cpu: field(&info, "model name")
            .or_else(|| field(&info, "Model"))
            .unwrap_or_else(|| format!("Processore {}", std::env::consts::ARCH)),
        ram: gb(kilobytes * 1024.0),
        ..Default::default()
    };
    for card in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let bytes = read(&card.path().join("device/mem_info_vram_total").to_string_lossy());
        let vram = gb(bytes.trim().parse().unwrap_or(0.0));
        // the graphics inside a processor borrows the RAM and has almost nothing of its own
        if vram >= 3.0 && vram > found.vram {
            (found.gpu, found.maker, found.vram) = ("Scheda AMD".into(), "amd".into(), vram);
        }
    }
    found
}

async fn mac() -> Hardware {
    let read = async |name: &str| output("sysctl", &["-n", name]).await.unwrap_or_default();
    let cpu = read("machdep.cpu.brand_string").await;
    let ram = gb(read("hw.memsize").await.parse().unwrap_or(0.0));
    let apple = cpu.starts_with("Apple");
    // the memory is shared; macOS leaves about two thirds of it to the graphics
    let (gpu, maker, vram) =
        if apple { (cpu.clone(), "apple", (ram * 6.7).round() / 10.0) } else { (String::new(), "", 0.0) };
    Hardware { cpu, gpu, maker: maker.into(), ram, vram, disk: 0.0 }
}

async fn windows() -> Hardware {
    // the registry and .NET answer at once, while WMI can take longer than the wait on a busy computer;
    // for the memory of a card WMI also stops at 4 GB
    let script = r"$c = (Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0').ProcessorNameString
        Add-Type -AssemblyName Microsoft.VisualBasic
        $m = (New-Object Microsoft.VisualBasic.Devices.ComputerInfo).TotalPhysicalMemory
        $g = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue |
            Where-Object { $_.'HardwareInformation.qwMemorySize' } | Sort-Object 'HardwareInformation.qwMemorySize' | Select-Object -Last 1
        @{ cpu = $c; ram = $m; gpu = $g.DriverDesc; vram = $g.'HardwareInformation.qwMemorySize' } | ConvertTo-Json";
    let text = output("powershell", &["-NoProfile", "-NonInteractive", "-Command", script]).await.unwrap_or_default();
    let answer: Value = serde_json::from_str(&text).unwrap_or_default();
    let text = |name: &str| answer[name].as_str().unwrap_or("").trim().to_string();
    let (name, vram) = (text("gpu"), gb(answer["vram"].as_f64().unwrap_or(0.0)));
    let maker = if name.contains("AMD") || name.contains("Radeon") { "amd" } else { "intel" };
    let (gpu, maker, vram) = if vram >= 3.0 { (name, maker, vram) } else { (String::new(), "", 0.0) };
    Hardware {
        cpu: text("cpu"),
        gpu,
        maker: maker.into(),
        ram: gb(answer["ram"].as_f64().unwrap_or(0.0)),
        vram,
        disk: 0.0,
    }
}

/// Bytes left on the disk with RustDot's data.
pub async fn free_space(dir: &Path) -> Option<u64> {
    let path = dir.to_string_lossy();
    if cfg!(windows) {
        let drive = path.trim_start_matches(r"\\?\").chars().next().filter(char::is_ascii_alphabetic)?;
        let script = format!("(Get-PSDrive {drive}).Free");
        return output("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script]).await?.parse().ok();
    }
    let table = output("df", &["-Pk", &path]).await?;
    Some(table.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()? * 1024)
}

/// What was found, and what the owner wrote instead.
pub async fn read(State(app): State<Shared>) -> ApiResult {
    let chosen = app.db.setting("hardware")?.and_then(|text| serde_json::from_str::<Value>(&text).ok());
    Ok(Json(json!({ "found": detect(&app.dir).await, "chosen": chosen })))
}

/// Nothing means "what you found".
pub async fn save(State(app): State<Shared>, Json(chosen): Json<Option<Hardware>>) -> ApiResult {
    match chosen {
        None => drop(app.db.exec("DELETE FROM settings WHERE key = 'hardware'", [])?),
        Some(h) if (1.0..=4096.0).contains(&h.ram) && (0.0..=4096.0).contains(&h.vram) => {
            app.db.set_setting("hardware", &serde_json::to_string(&h)?)?;
        }
        Some(_) => return Err(ApiError::bad("Scrivi la memoria in GB, per esempio 16")),
    }
    Ok(Json(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn this_computer_is_recognised() {
        let found = detect(&std::env::temp_dir()).await;
        assert!(found.ram > 1.0 && found.disk > 0.0 && !found.cpu.is_empty(), "{found:?}");
    }

    #[test]
    fn the_largest_card_counts() {
        let list = "NVIDIA GeForce GT 1030, 2048\nNVIDIA GeForce RTX 4060, 8188\n";
        assert_eq!(best_card(list), Some(("NVIDIA GeForce RTX 4060".into(), 8188.0)));
        assert_eq!(best_card(""), None);
    }
}
