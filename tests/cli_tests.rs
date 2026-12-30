use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_lyrics-ndi")
}

#[test]
fn cli_sort_from_file_and_stdin() {
    let file_out = Command::new(bin())
        .args(["sort", "tests/fixtures/chords.txt", "--chords", "--chars", "44"])
        .output()
        .expect("run sort from file");
    assert!(file_out.status.success());
    let stdout = String::from_utf8_lossy(&file_out.stdout);
    assert_eq!(
        stdout,
        "In Christ alone my hope is found\nHe is my light, my strength, my song\n\nThis Cornerstone, this solid ground\nFirm through the fiercest drought and storm\n"
    );

    let mut child = Command::new(bin())
        .args(["sort", "-", "--chords"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn sort stdin");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"[G]Amazing (G/B)grace\nHow sweet the sound\n")
        .unwrap();
    let stdin_out = child.wait_with_output().unwrap();
    assert!(stdin_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&stdin_out.stdout),
        "Amazing grace\nHow sweet the sound\n"
    );
}

#[test]
fn cli_cards_and_positional_file() {
    let out = Command::new(bin())
        .args(["cards", "tests/fixtures/messy.txt"])
        .output()
        .expect("run cards");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("1. [Verse 1]\n"));
    assert!(stdout.contains("[Pre-Chorus]"));
    assert!(stdout.contains("[Chorus]"));

    let pos_out = Command::new(bin())
        .arg("tests/fixtures/messy.txt")
        .output()
        .expect("run positional file");
    assert!(pos_out.status.success());
    assert_eq!(stdout, String::from_utf8_lossy(&pos_out.stdout));
}
