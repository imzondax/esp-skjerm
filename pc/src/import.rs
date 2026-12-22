//! Brings in plugins from a zip file or a folder. A plugin is a folder with an index.html.

use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail, ensure};
use windows::{
    Win32::{
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
    core::w,
};

use crate::lang::{english, tr, trf};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Asks for a zip file or a folder. None = the user cancelled. Blocks, so not for the UI thread.
pub fn pick(folder: bool) -> Result<Option<PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        if folder {
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        } else {
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: if english() { w!("Zip file") } else { w!("Zip-fil") }, pszSpec: w!("*.zip") }])?;
        }
        if dialog.Show(None).is_err() {
            return Ok(None);
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0 as _));
        Ok(Some(path?.into()))
    }
}

/// Copies every plugin in `source` to `plugins` and returns their names. Never replaces one that is there.
pub fn import(source: &Path, plugins: &Path) -> Result<Vec<String>> {
    let work = plugins.join(".import"); // the dot keeps it from being shown as a page
    let _ = fs::remove_dir_all(&work); // left over if the program was stopped halfway
    fs::create_dir(&work).context(tr("kan ikke skrive i plugins-mappen", "cannot write to the plugins folder"))?;
    let result = import_with(source, plugins, &work);
    let _ = fs::remove_dir_all(&work);
    result
}

fn import_with(source: &Path, plugins: &Path, work: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let title = if source.is_dir() { source.file_name() } else { source.file_stem() };
    let title = title.unwrap_or_default().to_string_lossy().into_owned();
    if source.is_dir() {
        find(source, title, 3, &mut found);
    } else {
        let unzipped = work.join("zip");
        fs::create_dir(&unzipped)?;
        // Comes with Windows 10 and 11, reads zip files, and refuses paths that lead out of the folder.
        let tar = PathBuf::from(std::env::var_os("SystemRoot").context("SystemRoot")?).join("System32").join("tar.exe");
        let out = Command::new(tar).arg("-xf").arg(source).arg("-C").arg(&unzipped).creation_flags(CREATE_NO_WINDOW).output()?;
        ensure!(out.status.success(), tr("zip-filen kan ikke pakkes ut", "the zip file cannot be unpacked"));
        find(&unzipped, title, 3, &mut found);
    }
    ensure!(!found.is_empty(), tr("fant ingen mappe med index.html", "found no folder with index.html"));

    let mut names: Vec<String> = Vec::new();
    for (_, title) in &found {
        // Names go straight into URLs.
        let name: String = title.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' }).collect();
        let name = name.trim_matches('-').to_owned();
        ensure!(!name.is_empty(), trf!("mappen «{title}» må ha et navn med a-z eller 0-9", "the folder “{title}” needs a name with a-z or 0-9"));
        if plugins.join(&name).exists() || names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            bail!(trf!("{name} finnes fra før. Slett den siden først, eller gi mappen et annet navn", "{name} already exists. Delete that page first, or give the folder another name"));
        }
        names.push(name);
    }
    // All are copied before the first one is shown.
    for ((from, _), name) in found.iter().zip(&names) {
        copy(from, &work.join(name).join("new"))?;
    }
    for name in &names {
        fs::rename(work.join(name).join("new"), plugins.join(name))?;
    }
    Ok(names)
}

fn find(dir: &Path, title: String, depth: u32, out: &mut Vec<(PathBuf, String)>) {
    if dir.join("index.html").is_file() {
        out.push((dir.to_owned(), title));
    } else if depth > 0 {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                find(&entry.path(), entry.file_name().to_string_lossy().into_owned(), depth - 1, out);
            }
        }
    }
}

/// Leaves out links: one in a zip file could point to the user's private files.
fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy(&entry.path(), &to)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_folders_and_zip_files_but_never_replaces_a_page() {
        let root = std::env::temp_dir().join(format!("esp-skjerm-import-{}", std::process::id()));
        let (plugins, pack) = (root.join("plugins"), root.join("Min pakke"));
        fs::create_dir_all(&plugins).unwrap();
        for page in ["60-vær side", "61-b"] {
            fs::create_dir_all(pack.join(page).join("img")).unwrap();
            fs::write(pack.join(page).join("index.html"), page).unwrap();
            fs::write(pack.join(page).join("img").join("a.txt"), "a").unwrap();
        }
        let zip = root.join("Én fil.zip");
        let made = Command::new("C:/Windows/System32/tar.exe").arg("-acf").arg(&zip).arg("-C").arg(pack.join("61-b")).arg(".").status();
        assert!(made.unwrap().success());

        // Two pages in one folder, and one whose index.html is at the top of the zip file.
        let mut names = import(&pack, &plugins).unwrap();
        names.sort();
        assert_eq!(names, ["60-v-r-side", "61-b"]);
        assert_eq!(import(&zip, &plugins).unwrap(), ["n-fil"]);
        assert_eq!(fs::read_to_string(plugins.join("n-fil").join("img").join("a.txt")).unwrap(), "a");

        // One name is taken: nothing is imported, and the page keeps what the user has changed.
        fs::write(plugins.join("61-b").join("index.html"), "mine").unwrap();
        fs::remove_dir_all(plugins.join("60-v-r-side")).unwrap();
        assert!(import(&pack, &plugins).unwrap_err().to_string().contains("61-b"));
        assert_eq!(fs::read_to_string(plugins.join("61-b").join("index.html")).unwrap(), "mine");
        assert_eq!(fs::read_dir(&plugins).unwrap().count(), 2);

        fs::write(&zip, "not a zip file").unwrap();
        assert!(import(&zip, &plugins).is_err());
        assert!(import(&plugins.join("n-fil").join("img"), &plugins).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
