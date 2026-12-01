//! First-job helpers: create a project, open the bundled example, copy a file in, and open the folder.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kh_store::ProjectId;
use kh_store::atomic::{write_new, write_new_with};
use kh_store::names::clean_single;

use crate::error::{AppError, AppResult};
use crate::projects::{FileRow, ProjectView, kind_of, project_open_folder};
use crate::shell::Shell;

const HUB_FOLDER: &str = "Kola Hub";
const EXAMPLE_FOLDER: &str = "Example";
const MAX_NAME_TRIES: u32 = 1000;
/// Caps copied files at 200 MB so a huge file cannot fill a small laptop disk by mistake.
pub const MAX_IMPORT_BYTES: u64 = 200 * 1024 * 1024;

const EXAMPLE_FILES: [(&str, &[u8]); 2] = [
    (
        "market_prices.csv",
        include_bytes!("../../../tests/fixtures/example/market_prices.csv"),
    ),
    (
        "welcome_letter.md",
        include_bytes!("../../../tests/fixtures/example/welcome_letter.md"),
    ),
];

/// Creates a new project folder under `documents_dir/Kola Hub/` and opens it.
/// Cleans the name with the store's name rules and numbers it if taken. Never reuses or overwrites.
pub fn project_create(shell: &Shell, documents_dir: &Path, name: &str) -> AppResult<ProjectView> {
    let clean = clean_project_name(name)?;
    let hub_dir = ensure_hub_dir(documents_dir)?;
    let folder = create_unique_folder(&hub_dir, &clean)?;
    project_open_folder(shell, &folder)
}

/// Copies missing bundled example files into `documents_dir/Kola Hub/Example` and opens it.
pub fn project_open_example(shell: &Shell, documents_dir: &Path) -> AppResult<ProjectView> {
    let hub_dir = ensure_hub_dir(documents_dir)?;
    let example_dir = hub_dir.join(EXAMPLE_FOLDER);
    ensure_real_directory(&example_dir)?;
    for (file_name, bytes) in EXAMPLE_FILES {
        write_if_missing(&example_dir.join(file_name), bytes)?;
    }
    project_open_folder(shell, &example_dir)
}

/// Copies a regular file into the open project folder atomically, never touching the original.
/// Uses a numbered name if one is taken and rejects links, folders and files above the size limit.
pub fn file_import(shell: &Shell, project_id: &ProjectId, source: &Path) -> AppResult<FileRow> {
    file_import_with_limit(shell, project_id, source, MAX_IMPORT_BYTES)
}

fn file_import_with_limit(
    shell: &Shell,
    project_id: &ProjectId,
    source: &Path,
    max_bytes: u64,
) -> AppResult<FileRow> {
    let meta = fs::symlink_metadata(source).map_err(|e| map_source_error(&e))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(AppError::new(
            "unsupported-file",
            "Only ordinary files can be copied into a project. Links and folders cannot be added.",
        ));
    }
    if meta.len() > max_bytes {
        return Err(too_large_error());
    }
    let clean_name = clean_source_name(source)?;
    let root = shell.root_of(project_id)?;
    let mut reader = File::open(source).map_err(|e| map_source_error(&e))?;
    if !reader.metadata()?.is_file() {
        return Err(AppError::new(
            "unsupported-file",
            "Only ordinary files can be copied into a project.",
        ));
    }
    let (final_name, size_bytes) = copy_into_project(&root, &clean_name, &mut reader, max_bytes)?;
    let project = shell.project(project_id)?;
    let file_id = project.register_file(&final_name)?;
    Ok(FileRow {
        id: file_id,
        kind: kind_of(&final_name),
        name: final_name,
        size_bytes,
        has_steps: false,
    })
}

/// Opens the project folder in the system file manager without passing paths through a shell.
pub fn project_open_in_file_manager(shell: &Shell, project_id: &ProjectId) -> AppResult<()> {
    let root = shell.root_of(project_id)?;
    if !root.is_dir() {
        return Err(AppError::new(
            "not-found",
            "That project folder could not be found on this computer.",
        ));
    }
    let (program, args) = open_folder_command(&root);
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| {
            AppError::new(
                "open-folder-failed",
                "Could not open the folder window on this computer.",
            )
        })?;
    Ok(())
}

