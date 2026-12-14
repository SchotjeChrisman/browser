//! Where the browser keeps what outlives a run: the session file, the engine's site data and
//! its caches. The places follow the XDG base directory rules, with macOS's Library folders in
//! place of XDG's defaults there, or all sit in one folder when [`PROFILE_VARIABLE`] names one.

use std::ffi::OsString;
use std::path::PathBuf;

/// Set to an absolute folder to keep the session, the site data and the cache in it, away from
/// the user's own: a test run starts from a profile it made itself.
pub const PROFILE_VARIABLE: &str = "BROWSER_PROFILE";

const HOME_VARIABLE: &str = "HOME";
const APPLICATION_FOLDER: &str = "browser";
const SESSION_FILE_NAME: &str = "session.json";
const PROFILE_DATA_FOLDER: &str = "data";
const PROFILE_CACHE_FOLDER: &str = "cache";

/// An XDG base directory: the variable that names it and where it is under the home folder when
/// the variable does not.
struct BaseDirectory {
    variable: &'static str,
    fallback_under_home: &'static str,
}

#[cfg(not(target_os = "macos"))]
const STATE: BaseDirectory = BaseDirectory {
    variable: "XDG_STATE_HOME",
    fallback_under_home: ".local/state",
};
#[cfg(not(target_os = "macos"))]
const DATA: BaseDirectory = BaseDirectory {
    variable: "XDG_DATA_HOME",
    fallback_under_home: ".local/share",
};
#[cfg(not(target_os = "macos"))]
const CACHE: BaseDirectory = BaseDirectory {
    variable: "XDG_CACHE_HOME",
    fallback_under_home: ".cache",
};

/// macOS keeps an application's state and data in Application Support, its caches in Caches.
#[cfg(target_os = "macos")]
const STATE: BaseDirectory = BaseDirectory {
    variable: "XDG_STATE_HOME",
    fallback_under_home: "Library/Application Support",
};
#[cfg(target_os = "macos")]
const DATA: BaseDirectory = BaseDirectory {
    variable: "XDG_DATA_HOME",
    fallback_under_home: "Library/Application Support",
};
#[cfg(target_os = "macos")]
const CACHE: BaseDirectory = BaseDirectory {
    variable: "XDG_CACHE_HOME",
    fallback_under_home: "Library/Caches",
};

#[derive(Debug, PartialEq, Eq)]
pub struct Profile {
    pub session_file: PathBuf,
    /// Cookies and site data.
    pub data_directory: PathBuf,
    pub cache_directory: PathBuf,
}

impl Profile {
    /// The profile the environment asks for. `variable` looks one environment variable up.
    pub fn from_environment(
        variable: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Profile, String> {
        if let Some(folder) = variable(PROFILE_VARIABLE) {
            return Self::in_folder(PathBuf::from(folder));
        }
        let application_folder = |base: BaseDirectory| {
            base_directory(&base, &variable).map(|folder| folder.join(APPLICATION_FOLDER))
        };
        Ok(Profile {
            session_file: application_folder(STATE)?.join(SESSION_FILE_NAME),
            data_directory: application_folder(DATA)?,
            cache_directory: application_folder(CACHE)?,
        })
    }

    fn in_folder(folder: PathBuf) -> Result<Profile, String> {
        if !folder.is_absolute() {
            return Err(format!(
                "{PROFILE_VARIABLE} is {folder:?}, but has to be an absolute path"
            ));
        }
        Ok(Profile {
            session_file: folder.join(SESSION_FILE_NAME),
            data_directory: folder.join(PROFILE_DATA_FOLDER),
            cache_directory: folder.join(PROFILE_CACHE_FOLDER),
        })
    }
}

/// The XDG rules: a variable that is unset, empty or not an absolute path counts as not set.
fn base_directory(
    base: &BaseDirectory,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, String> {
    let absolute_path = |name: &str| {
        let path = variable(name).map(PathBuf::from);
        path.filter(|path| path.is_absolute())
    };
    if let Some(named_folder) = absolute_path(base.variable) {
        return Ok(named_folder);
    }
    let home = absolute_path(HOME_VARIABLE).ok_or_else(|| {
        format!(
            "neither {} nor {HOME_VARIABLE} names a folder to keep the browser's files in",
            base.variable
        )
    })?;
    Ok(home.join(base.fallback_under_home))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(
        variables: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            let found = variables.iter().find(|(variable, _)| *variable == name);
            found.map(|(_, value)| OsString::from(value))
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn without_xdg_variables_everything_is_under_the_home_folder() {
        let profile = Profile::from_environment(environment(&[("HOME", "/home/chris")])).unwrap();

        assert_eq!(
            profile,
            Profile {
                session_file: "/home/chris/.local/state/browser/session.json".into(),
                data_directory: "/home/chris/.local/share/browser".into(),
                cache_directory: "/home/chris/.cache/browser".into(),
            }
        );
    }

    #[test]
    fn each_xdg_variable_moves_its_own_folder() {
        let profile = Profile::from_environment(environment(&[
            ("HOME", "/home/chris"),
            ("XDG_STATE_HOME", "/state"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_CACHE_HOME", "/cache"),
        ]))
        .unwrap();

        assert_eq!(
            profile,
            Profile {
                session_file: "/state/browser/session.json".into(),
                data_directory: "/data/browser".into(),
                cache_directory: "/cache/browser".into(),
            }
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn without_xdg_variables_everything_is_in_the_library_folders() {
        let profile = Profile::from_environment(environment(&[("HOME", "/Users/chris")])).unwrap();

        assert_eq!(
            profile,
            Profile {
                session_file: "/Users/chris/Library/Application Support/browser/session.json"
                    .into(),
                data_directory: "/Users/chris/Library/Application Support/browser".into(),
                cache_directory: "/Users/chris/Library/Caches/browser".into(),
            }
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn an_empty_or_relative_xdg_variable_counts_as_not_set() {
        let profile = Profile::from_environment(environment(&[
            ("HOME", "/home/chris"),
            ("XDG_STATE_HOME", ""),
            ("XDG_DATA_HOME", "data"),
        ]))
        .unwrap();

        assert_eq!(
            profile.session_file,
            PathBuf::from("/home/chris/.local/state/browser/session.json")
        );
        assert_eq!(
            profile.data_directory,
            PathBuf::from("/home/chris/.local/share/browser")
        );
    }

    #[test]
    fn the_profile_variable_puts_all_three_in_one_folder() {
        let profile = Profile::from_environment(environment(&[
            ("HOME", "/home/chris"),
            ("XDG_STATE_HOME", "/state"),
            ("BROWSER_PROFILE", "/work/target/profile"),
        ]))
        .unwrap();

        assert_eq!(
            profile,
            Profile {
                session_file: "/work/target/profile/session.json".into(),
                data_directory: "/work/target/profile/data".into(),
                cache_directory: "/work/target/profile/cache".into(),
            }
        );
    }

    #[test]
    fn a_relative_profile_folder_is_refused() {
        let error =
            Profile::from_environment(environment(&[("BROWSER_PROFILE", "target/profile")]))
                .unwrap_err();

        assert!(error.contains("absolute path"), "{error}");
    }

    #[test]
    fn without_a_home_folder_there_is_nowhere_to_keep_files() {
        let error =
            Profile::from_environment(environment(&[("XDG_STATE_HOME", "/state")])).unwrap_err();

        assert!(error.contains("XDG_DATA_HOME"), "{error}");
    }

    #[test]
    fn the_profile_variable_needs_no_home_folder() {
        assert!(Profile::from_environment(environment(&[("BROWSER_PROFILE", "/profile")])).is_ok());
    }
}
