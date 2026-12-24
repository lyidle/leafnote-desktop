//! Read at most one small catalog, only on demand. The network origin is fixed.
use super::*;
use std::{
    fs::File,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
};

const URL: &str =
    "https://raw.githubusercontent.com/lyidle/leafnote-desktop/main/plugins/catalog.tsv";

fn read(input: impl Read, local: bool) -> Result<Vec<Plugin>> {
    let mut bytes = Vec::new();
    input.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    parse(std::str::from_utf8(&bytes)?, local)
}

pub fn load(path: Option<PathBuf>) -> Result<Vec<Plugin>> {
    if let Some(path) = path {
        ensure!(path.is_file());
        return read(File::open(path)?, true);
    }
    #[cfg(windows)]
    let mut curl = {
        use std::os::windows::process::CommandExt;
        let dir = std::env::var_os("SystemRoot").ok_or_else(|| anyhow::anyhow!("SystemRoot"))?;
        let mut cmd = Command::new(PathBuf::from(dir).join("System32/curl.exe"));
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut curl = Command::new("/usr/bin/curl");
    let mut child = curl
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--max-time",
            "12",
            "--max-filesize",
            &LIMIT.to_string(),
            "--url",
            URL,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = read(child.stdout.take().expect("piped stdout"), false);
    ensure!(child.wait()?.success());
    result
}