/// Program and direct arguments (no shell) for showing `folder` in the system file manager.
fn open_folder_command(folder: &Path) -> (&'static str, Vec<OsString>) {
    #[cfg(target_os = "windows")]
    {
        ("explorer.exe", vec![plain_windows_path(folder)])
    }
    #[cfg(target_os = "macos")]
    {
        ("open", vec![folder.as_os_str().to_os_string()])
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        ("xdg-open", vec![folder.as_os_str().to_os_string()])
    }
}

/// Explorer opens the wrong folder when given the long form Windows returns for a resolved path.
#[cfg(any(target_os = "windows", test))]
fn plain_windows_path(folder: &Path) -> OsString {
    let text = folder.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return OsString::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => OsString::from(rest),
        _ => folder.as_os_str().to_os_string(),
    }
}

fn clean_project_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return Err(AppError::new(
            "bad-name",
            "Type a plain name for your project, with no slashes or special symbols.",
        ));
    }
    clean_single(trimmed).map_err(|_| {
        AppError::new(
            "bad-name",
            "That name cannot be used for a folder. Use plain letters, numbers or spaces.",
        )
    })
}

fn clean_source_name(source: &Path) -> AppResult<String> {
    let raw = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if raw.is_empty() || raw.starts_with('.') {
        return Err(AppError::new(
            "bad-name",
            "That file name cannot be used here. Rename the file and try again.",
        ));
    }
    clean_single(&raw).map_err(|_| {
        AppError::new(
            "bad-name",
            "That file name cannot be used here. Rename the file and try again.",
        )
    })
}

fn ensure_hub_dir(documents_dir: &Path) -> AppResult<PathBuf> {
    let hub_dir = documents_dir.join(HUB_FOLDER);
    ensure_real_directory(&hub_dir)?;
    Ok(hub_dir)
}

