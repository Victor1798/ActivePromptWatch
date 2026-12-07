use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Parser;
use portable_pty::{
    Child, CommandBuilder, MasterPty, PtySize, native_pty_system,
};

#[derive(Debug, Parser)]
#[command(
    name = "activepromptwatch",
    version,
    about = "Observa una sesión interactiva y avisa ante pausas o al terminar"
)]
struct Cli {
    /// Segundos sin salida ni entrada antes de avisar de una posible pausa.
    #[arg(
        long,
        short = 'i',
        default_value_t = 90,
        value_name = "SEGUNDOS",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    idle: u64,

    /// Segundos de silencio tras reconocer texto típico de un prompt.
    #[arg(
        long,
        default_value_t = 5,
        value_name = "SEGUNDOS",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    prompt_grace: u64,

    /// Desactiva el sonido; el aviso seguirá apareciendo en la terminal.
    #[arg(long)]
    no_bell: bool,

    /// Comando y argumentos. Deben ir después de `--`.
    #[arg(last = true, required = true, num_args = 1.., value_name = "COMANDO")]
    command: Vec<OsString>,
}

#[derive(Debug)]
enum Activity {
    Output { prompt_hint: bool },
    Input,
}

struct RawModeGuard;

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("activepromptwatch: {error:#}");
            1
        }
    };

    // `run` has returned, so RawModeGuard has restored the terminal first.
    std::process::exit(code as i32);
}

fn run() -> Result<u32> {
    let cli = Cli::parse();
    let program = cli
        .command
        .first()
        .context("falta el comando después de `--`")?;

    let (columns, rows) = crossterm::terminal::size()
        .context("se necesita una terminal interactiva para ejecutar el comando")?;
    let pty_size = PtySize {
        rows: rows.max(1),
        cols: columns.max(1),
        pixel_width: 0,
        pixel_height: 0,
    };

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(pty_size)
        .context("no se pudo crear la pseudo-terminal")?;
    let reader = pair
        .master
        .try_clone_reader()
        .context("no se pudo abrir la salida de la pseudo-terminal")?;
    let writer = pair
        .master
        .take_writer()
        .context("no se pudo abrir la entrada de la pseudo-terminal")?;

    crossterm::terminal::enable_raw_mode()
        .context("no se pudo activar el modo interactivo de la terminal")?;
    let _raw_mode = RawModeGuard;

    let mut child_command = CommandBuilder::new(program.clone());
    for argument in cli.command.iter().skip(1) {
        child_command.arg(argument.clone());
    }
    if std::env::var_os("TERM").is_none() {
        child_command.env("TERM", "xterm-256color");
    }

    let mut child = pair
        .slave
        .spawn_command(child_command)
        .with_context(|| format!("no se pudo iniciar {:?}", program))?;
    drop(pair.slave);

    let (sender, receiver) = mpsc::channel();
    spawn_output_forwarder(reader, sender.clone())?;
    spawn_input_forwarder(writer, sender)?;

    monitor(
        &mut *child,
        &*pair.master,
        &receiver,
        pty_size,
        Duration::from_secs(cli.idle),
        Duration::from_secs(cli.prompt_grace),
        !cli.no_bell,
    )
}

