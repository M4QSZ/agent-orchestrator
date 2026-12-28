//! Native OS local OCR fallback (`$0` vision tokens, inspired by Open-Skydive).
//!
//! When UI Automation / Accessibility returns very few controls (Canvas, Electron/CEF
//! without a11y, games, RDP, PDFs), local OS OCR extracts visible text bounding boxes
//! as synthetic `UiControlNode` entries (`control_type = "OcrText"`) so `pc_act("#id")`
//! can click them directly without cloud vision round-trips.

use std::path::PathBuf;
use std::process::Command;

use base64::Engine as _;

use super::{ScreenCapture, UiControlNode, capture_screen_opt_quiet, map_image_to_screen};

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Parses TSV rows (`text\tx\ty\tw\th` in captured image pixels) into screen-space `UiControlNode`s.
pub fn parse_ocr_tsv(
    tsv: &str,
    cap: &ScreenCapture,
    start_id: usize,
    max_nodes: usize,
) -> Vec<UiControlNode> {
    let mut nodes = Vec::new();
    let mut next_id = start_id.max(1);
    for line in tsv.lines() {
        if nodes.len() >= max_nodes {
            break;
        }
        let mut parts = line.split('\t');
        let Some(text) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let (Ok(ix), Ok(iy), Ok(iw), Ok(ih)) = (
            parts.next().unwrap_or("").trim().parse::<f64>(),
            parts.next().unwrap_or("").trim().parse::<f64>(),
            parts.next().unwrap_or("").trim().parse::<f64>(),
            parts.next().unwrap_or("").trim().parse::<f64>(),
        ) else {
            continue;
        };
        if iw < 4.0 || ih < 4.0 {
            continue;
        }
        let (sx0, sy0) = map_image_to_screen(
            ix,
            iy,
            cap.image_width,
            cap.image_height,
            cap.screen_x,
            cap.screen_y,
            cap.screen_width,
            cap.screen_height,
        );
        let (sx1, sy1) = map_image_to_screen(
            ix + iw,
            iy + ih,
            cap.image_width,
            cap.image_height,
            cap.screen_x,
            cap.screen_y,
            cap.screen_width,
            cap.screen_height,
        );
        let width = (sx1 - sx0).max(1);
        let height = (sy1 - sy0).max(1);
        nodes.push(UiControlNode {
            id: next_id,
            control_type: "OcrText".into(),
            name: text.chars().take(72).collect(),
            automation_id: String::new(),
            x: sx0,
            y: sy0,
            width,
            height,
            cx: sx0 + width / 2,
            cy: sy0 + height / 2,
        });
        next_id += 1;
    }
    nodes
}

/// Runs local OS OCR over the current desktop screen (0 cloud tokens) and returns clickable nodes.
pub fn ocr_screen_nodes(start_id: usize, max_nodes: usize) -> Result<Vec<UiControlNode>, String> {
    let cap = capture_screen_opt_quiet(1600, 90, None)?;
    let jpeg_bytes = base64::engine::general_purpose::STANDARD
        .decode(&cap.base64_data)
        .map_err(|e| format!("OCR base64 decode failed: {e}"))?;
    let img = image::load_from_memory(&jpeg_bytes)
        .map_err(|e| format!("OCR image decode failed: {e}"))?;

    let tmp_path = std::env::temp_dir().join(format!(
        "cockpit_dive_ocr_{}_{}.png",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    img.save(&tmp_path)
        .map_err(|e| format!("OCR temp PNG write failed: {e}"))?;
    let _guard = TempFileGuard(tmp_path.clone());

    let tsv = run_os_ocr_tsv(&tmp_path)?;
    Ok(parse_ocr_tsv(&tsv, &cap, start_id, max_nodes))
}

#[cfg(target_os = "windows")]
fn run_os_ocr_tsv(image_path: &std::path::Path) -> Result<String, String> {
    use std::os::windows::process::CommandExt;

    let path_str = image_path.to_string_lossy().replace('\'', "''");
    let script = format!(
        r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
Function Await($op, $resType) {{
  $t = $asTaskGeneric.MakeGenericMethod($resType).Invoke($null, @($op))
  $t.Wait() | Out-Null
  return $t.Result
}}
[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime] | Out-Null
$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{path_str}')) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$dec = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bmp = Await ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if ($null -eq $engine) {{ exit 0 }}
$res = Await ($engine.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
foreach ($line in $res.Lines) {{
  if ($line.Words.Count -eq 0) {{ continue }}
  $x0 = 999999; $y0 = 999999; $x1 = 0; $y1 = 0
  foreach ($w in $line.Words) {{
    $r = $w.BoundingRect
    if ($r.X -lt $x0) {{ $x0 = $r.X }}
    if ($r.Y -lt $y0) {{ $y0 = $r.Y }}
    if (($r.X + $r.Width) -gt $x1) {{ $x1 = $r.X + $r.Width }}
    if (($r.Y + $r.Height) -gt $y1) {{ $y1 = $r.Y + $r.Height }}
  }}
  $clean = ($line.Text -replace "[\t\r\n]+", " ").Trim()
  if ($clean.Length -gt 0) {{
    Write-Output ("$clean`t" + [int]$x0 + "`t" + [int]$y0 + "`t" + [int]($x1 - $x0) + "`t" + [int]($y1 - $y0))
  }}
}}
"#
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("Windows OCR invocation failed: {e}"))?;
    if !out.status.success() {
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(not(target_os = "windows"))]
fn run_os_ocr_tsv(image_path: &std::path::Path) -> Result<String, String> {
    let Ok(out) = Command::new("tesseract")
        .args([image_path.to_string_lossy().as_ref(), "stdout", "--psm", "11", "tsv"])
        .output()
    else {
        return Ok(String::new());
    };
    if !out.status.success() {
        return Ok(String::new());
    }
    let mut rows = String::new();
    for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 12 && cols[0] == "5" && !cols[11].trim().is_empty() {
            let text = cols[11].trim().replace('\t', " ");
            rows.push_str(&format!("{text}\t{}\t{}\t{}\t{}\n", cols[6], cols[7], cols[8], cols[9]));
        }
    }
    Ok(rows)
}