fn ensure_real_directory(dir: &Path) -> AppResult<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_dir() => Ok(()),
        Ok(_) => Err(AppError::new(
            "conflict",
            "A file with that name already exists where Kola Hub keeps projects. Move or rename it first.",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

fn create_unique_folder(parent: &Path, base_name: &str) -> AppResult<PathBuf> {
    for n in 1..=MAX_NAME_TRIES {
        let candidate_name = if n == 1 {
            base_name.to_owned()
        } else {
            format!("{base_name} {n}")
        };
        if clean_single(&candidate_name).is_err() {
            return Err(AppError::new(
                "bad-name",
                "That project name is too long. Choose a shorter name.",
            ));
        }
        let candidate = parent.join(&candidate_name);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "conflict",
        "Too many projects already have that name. Choose a different name.",
    ))
}

fn write_if_missing(target: &Path, bytes: &[u8]) -> AppResult<()> {
    if fs::symlink_metadata(target).is_ok() {
        return Ok(());
    }
    match write_new(target, bytes) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn split_name(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    }
}

fn numbered_file_name(name: &str, n: u32) -> String {
    if n <= 1 {
        return name.to_owned();
    }
    let (stem, ext) = split_name(name);
    match ext {
        Some(ext) => format!("{stem} ({n}).{ext}"),
        None => format!("{stem} ({n})"),
    }
}

fn copy_into_project(
    root: &Path,
    base_name: &str,
    reader: &mut File,
    max_bytes: u64,
) -> AppResult<(String, u64)> {
    for n in 1..=MAX_NAME_TRIES {
        let candidate_name = numbered_file_name(base_name, n);
        if clean_single(&candidate_name).is_err() {
            return Err(AppError::new(
                "bad-name",
                "That file name is too long. Rename the file and try again.",
            ));
        }
        let target = root.join(&candidate_name);
        if fs::symlink_metadata(&target).is_ok() {
            continue;
        }
        reader.seek(SeekFrom::Start(0))?;
        let mut copied = 0_u64;
        let mut too_large = false;
        let result = write_new_with(&target, |dest| {
            let mut limited = reader.by_ref().take(max_bytes.saturating_add(1));
            copied = io::copy(&mut limited, dest)?;
            if copied > max_bytes {
                too_large = true;
                return Err(io::Error::other("file-too-large"));
            }
            Ok(())
        });
        match result {
            Ok(()) => return Ok((candidate_name, copied)),
            Err(_) if too_large => return Err(too_large_error()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::new(
        "conflict",
        "Too many files in this project already have that name. Rename the file and try again.",
    ))
}

fn map_source_error(err: &io::Error) -> AppError {
    if err.kind() == io::ErrorKind::NotFound {
        AppError::not_found()
    } else {
        AppError::new(
            "io",
            "That file could not be read. Check that it is still there and try again.",
        )
    }
}

fn too_large_error() -> AppError {
    AppError::new(
        "file-too-large",
        "This file is too large to copy into the project. Choose a smaller file (up to 200 MB).",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::{FileKind, files_list};

    fn test_shell() -> (tempfile::TempDir, tempfile::TempDir, Shell) {
        let data = tempfile::tempdir().expect("data");
        let docs = tempfile::tempdir().expect("docs");
        let shell = Shell::new(data.path().to_path_buf()).expect("shell");
        (data, docs, shell)
    }

    #[test]
    fn example_files_stay_under_fifty_kilobytes() {
        const MAX_EXAMPLE_TOTAL_BYTES: usize = 50 * 1024;
        let total: usize = EXAMPLE_FILES.iter().map(|(_, bytes)| bytes.len()).sum();
        assert!(total > 0);
        assert!(total < MAX_EXAMPLE_TOTAL_BYTES, "total was {total}");
    }

    #[test]
    fn project_create_makes_unique_numbered_folders_and_opens_them() {
        let (_data, docs, shell) = test_shell();
        let first = project_create(&shell, docs.path(), "Market notes").expect("first");
        let second = project_create(&shell, docs.path(), "Market notes").expect("second");
        let third = project_create(&shell, docs.path(), "  Market notes  ").expect("third");

        assert_eq!(first.name, "Market notes");
        assert_eq!(second.name, "Market notes 2");
        assert_eq!(third.name, "Market notes 3");
        assert_ne!(first.id, second.id);
        assert!(docs.path().join("Kola Hub/Market notes").is_dir());
        assert!(docs.path().join("Kola Hub/Market notes 2").is_dir());
        assert!(docs.path().join("Kola Hub/Market notes 3").is_dir());

        let json = serde_json::to_string(&first).expect("json");
        assert!(!json.contains(&*docs.path().to_string_lossy()));
    }

    #[test]
    fn project_create_refuses_hostile_and_empty_names() {
        let (_data, docs, shell) = test_shell();
        for bad in [
            "",
            "   ",
            "../escape",
            "a/b",
            "CON",
            "report.",
            ".hidden",
            ".kola-hub",
        ] {
            let err = project_create(&shell, docs.path(), bad).expect_err(bad);
            assert_eq!(err.code, "bad-name", "{bad}");
        }
    }

    #[test]
    fn project_open_example_copies_files_and_keeps_existing_edits() {
        let (_data, docs, shell) = test_shell();
        let view = project_open_example(&shell, docs.path()).expect("example");
        assert_eq!(view.name, "Example");

        let rows = files_list(&shell, &view.id).expect("files");
        let names: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.kind)).collect();
        assert_eq!(
            names,
            vec![
                ("market_prices.csv", FileKind::Csv),
                ("welcome_letter.md", FileKind::Markdown),
            ]
        );

        let example_dir = docs.path().join("Kola Hub/Example");
        fs::write(example_dir.join("welcome_letter.md"), "my edited letter").expect("edit");
        fs::remove_file(example_dir.join("market_prices.csv")).expect("remove");

        let reopened = project_open_example(&shell, docs.path()).expect("reopen");
        assert_eq!(reopened.id, view.id);
        assert_eq!(
            fs::read_to_string(example_dir.join("welcome_letter.md")).expect("read"),
            "my edited letter"
        );
        assert!(example_dir.join("market_prices.csv").is_file());
    }

    #[test]
    fn example_csv_has_real_issues_for_clean() {
        let (_data, docs, shell) = test_shell();
        let view = project_open_example(&shell, docs.path()).expect("example");
        let rows = files_list(&shell, &view.id).expect("files");
        let csv = rows
            .iter()
            .find(|r| r.name == "market_prices.csv")
            .expect("csv");
        let session = crate::clean::clean_open(&shell, &view.id, &csv.id).expect("clean open");
        let profile = crate::clean::clean_profile(&shell, &session.session_id).expect("profile");
        assert!(profile.duplicate_rows > 0);
        assert!(profile.wrong_cells > 0);
        let groups =
            crate::clean::clean_suggest_groups(&shell, &session.session_id, "Market").expect("g");
        assert!(!groups.is_empty());
    }

    #[test]
    fn file_import_copies_atomically_numbers_duplicates_and_leaves_original_alone() {
        let (_data, docs, shell) = test_shell();
        let view = project_create(&shell, docs.path(), "Work").expect("create");
        let downloads = tempfile::tempdir().expect("downloads");
        let src = downloads.path().join("prices.csv");
        fs::write(&src, "item,price\ntomato,100\n").expect("write");

        let first = file_import(&shell, &view.id, &src).expect("first");
        let second = file_import(&shell, &view.id, &src).expect("second");
        assert_eq!(first.name, "prices.csv");
        assert_eq!(first.kind, FileKind::Csv);
        assert_eq!(second.name, "prices (2).csv");
        assert_ne!(first.id, second.id);
        assert_eq!(
            fs::read_to_string(&src).expect("orig"),
            "item,price\ntomato,100\n"
        );
    }

    #[test]
    fn file_import_rejects_oversized_files_folders_and_links() {
        let (_data, docs, shell) = test_shell();
        let view = project_create(&shell, docs.path(), "Work").expect("create");
        let downloads = tempfile::tempdir().expect("downloads");

        let big = downloads.path().join("big.csv");
        fs::write(&big, vec![b'a'; 128]).expect("big");
        let err = file_import_with_limit(&shell, &view.id, &big, 64).expect_err("too big");
        assert_eq!(err.code, "file-too-large");
        assert!(files_list(&shell, &view.id).expect("files").is_empty());

        let dir = downloads.path().join("subdir");
        fs::create_dir(&dir).expect("dir");
        let dir_err = file_import(&shell, &view.id, &dir).expect_err("dir");
        assert_eq!(dir_err.code, "unsupported-file");

        #[cfg(unix)]
        {
            let link = downloads.path().join("link.csv");
            std::os::unix::fs::symlink(&big, &link).expect("symlink");
            let link_err = file_import(&shell, &view.id, &link).expect_err("link");
            assert_eq!(link_err.code, "unsupported-file");
        }
    }

    #[test]
    fn explorer_gets_an_ordinary_windows_path() {
        let plain = |p: &str| plain_windows_path(Path::new(p));
        assert_eq!(
            plain(r"\\?\C:\Notes\Kola Hub"),
            OsString::from(r"C:\Notes\Kola Hub")
        );
        assert_eq!(
            plain(r"\\?\UNC\server\share"),
            OsString::from(r"\\server\share")
        );
        assert_eq!(plain(r"D:\Work"), OsString::from(r"D:\Work"));
    }

    #[test]
    fn open_folder_command_uses_direct_program_with_no_shell() {
        let path = Path::new("/tmp/kola-example");
        let (program, args) = open_folder_command(path);
        assert!(!["sh", "bash", "cmd", "cmd.exe", "powershell"].contains(&program));
        assert_eq!(args, vec![OsString::from(path)]);
    }
}