fn spawn_output_forwarder(
    mut reader: Box<dyn Read + Send>,
    sender: Sender<Activity>,
) -> io::Result<()> {
    thread::Builder::new()
        .name("activepromptwatch-output".to_owned())
        .spawn(move || {
            let mut stdout = io::stdout();
            let mut buffer = [0_u8; 4096];
            let mut recent_output = String::new();

            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(length) => {
                        if stdout
                            .write_all(&buffer[..length])
                            .and_then(|()| stdout.flush())
                            .is_err()
                        {
                            break;
                        }

                        recent_output.push_str(&String::from_utf8_lossy(&buffer[..length]));
                        if recent_output.len() > 2048 {
                            let keep_from = recent_output.len() - 1024;
                            let boundary = recent_output
                                .char_indices()
                                .find(|(index, _)| *index >= keep_from)
                                .map(|(index, _)| index)
                                .unwrap_or(0);
                            recent_output.drain(..boundary);
                        }

                        let prompt_hint = looks_like_prompt(&recent_output);
                        if sender.send(Activity::Output { prompt_hint }).is_err() {
                            break;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        })?;

    Ok(())
}

fn spawn_input_forwarder(
    mut writer: Box<dyn Write + Send>,
    sender: Sender<Activity>,
) -> io::Result<()> {
    thread::Builder::new()
        .name("activepromptwatch-input".to_owned())
        .spawn(move || {
            let mut stdin = io::stdin();
            let mut buffer = [0_u8; 256];

            loop {
                match stdin.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(length) => {
                        if writer
                            .write_all(&buffer[..length])
                            .and_then(|()| writer.flush())
                            .is_err()
                        {
                            break;
                        }
                        if sender.send(Activity::Input).is_err() {
                            break;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        })?;

    Ok(())
}

fn monitor(
    child: &mut dyn Child,
    master: &dyn MasterPty,
    receiver: &Receiver<Activity>,
    mut pty_size: PtySize,
    idle_limit: Duration,
    prompt_grace: Duration,
    ring: bool,
) -> Result<u32> {
    let mut last_activity = Instant::now();
    let mut prompt_pending = false;
    let mut pause_already_alerted = false;

    loop {
        while let Ok(activity) = receiver.try_recv() {
            last_activity = Instant::now();
            pause_already_alerted = false;
            match activity {
                Activity::Output { prompt_hint } => prompt_pending = prompt_hint,
                Activity::Input => prompt_pending = false,
            }
        }

        if let Some(status) = child.try_wait().context("falló la espera del proceso")? {
            let completion = if status.success() {
                format!("proceso terminado con éxito (código {}).", status.exit_code())
            } else {
                format!("proceso terminado con error (código {}).", status.exit_code())
            };
            notify(&completion, ring)?;
            return Ok(status.exit_code());
        }

        if !pause_already_alerted {
            let quiet_for = last_activity.elapsed();
            let threshold = if prompt_pending {
                prompt_grace.min(idle_limit)
            } else {
                idle_limit
            };

            if quiet_for >= threshold {
                notify(
                    "posible espera de entrada o confirmación; revisa la sesión.",
                    ring,
                )?;
                pause_already_alerted = true;
            }
        }

        if let Ok((columns, rows)) = crossterm::terminal::size() {
            let current_size = PtySize {
                rows: rows.max(1),
                cols: columns.max(1),
                pixel_width: 0,
                pixel_height: 0,
            };
            if current_size != pty_size {
                master
                    .resize(current_size)
                    .context("no se pudo actualizar el tamaño de la pseudo-terminal")?;
                pty_size = current_size;
            }
        }

        thread::sleep(Duration::from_millis(100));
    }
}

fn looks_like_prompt(text: &str) -> bool {
    // Only inspect the current logical line. A prompt printed earlier in the
    // session must not make later, unrelated silence use the short grace.
    let current_line = text.rsplit(['\n', '\r']).next().unwrap_or(text);
    let lower = current_line.to_lowercase();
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

fn notify(message: &str, ring: bool) -> io::Result<()> {
    let mut stderr = io::stderr().lock();
    write!(stderr, "\r\n[ActivePromptWatch] {message}\r\n")?;
    stderr.flush()?;

    if ring {
        ring_bell();
    }
    Ok(())
}

#[cfg(windows)]
fn ring_bell() {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

    // If Windows cannot play a system sound, ask the terminal to ring its bell.
    let played = unsafe { MessageBeep(MB_ICONEXCLAMATION) };
    if played == 0 {
        let _ = io::stderr().write_all(b"\x07");
        let _ = io::stderr().flush();
    }
}

#[cfg(not(windows))]
fn ring_bell() {
    let _ = io::stderr().write_all(b"\x07");
    let _ = io::stderr().flush();
}
