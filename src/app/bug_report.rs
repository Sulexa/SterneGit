use std::process::Command;

use gpui_kit::{App, AppContext as _};
use url::Url;

use crate::git;

pub(crate) const REPORT_BUG: &str = "Report a bug on GitHub";
const NEW_ISSUE: &str = "https://github.com/Sulexa/SterneGit/issues/new";

#[derive(Debug)]
struct Versions {
    sternegit: String,
    system: String,
    git: Option<String>,
}

impl Versions {
    fn of_this_computer() -> Self {
        Self {
            sternegit: env!("CARGO_PKG_VERSION").to_owned(),
            system: format!("{} ({})", system_name(), std::env::consts::ARCH),
            git: git::installed_version(),
        }
    }

    fn report_url(&self) -> Url {
        Url::parse_with_params(NEW_ISSUE, [("labels", "bug"), ("body", self.body().as_str())])
            .expect("the new issue address is a valid URL")
    }

    fn body(&self) -> String {
        let git = self.git.as_deref().unwrap_or("not found");
        format!(
            "### Steps to reproduce\n\n1. \n\n### What you expected\n\n\n\n### What happened instead\n\n\n\n\
             ### Screenshot\n\nPaste or drag a screenshot of the problem here.\n\n\
             ### Versions\n\n- SterneGit: {}\n- System: {}\n- Git: {git}\n",
            self.sternegit, self.system
        )
    }
}

pub(crate) fn report_bug(cx: &mut App) {
    cx.spawn(async move |cx| {
        let url = cx.background_spawn(async { Versions::of_this_computer().report_url() }).await;
        cx.update(|cx| cx.open_url(url.as_str()));
    })
    .detach();
}

#[cfg(windows)]
fn system_name() -> String {
    said(Command::new("cmd").args(["/c", "ver"]))
        .as_deref()
        .and_then(windows_version)
        .map_or_else(|| "Windows".to_owned(), |version| format!("Windows {version}"))
}

#[cfg(target_os = "macos")]
fn system_name() -> String {
    said(Command::new("sw_vers").arg("-productVersion"))
        .map_or_else(|| "macOS".to_owned(), |version| format!("macOS {}", version.trim()))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .as_deref()
        .and_then(pretty_name)
        .map_or_else(|| std::env::consts::OS.to_owned(), str::to_owned)
}

#[cfg(any(windows, target_os = "macos"))]
fn said(command: &mut Command) -> Option<String> {
    git::without_console_window(command);
    let output = command.output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(any(windows, test))]
fn windows_version(ver: &str) -> Option<&str> {
    let (_, bracketed) = ver.split_once('[')?;
    let (inside, _) = bracketed.split_once(']')?;
    inside.split_whitespace().last()
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn pretty_name(os_release: &str) -> Option<&str> {
    os_release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|name| name.trim().trim_matches('"'))
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{Versions, pretty_name, windows_version};

    fn versions(git: Option<&str>) -> Versions {
        Versions {
            sternegit: "0.4.0".to_owned(),
            system: "Windows 10.0.26300.1234 (x86_64)".to_owned(),
            git: git.map(str::to_owned),
        }
    }

    fn body_of(url: &url::Url) -> String {
        url.query_pairs().find(|(name, _)| name == "body").map(|(_, body)| body.into_owned()).unwrap_or_default()
    }

    #[test]
    fn the_report_opens_a_new_bug_with_the_versions_in_its_body() {
        let url = versions(Some("2.47.1.windows.1")).report_url();
        assert!(url.as_str().starts_with("https://github.com/Sulexa/SterneGit/issues/new?labels=bug&body="));
        assert!(body_of(&url).ends_with(
            "\n\n### Versions\n\n- SterneGit: 0.4.0\n- System: Windows 10.0.26300.1234 (x86_64)\n- Git: 2.47.1.windows.1\n"
        ));
    }

    #[test]
    fn the_report_asks_for_the_steps_and_a_screenshot_each_under_its_own_heading() {
        let body = body_of(&versions(None).report_url());
        assert!(body.starts_with("### Steps to reproduce\n"));
        for heading in ["### What you expected", "### What happened instead", "### Screenshot"] {
            assert!(body.contains(&format!("\n\n{heading}\n\n")), "{heading}");
        }
    }

    #[test]
    fn without_git_the_report_says_it_was_not_found() {
        assert!(body_of(&versions(None).report_url()).ends_with("- Git: not found\n"));
    }

    #[test]
    fn the_windows_version_is_read_whatever_the_language_of_ver() {
        assert_eq!(windows_version("\r\nMicrosoft Windows [Version 10.0.26300.1234]\r\n"), Some("10.0.26300.1234"));
        assert_eq!(windows_version("\r\nMicrosoft Windows [version 10.0.26300.1234]\r\n"), Some("10.0.26300.1234"));
        assert_eq!(windows_version("nothing bracketed"), None);
    }

    #[test]
    fn the_linux_distribution_comes_from_its_pretty_name() {
        let os_release = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
        assert_eq!(pretty_name(os_release), Some("Ubuntu 24.04.1 LTS"));
        assert_eq!(pretty_name("NAME=Arch\n"), None);
    }
}
