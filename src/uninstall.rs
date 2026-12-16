//! Take this app off the account: the client, the prefix, the settings, the
//! logs, the menu entries and, when it was installed in the home folder, the
//! program. A package's program is the package manager's to remove, so for
//! one this only says how.

use std::path::{Path, PathBuf};

use crate::{desktop, flavor, launch, paths};

/// The folders this app made, each named after its command.
fn folders() -> Vec<PathBuf> {
    let flavor = flavor::current();
    let logs = paths::logs_dir_for(flavor);
    let state = logs.parent().map(Path::to_path_buf).unwrap_or(logs);
    vec![
        paths::data_dir_for(flavor),
        paths::config_dir_for(flavor),
        paths::cache_dir_for(flavor),
        state,
    ]
}

/// Remove everything, then say what is left to do: a command that removes
/// the program, when a package installed it.
pub fn run() -> Result<Option<String>, String> {
    launch::stop_running();
    desktop::uninstall();
    let _ = desktop::release_links();
    let command = flavor::current().command();
    let mut failed = Vec::new();
    for dir in folders() {
        // Never anything but a folder of this app's own.
        if !dir.ends_with(command) {
            continue;
        }
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                failed.push(format!("{}: {e}", dir.display()));
            }
            _ => {}
        }
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let left = match package_command(&program) {
        Some(command) => Some(command),
        None if program.starts_with(paths::home_dir()) => {
            if let Err(e) = std::fs::remove_file(&program) {
                failed.push(format!("{}: {e}", program.display()));
            }
            None
        }
        None => Some(format!("sudo rm {}", program.display())),
    };
    match failed.is_empty() {
        true => Ok(left),
        false => Err(format!("Could not remove:\n{}", failed.join("\n"))),
    }
}

/// The package managers that can own the program, each asked with its own
/// command.
#[derive(Clone, Copy, Debug)]
enum Owner {
    Dpkg,
    Rpm,
    Pacman,
    Pkg,
    Portage,
}

impl Owner {
    const ALL: [Owner; 5] = [
        Owner::Dpkg,
        Owner::Rpm,
        Owner::Pacman,
        Owner::Pkg,
        Owner::Portage,
    ];

    fn query(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Owner::Dpkg => ("dpkg-query", &["-S"]),
            Owner::Rpm => ("rpm", &["-qf", "--qf", "%{NAME}\n"]),
            Owner::Pacman => ("pacman", &["-Qqo"]),
            Owner::Pkg => ("pkg", &["which", "-q"]),
            Owner::Portage => ("qfile", &["-qC"]),
        }
    }

    /// The command that removes the package the query named.
    fn remove(self, output: &str) -> Option<String> {
        let line = output.lines().next()?.trim();
        let name = match self {
            // "ginrose: /usr/bin/ginrose"
            Owner::Dpkg => line.split(':').next()?.trim(),
            _ => line,
        };
        if name.is_empty() || name.contains(char::is_whitespace) {
            return None;
        }
        Some(match self {
            Owner::Dpkg => format!("sudo apt remove {name}"),
            Owner::Rpm => format!("sudo dnf remove {name}"),
            Owner::Pacman => format!("sudo pacman -R {name}"),
            Owner::Pkg => format!("sudo pkg delete {name}"),
            Owner::Portage => format!("sudo emerge --ask --depclean {name}"),
        })
    }
}

/// How to remove `program`, when something other than this app installed it.
fn package_command(program: &Path) -> Option<String> {
    if paths::in_flatpak() {
        return Some(format!("flatpak uninstall {}", flavor::current().app_id()));
    }
    if program.starts_with("/nix/store") {
        return Some("Take it out of your Nix configuration".into());
    }
    Owner::ALL.into_iter().find_map(|owner| {
        let (tool, args) = owner.query();
        let output = crate::process::command(tool)
            .args(args)
            .arg(program)
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        owner.remove(&String::from_utf8_lossy(&output.stdout))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_package_manager_gets_its_own_remove_command() {
        let cases = [
            (
                Owner::Dpkg,
                "ginrose: /usr/bin/ginrose\n",
                "sudo apt remove ginrose",
            ),
            (Owner::Rpm, "ginrose\n", "sudo dnf remove ginrose"),
            (Owner::Pacman, "ginrose-bin\n", "sudo pacman -R ginrose-bin"),
            (
                Owner::Pkg,
                "ginrose-26.1.3.0\n",
                "sudo pkg delete ginrose-26.1.3.0",
            ),
            (
                Owner::Portage,
                "games-util/ginrose\n",
                "sudo emerge --ask --depclean games-util/ginrose",
            ),
        ];
        for (owner, output, command) in cases {
            assert_eq!(owner.remove(output).as_deref(), Some(command), "{owner:?}");
        }
    }

    #[test]
    fn no_command_comes_from_output_that_is_not_a_package_name() {
        assert_eq!(Owner::Rpm.remove(""), None);
        assert_eq!(
            Owner::Rpm.remove("file /x is not owned by any package\n"),
            None
        );
        assert_eq!(Owner::Dpkg.remove(": /usr/bin/ginrose\n"), None);
    }

    #[test]
    fn only_this_apps_own_folders_are_removed() {
        let command = flavor::current().command();
        let found = folders();
        assert_eq!(found.len(), 4);
        for dir in found {
            assert!(dir.ends_with(command), "{}", dir.display());
            assert_ne!(dir, paths::home_dir());
        }
    }
}
