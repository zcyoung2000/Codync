//! Validate only user-selected local paths; never read their content here.
use codync_nshm::UploadFile;
use std::path::PathBuf;

pub fn append_uploads(current: &mut Vec<UploadFile>, paths: Vec<PathBuf>) -> Vec<String> {
    let mut errors = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("附件")
            .to_owned();
        if current.iter().any(|file| file.path == path) {
            continue;
        }
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() && meta.len() <= 100 * 1024 * 1024 => {
                current.push(UploadFile {
                    name,
                    path,
                    size: meta.len(),
                });
            }
            Ok(meta) if meta.is_file() => errors.push(format!("{name} 超过 100 MiB 限制")),
            Ok(_) => errors.push(format!("{name} 不是普通文件")),
            Err(_) => errors.push(format!("无法读取 {name}")),
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_files_deduplicate_and_report_rejected_paths() {
        let root = std::env::temp_dir().join(format!(
            "nsh-selected-files-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("good.txt");
        std::fs::write(&file, b"QA").unwrap();
        let large = root.join("large.bin");
        std::fs::File::create(&large)
            .unwrap()
            .set_len(100 * 1024 * 1024 + 1)
            .unwrap();
        let mut files = Vec::new();
        let errors = append_uploads(
            &mut files,
            vec![
                file.clone(),
                file.clone(),
                large,
                root.clone(),
                root.join("missing"),
            ],
        );
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, 2);
        assert_eq!(errors.len(), 3);
        assert!(errors[0].contains("100 MiB"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
