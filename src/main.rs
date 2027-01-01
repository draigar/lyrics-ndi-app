#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::io::{self, Read};
use std::time::Duration;

use clap::{Args, Parser, Subcommand};
use lyrics_ndi::exporter;
use lyrics_ndi::ndi::{DEFAULT_SENDER_GROUP, DEFAULT_SENDER_NAME, NdiApi, NdiSender, NdiStatus};
use lyrics_ndi::renderer::{FrameRenderer, RenderSettings};
use lyrics_ndi::sorter::{Card, SortSettings, StyledCard, sort_lyrics};
use lyrics_ndi::ui;

#[derive(Parser, Debug)]
#[command(
    name = "lyrics-ndi",
    about = "Sort worship lyrics into two-line lower-third cards and send over NDI"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// Input file path (or '-' for stdin). When given without a subcommand, prints numbered cards.
    #[arg(value_name = "FILE")]
    file: Option<String>,

    /// Maximum display width per line
    #[arg(long, default_value_t = 44)]
    chars: usize,

    /// Strip inline chord tokens like [G] and (G/B)
    #[arg(long)]
    chords: bool,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Print sorted cards separated by blank lines
    Sort(SortArgs),
    /// Print numbered cards with section labels
    Cards(SortArgs),
    /// Run the NDI sender spike (probes NDI SDK, renders a test frame, reports status)
    NdiSpike,
}

#[derive(Args, Debug)]
struct SortArgs {
    /// Input file path, or '-' for stdin
    #[arg(default_value = "-")]
    file: String,

    /// Maximum display width per line
    #[arg(long, default_value_t = 44)]
    chars: usize,

    /// Strip inline chord tokens like [G] and (G/B)
    #[arg(long)]
    chords: bool,
}

fn read_input(path: &str) -> io::Result<String> {
    if path == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        Ok(buf)
    } else {
        fs::read_to_string(path)
    }
}

fn run_sort_cmd(file: &str, chars: usize, chords: bool, numbered_output: bool) -> io::Result<()> {
    let raw = read_input(file)?;
    let settings = SortSettings {
        chars_per_line: chars,
        strip_chords: chords,
        ..Default::default()
    };
    let cards = sort_lyrics(&raw, &settings);
    let output = if numbered_output {
        exporter::numbered(&cards)
    } else {
        exporter::plain(&cards)
    };
    print!("{output}");
    Ok(())
}

#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn attach_parent_console_if_cli() {
    if std::env::args_os().len() > 1 {
        unsafe extern "system" {
            fn AttachConsole(dw_process_id: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn main() {
    #[cfg(all(target_os = "windows", not(debug_assertions)))]
    attach_parent_console_if_cli();

    let cli = Cli::parse();

    let result = match cli.command {
        Some(Command::Sort(args)) => run_sort_cmd(&args.file, args.chars, args.chords, false),
        Some(Command::Cards(args)) => run_sort_cmd(&args.file, args.chars, args.chords, true),
        Some(Command::NdiSpike) => {
            let mut renderer = FrameRenderer::new();
            let mut buf = Vec::new();
            let settings = RenderSettings::default();
            let sample = Card {
                label: Some("Chorus".into()),
                lines: vec![
                    "How great is our God, sing with me".into(),
                    "How great is our God, and all will see".into(),
                ],
            };
            renderer.render_card(Some(&sample), &settings, &mut buf);
            println!(
                "Rendered {} bytes (font: {})",
                buf.len(),
                renderer.font_source()
            );
            let sender = NdiSender::start(settings.clone());
            sender.update(Some(StyledCard::plain(sample)), settings);
            println!("Status: {}", sender.status().summary());
            println!("Tally live: {}", sender.tally());
            if matches!(sender.status(), NdiStatus::Active { .. }) {
                std::thread::sleep(Duration::from_millis(1200));
                if let Ok(api) = NdiApi::probe() {
                    let sources = api.discover_sources(
                        Some(DEFAULT_SENDER_GROUP),
                        Duration::from_secs(2),
                    );
                    if sources.is_empty() {
                        println!(
                            "Discovery ({DEFAULT_SENDER_GROUP}): no sources found within 2s"
                        );
                    } else {
                        println!("Discovery ({DEFAULT_SENDER_GROUP}):");
                        for (name, url) in &sources {
                            println!("  - {name} ({url})");
                        }
                        let found = sources
                            .iter()
                            .any(|(name, _)| name.contains(DEFAULT_SENDER_NAME));
                        println!("Found \"{DEFAULT_SENDER_NAME}\": {found}");
                    }
                }
            }
            Ok(())
        }
        None => {
            if let Some(file) = cli.file {
                run_sort_cmd(&file, cli.chars, cli.chords, true)
            } else {
                if let Err(err) = ui::run_gui(None) {
                    eprintln!("GUI error: {err}");
                    std::process::exit(1);
                }
                Ok(())
            }
        }
    };

    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}
