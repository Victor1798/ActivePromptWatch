use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;

#[derive(Debug, Parser)]
#[command(
    name = "activepromptwatch",
    version,
    about = "Auxiliar de monitoreo para la integración de PowerShell"
)]
struct AgentArgs {
    /// Segundos sin cambios visibles antes de avisar de una posible pausa.
    #[arg(
        long,
        hide = true,
        default_value_t = 120,
        value_name = "SEGUNDOS",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    idle: u64,

    /// Segundos de silencio tras reconocer texto típico de un prompt.
    #[arg(
        long,
        hide = true,
        default_value_t = 5,
        value_name = "SEGUNDOS",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    prompt_grace: u64,

    /// Archivo de estado compartido con el módulo PowerShell.
    #[arg(long, hide = true, value_name = "STATE_FILE")]
    agent_state: PathBuf,

    /// PID del proceso PowerShell propietario del comando.
    #[arg(long, hide = true, value_name = "PID")]
    shell_pid: u32,

    /// No avisar de finalización para comandos más cortos que este valor.
    #[arg(
        long,
        hide = true,
        default_value_t = 15,
        value_name = "SEGUNDOS",
        value_parser = clap::value_parser!(u64)
    )]
    min_duration: u64,
}

fn main() {
    run();
}

fn run() {
    let args = AgentArgs::parse();
    watch_power_shell_command(
        &args.agent_state,
        Duration::from_secs(args.idle),
        Duration::from_secs(args.prompt_grace),
        Duration::from_secs(args.min_duration),
        args.shell_pid,
    );
}

fn watch_power_shell_command(
    state_file: &Path,
    idle_limit: Duration,
    prompt_grace: Duration,
    min_duration: Duration,
    shell_pid: u32,
) {
    let started = Instant::now();
    let mut last_activity = Instant::now();
    let mut last_snapshot = console_snapshot();
    let mut can_observe_console = last_snapshot.is_some();
    let mut prompt_pending = last_snapshot
        .as_ref()
        .is_some_and(|snapshot| looks_like_prompt(&snapshot.prompt_context));
    let mut pause_already_alerted = false;

    loop {
        if !parent_process_is_running(shell_pid) {
            let _ = fs::remove_file(state_file);
            return;
        }

        if let Some(exit_code) = read_completed_state(state_file) {
            if started.elapsed() >= min_duration {
                play_system_sound(if exit_code == 0 { 0x0000 } else { 0x0010 });
            }
            let _ = fs::remove_file(state_file);
            return;
        }

        if let Some(snapshot) = console_snapshot() {
            can_observe_console = true;
            if last_snapshot.as_ref() != Some(&snapshot) {
                last_activity = Instant::now();
                pause_already_alerted = false;
            }
            prompt_pending = looks_like_prompt(&snapshot.prompt_context);
            last_snapshot = Some(snapshot);
        }

        if can_observe_console && !pause_already_alerted {
            let threshold = if prompt_pending {
                prompt_grace.min(idle_limit)
            } else {
                idle_limit
            };
            if last_activity.elapsed() >= threshold {
                ring_bell();
                pause_already_alerted = true;
            }
        }

        thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(windows)]
fn parent_process_is_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if process.is_null() {
        return false;
    }
    let running = unsafe { WaitForSingleObject(process, 0) } == WAIT_TIMEOUT;
    unsafe {
        let _ = CloseHandle(process);
    }
    running
}

#[cfg(not(windows))]
fn parent_process_is_running(_pid: u32) -> bool {
    true
}

fn read_completed_state(path: &Path) -> Option<i32> {
    let state = fs::read_to_string(path).ok()?;
    let mut parts = state.trim().split('\t');
    if parts.next()? != "DONE" {
        return None;
    }
    parts.next()?.parse().ok()
}

#[derive(Debug, PartialEq, Eq)]
struct ConsoleSnapshot {
    display: String,
    prompt_context: String,
}

#[cfg(windows)]
fn console_snapshot() -> Option<ConsoleSnapshot> {
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo, GetStdHandle,
        ReadConsoleOutputCharacterW, STD_OUTPUT_HANDLE,
    };

    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if output.is_null() {
        return None;
    }

    let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
    if unsafe { GetConsoleScreenBufferInfo(output, &mut info) } == 0 {
        return None;
    }

    let left = info.srWindow.Left;
    let top = info.srWindow.Top;
    let width = (i32::from(info.srWindow.Right) - i32::from(left) + 1) as usize;
    let height = (i32::from(info.srWindow.Bottom) - i32::from(top) + 1) as usize;
    if width == 0 || height == 0 || width.saturating_mul(height) > 200_000 {
        return None;
    }

    let mut display = String::with_capacity(width.saturating_mul(height));
    let mut prompt_lines = Vec::with_capacity(2);
    for row in 0..height {
        let y = top + row as i16;
        let mut chars = vec![0_u16; width];
        let mut chars_read = 0_u32;
        let ok = unsafe {
            ReadConsoleOutputCharacterW(
                output,
                chars.as_mut_ptr(),
                width as u32,
                COORD { X: left, Y: y },
                &mut chars_read,
            )
        };
        if ok == 0 {
            return None;
        }
        chars.truncate(chars_read as usize);
        let line = String::from_utf16_lossy(&chars);
        display.push_str(&line);
        display.push('\n');

        if y == info.dwCursorPosition.Y || y == info.dwCursorPosition.Y.saturating_sub(1) {
            prompt_lines.push(line.trim_end().to_owned());
        }
    }

    display.push_str(&format!(
        "cursor:{}:{} window:{}:{}:{}:{}",
        info.dwCursorPosition.X,
        info.dwCursorPosition.Y,
        info.srWindow.Left,
        info.srWindow.Top,
        info.srWindow.Right,
        info.srWindow.Bottom
    ));

    Some(ConsoleSnapshot {
        display,
        prompt_context: prompt_lines.join("\n"),
    })
}

#[cfg(not(windows))]
fn console_snapshot() -> Option<ConsoleSnapshot> {
    None
}

fn looks_like_prompt(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "[y/n]",
        "(y/n)",
        "[yes/no]",
        "(yes/no)",
        "press enter",
        "press [enter]",
        "press return",
        "hit enter",
        "hit [enter]",
        "hit return",
        "press any key",
        "enter to continue",
        "do you want to continue",
        "are you sure",
        "continue?",
        "proceed?",
        "password:",
        "passphrase:",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

#[cfg(windows)]
fn ring_bell() {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

    if unsafe { MessageBeep(MB_ICONEXCLAMATION) } == 0 {
        let _ = io::stderr().write_all(b"\x07");
        let _ = io::stderr().flush();
    }
}

#[cfg(not(windows))]
fn ring_bell() {
    let _ = io::stderr().write_all(b"\x07");
    let _ = io::stderr().flush();
}

#[cfg(windows)]
fn play_system_sound(sound: u32) {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;

    if unsafe { MessageBeep(sound) } == 0 {
        ring_bell();
    }
}

#[cfg(not(windows))]
fn play_system_sound(_sound: u32) {
    ring_bell();
}
