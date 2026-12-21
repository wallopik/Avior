//! Read-only Windows diagnostics. Never serialize JVM command lines or event XML.
use serde_json::{Value, json};

#[cfg(not(windows))]
pub fn snapshot() -> Value {
    json!({"status":"unsupported_platform","processes":[]})
}

#[cfg(windows)]
pub fn snapshot() -> Value {
    use std::{os::windows::process::CommandExt, process::Command};
    // Fixed script only. No user paths, keys or server input are interpolated.
    let result = Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        .creation_flags(0x08000000)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            SCRIPT,
        ])
        .output();
    result
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .filter(|v| v["processes"].is_array())
        .map(annotate)
        .unwrap_or_else(|| json!({"status":"unavailable","processes":[]}))
}

// PowerShell bridges CIM and Windows event logs without unsafe FFI in the client.
#[cfg(windows)]
const SCRIPT: &str = r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$games=@()
$unknown=0
$filter="Name='java.exe' OR Name='javaw.exe' OR Name='Minecraft.Windows.exe' OR Name='Minecraft.exe'"
foreach($p in Get-CimInstance Win32_Process -Filter $filter -OperationTimeoutSec 10){
    $bedrock=$p.Name -eq 'Minecraft.Windows.exe'
    if(!$bedrock -and !$p.CommandLine){$unknown++;continue}
    if(!$bedrock -and $p.CommandLine -notmatch 'net\.minecraft\.client\.|net\.minecraft\.launchwrapper\.Launch|KnotClient|--launchTarget[ ="]+(?:neo)?forgeclient|--gameDir\s+.+--assetsDir|org\.(?:prismlauncher|multimc)\.|com\.moonsworth\.lunar\.') {continue}
    $game=[ordered]@{pid=$p.ProcessId;image=$p.ExecutablePath;started=$null;module_status='unavailable';modules=@();history_status='unavailable';history=@();agent_paths=@()}
    foreach($match in [regex]::Matches($p.CommandLine,'(?i)-(?:javaagent|agentpath):(?:"([^"]+?\.(?:jar|dll))"|([^"=\s]+?\.(?:jar|dll))(?=["=\s]|$))')){
        $game.agent_paths+=($match.Groups[1].Value+$match.Groups[2].Value)
    }
    try{
        $proc=Get-Process -Id $p.ProcessId
        $start=$proc.StartTime
        if([Math]::Abs(($start-$p.CreationDate).TotalSeconds) -gt 1){$unknown++;continue}
        $game.started=$start.ToUniversalTime().ToString('o')
        $modules=@($proc.Modules)
        if(!$modules.Count){throw 'No modules'}
        $runtime=[IO.Path]::GetDirectoryName($p.ExecutablePath)+'\'
        $game.modules=@(foreach($mod in $modules){
            $path=$mod.FileName
            if(!$path){continue}
            $origin='external'
            if($path.StartsWith($env:windir+'\',[StringComparison]::OrdinalIgnoreCase)){$origin='windows'}
            elseif($path.StartsWith($runtime,[StringComparison]::OrdinalIgnoreCase)){$origin='runtime'}
            [ordered]@{path=$path;location=$origin}
        })
        $game.module_status='ok'
    }catch{}
    if($game.started){
        try{
            $id=[int]$p.ProcessId
            $ms=[long]([DateTime]::Now-$start).TotalMilliseconds
            $query="*[System[(EventID=7 or EventID=8) and TimeCreated[timediff(@SystemTime) <= $ms]]] and *[EventData[Data[@Name='ProcessId']='$id' or Data[@Name='TargetProcessId']='$id']]"
            $events=@(Get-WinEvent -LogName 'Microsoft-Windows-Sysmon/Operational' -FilterXPath $query -MaxEvents 301)
            $game.history=@(foreach($event in ($events | Select-Object -First 300)){
                $fields=@{}
                foreach($item in ([xml]$event.ToXml()).Event.EventData.Data){$fields[$item.Name]=$item.InnerText}
                if($event.TimeCreated -lt $start){continue}
                if($event.Id -eq 8 -and $fields.TargetImage -eq $p.ExecutablePath){
                    @{kind='remote_thread';source=$fields.SourceImage;utc=$fields.UtcTime;module=$fields.StartModule}
                }elseif($event.Id -eq 7 -and $fields.Image -eq $p.ExecutablePath){
                    @{kind='image_load';path=$fields.ImageLoaded;utc=$fields.UtcTime;signature=$fields.SignatureStatus}
                }
            })
            $game.history_status=if($events.Count -gt 300){'truncated'}else{'available'}
        }catch{if($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*'){$game.history_status='no_events'}}
    }
    $games+=$game
}
[ordered]@{status='ok';unclassified=$unknown;processes=$games} | ConvertTo-Json -Compress -Depth 7
"#;

#[cfg(all(test, windows))]
#[test]
fn windows_snapshot_parses() {
    let result = snapshot();
    assert_eq!(result["status"], "ok");
    assert!(result["processes"].is_array());
}

#[cfg(any(windows, test))]
fn annotate(mut snapshot: Value) -> Value {
    use std::collections::HashSet;
    for game in snapshot["processes"].as_array_mut().into_iter().flatten() {
        let mut external = 0;
        let mut threads = 0;
        let mut loaded = HashSet::new();
        for module in game["modules"].as_array().into_iter().flatten() {
            if module["location"] == "external" {
                external += 1;
            }
            if let Some(path) = module["path"].as_str() {
                loaded.insert(path.to_lowercase());
            }
        }
        let known = game["module_status"] == "ok";
        for event in game["history"].as_array_mut().into_iter().flatten() {
            if event["kind"] == "remote_thread" {
                threads += 1;
            }
            if known
                && event["kind"] == "image_load"
                && let Some(path) = event["path"].as_str()
            {
                event["in_snapshot"] = loaded.contains(&path.to_lowercase()).into();
            }
        }
        game["remote_thread_events"] = json!(threads);
        game["external_modules"] = if known { json!(external) } else { Value::Null };
    }
    snapshot
}

#[test]
fn distinguishes_history_from_current_modules() {
    let result = annotate(
        json!({"processes":[{"module_status":"ok","modules":[{"location":"external","path":"A.dll"}],
        "history":[{"kind":"image_load","path":"a.DLL"},{"kind":"image_load","path":"b.dll"},{"kind":"remote_thread"}]},
        {"module_status":"unavailable","history":[{"kind":"image_load","path":"b.dll"}]}]}),
    );
    let game = &result["processes"][0];
    assert_eq!(game["external_modules"], 1);
    assert_eq!(game["remote_thread_events"], 1);
    assert_eq!(game["history"][0]["in_snapshot"], true);
    assert_eq!(game["history"][1]["in_snapshot"], false);
    assert!(result["processes"][1]["history"][0]["in_snapshot"].is_null());
}
